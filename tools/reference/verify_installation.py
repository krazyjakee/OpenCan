#!/usr/bin/env python3
"""Verify one platform's release directory: checksums, payloads, install and start.

The directory must hold exactly the pipeline's archive, provenance and checksum
plus this platform's installers. Every installer payload must equal the checked
archive's files byte for byte. Each installed client must be the expected
architecture and answer --help; no original game data is used or needed.
"""
import argparse
import hashlib
import pathlib
import shutil
import subprocess
import tempfile

import package_installers
import release_policy

INSTALLERS = {"linux": ("deb", "rpm"), "windows": ("msi",), "macos": ("dmg",)}
CLIENTS = {"linux": "w2-client", "windows": "w2-client.exe",
           "macos": release_policy.MACOS_CLIENT}
RPM_SHA256 = "8"


def _digest(path):
    with pathlib.Path(path).open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def select(directory, platform):
    """Return provenance and installer paths after checking the exact file set."""
    directory = pathlib.Path(directory)
    provenances = sorted(directory.glob("*.provenance.json"))
    if len(provenances) != 1:
        raise ValueError("Expected exactly one provenance file")
    name = provenances[0].name.removesuffix(".provenance.json")
    archive = f"{name}.zip" if platform != "linux" else f"{name}.tar.gz"
    installers = {kind: directory / f"{name}.{kind}" for kind in INSTALLERS[platform]}
    published = [archive, *(path.name for path in installers.values())]
    expected = {provenances[0].name, *published, *(f"{item}.sha256" for item in published)}
    actual = {path.name for path in directory.iterdir()}
    if actual != expected:
        raise ValueError(f"Unexpected release files: missing {sorted(expected - actual)}, "
                         f"extra {sorted(actual - expected)}")
    for item in published:
        line = (directory / f"{item}.sha256").read_text()
        if line != f"{_digest(directory / item)}  {item}\n":
            raise ValueError(f"Checksum file does not match {item}")
    return provenances[0], installers


def check_architecture(client, platform, target):
    header = pathlib.Path(client).read_bytes()[:4096]
    if platform == "linux":
        valid = header[:5] == b"\x7fELF\x02" and int.from_bytes(header[18:20], "little") == 62
    elif platform == "windows":
        offset = int.from_bytes(header[60:64], "little")
        valid = (header[:2] == b"MZ" and header[offset:offset + 4] == b"PE\0\0"
                 and int.from_bytes(header[offset + 4:offset + 6], "little") == 0x8664)
    else:
        release_policy.validate_macos_header(header[:32], target)
        valid = True
    if not valid:
        raise ValueError(f"Client is not a {platform} x86_64 executable: {client}")


def smoke(client):
    """The client must load, print usage and refuse unknown options."""
    usage = subprocess.run([str(client), "--help"], capture_output=True, text=True, timeout=60)
    if usage.returncode or not usage.stdout.startswith("Usage: w2-client"):
        raise RuntimeError(f"{client} --help failed ({usage.returncode}): {usage.stdout}{usage.stderr}")
    refused = subprocess.run([str(client), "--not-an-option"], capture_output=True, text=True, timeout=60)
    if refused.returncode == 0 or "--help" not in refused.stderr:
        raise RuntimeError(f"{client} accepted an unknown option")
    print(f"started: {client}", flush=True)


def compare_tree(root, expected):
    """`expected` maps relative paths to bytes; directories are implied."""
    root = pathlib.Path(root)
    actual = {path.relative_to(root).as_posix() for path in root.rglob("*")
              if path.is_file() or path.is_symlink()}
    if actual != set(expected):
        raise ValueError(f"Installed files differ: missing {sorted(set(expected) - actual)}, "
                         f"extra {sorted(actual - set(expected))}")
    for name, data in expected.items():
        if (root / name).is_symlink() or (root / name).read_bytes() != data:
            raise ValueError(f"Installed file differs from the archive: {name}")


def verify_deb(deb, stage, workspace, system_install):
    payload = package_installers.linux_payload(stage)
    fields = subprocess.check_output(["dpkg-deb", "--show", "--showformat",
                                      "${Package} ${Architecture}", str(deb)], text=True)
    if fields != f"{package_installers.PACKAGE} amd64":
        raise ValueError(f"Unexpected deb identity: {fields}")
    root = workspace / "deb"
    subprocess.run(["dpkg-deb", "--extract", str(deb), str(root)], check=True)
    compare_tree(root, payload)
    if shutil.which("desktop-file-validate"):
        subprocess.run(["desktop-file-validate", str(root / package_installers.LINUX_DESKTOP)], check=True)
    smoke(root / "usr/bin/w2-client")
    if system_install:
        subprocess.run(["sudo", "apt-get", "install", "-y", str(deb.resolve())], check=True)
        smoke("/usr/bin/w2-client")
        subprocess.run(["sudo", "apt-get", "remove", "-y", package_installers.PACKAGE], check=True)
        if pathlib.Path("/usr/bin/w2-client").exists():
            raise RuntimeError("Removing the deb left /usr/bin/w2-client behind")


