#!/usr/bin/env python3
"""Prepare a small, signature-verified Ubuntu sysroot for the final Linux link.

No compiler, source checkout, package installation or maintainer script is run.
Only pinned distribution development/runtime files are extracted locally; none
of them belong in the client artifact. The host compiler performs the final link.
"""
import argparse
import hashlib
import json
import lzma
import pathlib
import re
import shlex
import shutil
import subprocess
import urllib.request

LOCK = pathlib.Path(__file__).with_name("linux_sysroot.lock.json")
KEYRING = pathlib.Path("/usr/share/keyrings/ubuntu-archive-keyring.gpg")
MAX_DOWNLOAD = 10 * 1024 * 1024
MAX_INDEX = 32 * 1024 * 1024
MAX_EXTRACTED = 64 * 1024 * 1024


def digest(path):
    with pathlib.Path(path).open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def fetch(url, path, size, sha256):
    path = pathlib.Path(path)
    if path.is_symlink() or size > MAX_DOWNLOAD:
        raise ValueError("Invalid sysroot download path or size")
    if not path.exists():
        with urllib.request.urlopen(url, timeout=30) as handle:
            data = handle.read(size + 1)
        if len(data) != size or hashlib.sha256(data).hexdigest() != sha256:
            raise ValueError("Sysroot download size or SHA-256 mismatch")
        path.write_bytes(data)
    if path.stat().st_size != size or digest(path) != sha256:
        raise ValueError("Cached sysroot download size or SHA-256 mismatch")
    return path


def validate_index(release, compressed, lock):
    index = lock["index"]
    # Whitespace widths differ between archive publication versions.
    entries = [row.split() for row in release.decode().split("SHA256:\n", 1)[1].splitlines()]
    if [index["sha256"], str(index["bytes"]), index["path"]] not in entries:
        raise ValueError("Package index is not authenticated by InRelease")
    decoder = lzma.LZMADecompressor()
    plain = decoder.decompress(compressed, max_length=MAX_INDEX + 1)
    if len(plain) > MAX_INDEX or not decoder.eof:
        raise ValueError("Sysroot package index exceeds its bound")
    rows = {}
    for block in plain.decode().split("\n\n"):
        fields = dict(row.split(": ", 1) for row in block.splitlines()
                      if ": " in row and not row.startswith(" "))
        if "Package" in fields:
            rows[fields["Package"]] = fields
    for package in lock["packages"]:
        actual = rows.get(package["Package"], {})
        if any(actual.get(key) != value for key, value in package.items()):
            raise ValueError(f"Pinned package differs from signed index: {package['Package']}")


def linker_script(root):
    root = pathlib.Path(root).resolve()
    arguments = ["/usr/bin/cc", f"--sysroot={root}",
                 f"-B{root}/usr/lib/x86_64-linux-gnu/",
                 f"-L{root}/usr/lib/x86_64-linux-gnu", f"-L{root}/lib/x86_64-linux-gnu",
                 f"-Wl,-rpath-link,{root}/usr/lib/x86_64-linux-gnu",
                 f"-Wl,-rpath-link,{root}/lib/x86_64-linux-gnu"]
    return "#!/bin/sh\nexec " + shlex.join(arguments) + ' "$@"\n'


def tree(root):
    rows, total = [], 0
    for path in sorted(root.rglob("*")):
        name = path.relative_to(root).as_posix()
        if path.is_symlink():
            rows.append({"path": name, "link": str(path.readlink())})
        elif path.is_file():
            total += path.stat().st_size
            if total > MAX_EXTRACTED:
                raise ValueError("Extracted sysroot exceeds its bound")
            rows.append({"path": name, "sha256": digest(path)})
    return rows


