#!/usr/bin/env python3
"""Verify one platform's release directory: checksums, payloads, install and start.

The directory must hold exactly the pipeline's archive, provenance and checksum
plus this platform's installers. Every installer payload must equal the checked
archive's files byte for byte. Each installed client must be the expected
architecture and answer --help; no original game data is used or needed.

A client only starts on its own platform. Off Windows, the MSI is extracted
with msitools instead of installed, and its files and shortcut are checked.
Off macOS, the DMG is extracted with xorriso, and the client's Mach-O header
and code signature are checked (Apple Silicon requires the linker's ad-hoc
signature, and every signed page must match it).
"""
import argparse
import hashlib
import os
import pathlib
import re
import shutil
import struct
import subprocess
import sys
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


def check_code_signature(client, target):
    """Check a Mach-O's embedded code directory against every signed page.

    Apple Silicon refuses unsigned code, so aarch64 needs the linker's ad-hoc
    signature; an Intel client may be unsigned, but a signature it has must hold.
    """
    data = pathlib.Path(client).read_bytes()
    commands, _ = struct.unpack_from("<II", data, 16)
    offset, signature = 32, None
    for _ in range(commands):
        command, size = struct.unpack_from("<II", data, offset)
        if command == 0x1D:  # LC_CODE_SIGNATURE
            signature = struct.unpack_from("<II", data, offset + 8)
        offset += size
    if signature is None:
        if target == "aarch64-apple-darwin":
            raise ValueError(f"Apple Silicon client has no code signature: {client}")
        return None
    start, length = signature
    blob = data[start:start + length]
    magic, _, count = struct.unpack_from(">III", blob, 0)
    if magic != 0xFADE0CC0:
        raise ValueError("Code signature is not an embedded signature superblob")
    for index in range(count):
        slot, at = struct.unpack_from(">II", blob, 12 + 8 * index)
        if slot != 0:
            continue
        directory = blob[at:]
        (magic, _, _, flags, hashes, ident, _, pages, limit,
         hash_size, hash_type, _, page_shift) = struct.unpack_from(">IIIIIIIIIBBBB", directory, 0)
        page = 1 << page_shift
        if (magic != 0xFADE0C02 or hash_type != 2 or hash_size != 32
                or limit != start or pages != (limit + page - 1) // page):
            raise ValueError("Code directory does not cover the client up to its signature")
        for number in range(pages):
            expected = directory[hashes + 32 * number:hashes + 32 * (number + 1)]
            if hashlib.sha256(data[number * page:min((number + 1) * page, limit)]).digest() != expected:
                raise ValueError(f"Code signature does not match page {number} of {client}")
        print(f"signed ({flags:#x}, {pages} pages): {client}", flush=True)
        return flags
    raise ValueError("Code signature has no code directory")


def verify_signing(platform, signing, stage, installer):
    if platform == "windows" and signing["method"] == "authenticode" and os.name == "nt":
        script = """
        $ErrorActionPreference = 'Stop'
        foreach ($file in @($env:SIGNED_CLIENT, $env:SIGNED_MSI)) {
            $signature = Get-AuthenticodeSignature -LiteralPath $file
            if ($signature.Status -ne 'Valid' -or -not $signature.TimeStamperCertificate -or
                $signature.SignerCertificate.Thumbprint -ne $env:EXPECTED_CERTIFICATE) {
                throw "Invalid signer or missing trusted timestamp for ${file}: $($signature.Status)"
            }
        }
        """
        subprocess.run(["pwsh", "-NoProfile", "-NonInteractive", "-Command", script], check=True,
                       env={**os.environ, "SIGNED_CLIENT": str(stage / CLIENTS[platform]),
                            "SIGNED_MSI": str(installer), "EXPECTED_CERTIFICATE": signing["certificate_thumbprint"]})
        return
    if platform == "macos" and signing["method"] == "developer-id" and sys.platform == "darwin":
        team = signing["team_id"]
        if not re.fullmatch(r"[A-Z0-9]{10}", team) or signing.get("notarized") is not True:
            raise ValueError("macOS signing requires a Developer ID team and notarization")
        requirement = (f'anchor apple generic and certificate leaf[subject.OU] = "{team}" '
                       'and certificate leaf[field.1.2.840.113635.100.6.1.13] exists')
        app = stage / release_policy.MACOS_BUNDLE
        for path in (app, installer):
            subprocess.run(["codesign", "--verify", "--strict", "-R", f"={requirement}", str(path)], check=True)
            subprocess.run(["xcrun", "stapler", "validate", str(path)], check=True)
        subprocess.run(["spctl", "--assess", "--type", "execute", "--verbose", str(app)], check=True)
        subprocess.run(["spctl", "--assess", "--type", "open", "--context", "context:primary-signature",
                        "--verbose", str(installer)], check=True)
        return
    raise ValueError(f"Unsupported signing verification for {platform} on {sys.platform}")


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


def inspect_msi(msi, stage, workspace):
    """Off Windows: extract the MSI's files and check them and its shortcut."""
    extracted = workspace / "msi"
    subprocess.run(["msiextract", "-C", str(extracted), str(msi)], check=True, capture_output=True,
                   timeout=300)
    compare_tree(extracted, {f"Programs/OpenCan/{name}": (stage / name).read_bytes()
                             for name in package_installers.WINDOWS_FILES})
    shortcut = subprocess.run(["msiinfo", "export", str(msi), "Shortcut"], check=True, capture_output=True,
                              text=True, timeout=60).stdout
    if "\t[INSTALLDIR]w2-client.exe\t" not in shortcut:
        raise ValueError("MSI Start menu shortcut does not target the installed client")
    if f"\t{package_installers.WINDOWS_ICON_ID}\t" not in shortcut:
        raise ValueError("MSI Start menu shortcut does not reference the OpenCan icon")


def verify_msi(msi, stage, workspace, logs):
    if os.name != "nt":
        inspect_msi(msi, stage, workspace)
        return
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


def verify_dmg(dmg, stage, workspace, target):
    mount = workspace / "mounted"
    mount.mkdir()
    macos = sys.platform == "darwin"
    if macos:
        subprocess.run(["hdiutil", "attach", "-nobrowse", "-readonly", "-mountpoint", str(mount), str(dmg)],
                       check=True, timeout=300)
    else:
        subprocess.run(["xorriso", "-osirrox", "on", "-indev", str(dmg), "-extract", "/", str(mount)],
                       check=True, capture_output=True, timeout=300)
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
        client = mount / release_policy.MACOS_CLIENT
        if not os.access(client, os.X_OK):
            raise ValueError("DMG client is not executable")
        if macos:
            installed = workspace / release_policy.MACOS_BUNDLE
            subprocess.run(["ditto", str(mount / release_policy.MACOS_BUNDLE), str(installed)], check=True)
            smoke(installed / "Contents/MacOS/w2-client")
        else:
            check_code_signature(client, target)
    finally:
        if macos:
            subprocess.run(["hdiutil", "detach", str(mount)], check=True, timeout=300)


def verify(directory, platform, system_install=False, logs=None, require_signing=False):
    provenance_path, installers = select(directory, platform)
    provenance, archive, inspected = package_installers.load(provenance_path)
    if provenance["platform"] != platform:
        raise ValueError(f"Provenance is for {provenance['platform']}, not {platform}")
    signing = provenance.get("signing")
    if require_signing and not signing:
        raise ValueError("Release requires native signing")
    with tempfile.TemporaryDirectory(prefix="w2-verify-") as temporary:
        workspace = pathlib.Path(temporary)
        logs = pathlib.Path(logs) if logs else workspace
        logs.mkdir(parents=True, exist_ok=True)
        stage = package_installers.extract(archive, inspected["files"], workspace / "portable")
        client = stage / CLIENTS[platform]
        check_architecture(client, platform, provenance["target"])
        if signing:
            installer, = installers.values()
            recorded = provenance["installers"][installer.suffix[1:]]
            if recorded != {"path": installer.name, "bytes": installer.stat().st_size, "sha256": _digest(installer)}:
                raise ValueError(f"Installer differs from its provenance: {installer.name}")
            verify_signing(platform, signing, stage, installer)
        elif platform == "macos":
            check_code_signature(client, provenance["target"])
        native = {"linux": sys.platform.startswith("linux"), "windows": os.name == "nt",
                  "macos": sys.platform == "darwin"}[platform]
        if native:
            smoke(client)
        else:
            print(f"not started (needs {platform}): {client}", flush=True)
        if platform == "linux":
            verify_deb(installers["deb"], stage, workspace, system_install)
            verify_rpm(installers["rpm"], stage)
        elif platform == "windows":
            verify_msi(installers["msi"], stage, workspace, logs)
        else:
            verify_dmg(installers["dmg"], stage, workspace, provenance["target"])
    print(f"verified {archive.name} and {', '.join(path.name for path in installers.values())}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=pathlib.Path)
    parser.add_argument("--platform", required=True, choices=sorted(INSTALLERS))
    parser.add_argument("--system-install", action="store_true",
                        help="Linux: also install and remove the deb on this host with sudo apt-get")
    parser.add_argument("--logs", type=pathlib.Path, help="directory for installer logs")
    parser.add_argument("--require-signing", action="store_true", help="verify the native release signatures")
    args = parser.parse_args()
    try:
        verify(args.directory.resolve(), args.platform, args.system_install, args.logs, args.require_signing)
    except (OSError, ValueError, RuntimeError, KeyError, subprocess.SubprocessError) as error:
        parser.exit(1, f"verify-installation: {error}\n")


if __name__ == "__main__":
    main()