def verify_rpm(rpm, stage):
    payload = package_installers.linux_payload(stage)
    query = subprocess.check_output(
        ["rpm", "-qp", "--queryformat", "%{NAME} %{ARCH} %{FILEDIGESTALGO}\n[%{FILENAMES}\t%{FILEDIGESTS}\n]",
         str(rpm)], text=True).splitlines()
    if query[0] != f"{package_installers.PACKAGE} x86_64 {RPM_SHA256}":
        raise ValueError(f"Unexpected rpm identity or digest algorithm: {query[0]}")
    files = dict(line.split("\t") for line in query[1:])
    digests = {name.lstrip("/"): digest for name, digest in files.items() if digest}
    if digests != {name: hashlib.sha256(data).hexdigest() for name, data in payload.items()}:
        raise ValueError("RPM payload differs from the archive")
    subprocess.run(["rpm", "--checksig", "--nosignature", str(rpm)], check=True)


def verify_msi(msi, stage, workspace, logs):
    directory = workspace / "installed"
    install = subprocess.run(["msiexec", "/i", str(msi), "/qn", "/norestart", f"INSTALLDIR={directory}\\",
                              "/l*v", str(logs / "msi-install.log")], timeout=300)
    if install.returncode not in (0, 3010):
        raise RuntimeError(f"MSI install failed ({install.returncode}); see msi-install.log")
    sentinel = directory / "user-file.txt"
    try:
        compare_tree(directory, {name: (stage / name).read_bytes()
                                 for name in package_installers.WINDOWS_FILES})
        smoke(directory / "w2-client.exe")
        sentinel.write_text("Files the user adds must survive uninstalling.\n")
    finally:
        removal = subprocess.run(["msiexec", "/x", str(msi), "/qn", "/norestart",
                                  "/l*v", str(logs / "msi-uninstall.log")], timeout=300)
    if removal.returncode not in (0, 3010):
        raise RuntimeError(f"MSI uninstall failed ({removal.returncode}); see msi-uninstall.log")
    if (directory / "w2-client.exe").exists() or not sentinel.exists():
        raise RuntimeError("MSI uninstall removed the wrong files")


def verify_dmg(dmg, stage, workspace):
    mount = workspace / "mounted"
    mount.mkdir()
    subprocess.run(["hdiutil", "attach", "-nobrowse", "-readonly", "-mountpoint", str(mount), str(dmg)],
                   check=True, timeout=300)
    try:
        applications = mount / "Applications"
        if not applications.is_symlink() or str(applications.readlink()) != "/Applications":
            raise ValueError("DMG needs its /Applications link")
        documents = {pathlib.PurePosixPath(path).name: (stage / path).read_bytes()
                     for path in (release_policy.MACOS_README, release_policy.MACOS_NOTICES)}
        visible = {path.name for path in mount.iterdir() if not path.name.startswith(".")}
        if visible != {release_policy.MACOS_BUNDLE, "Applications", *documents}:
            raise ValueError(f"Unexpected DMG contents: {sorted(visible)}")
        bundle = stage / release_policy.MACOS_BUNDLE
        compare_tree(mount / release_policy.MACOS_BUNDLE, {
            path.relative_to(bundle).as_posix(): path.read_bytes()
            for path in bundle.rglob("*") if path.is_file()})
        for name, data in documents.items():
            if (mount / name).read_bytes() != data:
                raise ValueError(f"DMG {name} differs from the archive")
        installed = workspace / release_policy.MACOS_BUNDLE
        subprocess.run(["ditto", str(mount / release_policy.MACOS_BUNDLE), str(installed)], check=True)
        smoke(installed / "Contents/MacOS/w2-client")
    finally:
        subprocess.run(["hdiutil", "detach", str(mount)], check=True, timeout=300)


def verify(directory, platform, system_install=False, logs=None):
    provenance_path, installers = select(directory, platform)
    provenance, archive, inspected = package_installers.load(provenance_path)
    if provenance["platform"] != platform:
        raise ValueError(f"Provenance is for {provenance['platform']}, not {platform}")
    with tempfile.TemporaryDirectory(prefix="w2-verify-") as temporary:
        workspace = pathlib.Path(temporary)
        logs = pathlib.Path(logs) if logs else workspace
        logs.mkdir(parents=True, exist_ok=True)
        stage = package_installers.extract(archive, inspected["files"], workspace / "portable")
        client = stage / CLIENTS[platform]
        check_architecture(client, platform, provenance["target"])
        smoke(client)
        if platform == "linux":
            verify_deb(installers["deb"], stage, workspace, system_install)
            verify_rpm(installers["rpm"], stage)
        elif platform == "windows":
            verify_msi(installers["msi"], stage, workspace, logs)
        else:
            verify_dmg(installers["dmg"], stage, workspace)
    print(f"verified {archive.name} and {', '.join(path.name for path in installers.values())}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=pathlib.Path)
    parser.add_argument("--platform", required=True, choices=sorted(INSTALLERS))
    parser.add_argument("--system-install", action="store_true",
                        help="Linux: also install and remove the deb on this host with sudo apt-get")
    parser.add_argument("--logs", type=pathlib.Path, help="directory for installer logs")
    args = parser.parse_args()
    try:
        verify(args.directory.resolve(), args.platform, args.system_install, args.logs)
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
        parser.exit(1, f"verify-installation: {error}\n")


if __name__ == "__main__":
    main()