def verify(workdir):
    workdir = pathlib.Path(workdir).resolve()
    receipt = json.loads((workdir / "SYSROOT.json").read_text())
    if receipt["lock_sha256"] != digest(LOCK) or receipt["files"] != tree(workdir / "xroot"):
        raise ValueError("Prepared sysroot differs from its verified lock/contents")
    wrapper = workdir / "linker.sh"
    if wrapper.is_symlink() or wrapper.read_text() != linker_script(workdir / "xroot"):
        raise ValueError("Sysroot linker wrapper differs from the owned recipe")
    return {"lock_sha256": receipt["lock_sha256"], "max_glibc": receipt["max_glibc"],
            "linker": str(wrapper), "package_bytes": receipt["package_bytes"],
            "signature_fingerprint": receipt["signature_fingerprint"]}


def prepare(workdir):
    workdir = pathlib.Path(workdir).resolve()
    if (workdir / "SYSROOT.json").exists():
        return verify(workdir)
    lock = json.loads(LOCK.read_text())
    workdir.mkdir(parents=True, exist_ok=True)
    release = fetch(lock["inrelease_url"], workdir / "InRelease",
                    lock["inrelease_bytes"], lock["inrelease_sha256"])
    signed = subprocess.run(["gpgv", "--keyring", str(KEYRING), "--status-fd", "1", str(release)],
                            check=True, capture_output=True, text=True)
    if f"[GNUPG:] VALIDSIG {lock['key_fingerprint']} " not in signed.stdout:
        raise ValueError("InRelease lacks the pinned Ubuntu archive signature")
    (workdir / "SIGNATURE.txt").write_text(signed.stdout + signed.stderr)
    index = fetch(lock["index"]["url"], workdir / "Packages.xz",
                  lock["index"]["bytes"], lock["index"]["sha256"])
    validate_index(release.read_bytes(), index.read_bytes(), lock)
    downloads = workdir / "downloads"; downloads.mkdir(exist_ok=True)
    if sum(int(p["Size"]) for p in lock["packages"]) > MAX_DOWNLOAD:
        raise ValueError("Pinned sysroot downloads exceed their total bound")
    packages = [fetch(lock["archive_base"] + p["Filename"],
                      downloads / pathlib.PurePosixPath(p["Filename"]).name,
                      int(p["Size"]), p["SHA256"]) for p in lock["packages"]]
    root = workdir / "xroot"; root.mkdir()
    try:
        for package in packages:
            subprocess.run(["dpkg-deb", "--extract", str(package), str(root)], check=True)
        wrapper = workdir / "linker.sh"
        wrapper.write_text(linker_script(root)); wrapper.chmod(0o755)
        receipt = {"lock_sha256": digest(LOCK), "max_glibc": lock["max_glibc"],
                   "files": tree(root), "package_bytes": sum(p.stat().st_size for p in packages),
                   "signature_fingerprint": lock["key_fingerprint"]}
        (workdir / "SYSROOT.json").write_text(json.dumps(receipt, indent=2) + "\n")
    except BaseException:
        shutil.rmtree(root)
        raise
    return verify(workdir)


def check_abi(client, maximum):
    output = subprocess.check_output(["readelf", "--version-info", str(client)], text=True)
    if any(not re.fullmatch(r"\d+(?:\.\d+)+", name)
           for name in re.findall(r"Name: GLIBC_(\S+)", output)):
        raise ValueError("Linux executable uses an unreviewed GLIBC ABI requirement")
    versions = re.findall(r"Name: GLIBC_(\d+(?:\.\d+)+)", output)
    if not versions:
        raise ValueError("Linux executable has no inspected GLIBC version requirements")
    floor = max(versions, key=lambda v: tuple(map(int, v.split("."))))
    if tuple(map(int, floor.split("."))) > tuple(map(int, maximum.split("."))):
        raise ValueError(f"Linux executable requires GLIBC{floor}, above baseline{maximum}")
    return floor


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("workdir", type=pathlib.Path)
    args = parser.parse_args()
    try:
        print(json.dumps(prepare(args.workdir), sort_keys=True))
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"linux-sysroot: {error}\n")
