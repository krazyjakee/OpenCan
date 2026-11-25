#!/usr/bin/env python3
"""Check owned client/documentation or strict macOS app staging without execution."""

import argparse
import contextlib
import hashlib
import json
import os
import pathlib
import plistlib
import re
import stat
import tomllib
from xml.parsers.expat import ExpatError

import icon_gen

REPO = pathlib.Path(__file__).resolve().parents[2]
# Release versions are the workspace version, optionally with a SemVer
# pre-release suffix ("0.1.0", "0.1.0-rc.1").
APP_VERSION = tomllib.loads((REPO / "Cargo.toml").read_text())["workspace"]["package"]["version"]
RELEASE_VERSION = re.compile(r"(\d+\.\d+\.\d+)(?:-([0-9A-Za-z]+(?:\.[0-9A-Za-z]+)*))?")
MAX_CLIENT_BYTES = 128 * 1024 * 1024
MAX_README_BYTES = 256 * 1024
NOTICES_NAME = "THIRD_PARTY_NOTICES.md"
MAX_NOTICES_BYTES = 256 * 1024
MAX_TOTAL_BYTES = 128 * 1024 * 1024
HASH_CHUNK_BYTES = 1024 * 1024
PLATFORMS = ("linux", "windows", "macos")
CLIENT_NAMES = {"w2-client", "w2-client.exe"}
LAYOUTS = ("flat", "macos-app", "macos-app-signed")
MAX_PLIST_BYTES = 16 * 1024
MAX_ICON_BYTES = 256 * 1024
MACOS_TARGETS = {
    "x86_64-apple-darwin": ("x86_64", 0x01000007),
    "aarch64-apple-darwin": ("aarch64", 0x0100000c),
}
MACOS_BUNDLE = "OpenCan.app"
MACOS_CLIENT = f"{MACOS_BUNDLE}/Contents/MacOS/w2-client"
MACOS_README = f"{MACOS_BUNDLE}/Contents/Resources/README.md"
MACOS_PLIST = f"{MACOS_BUNDLE}/Contents/Info.plist"
MACOS_NOTICES = f"{MACOS_BUNDLE}/Contents/Resources/{NOTICES_NAME}"
MACOS_ICON = f"{MACOS_BUNDLE}/Contents/Resources/OpenCan.icns"
MACOS_DIRECTORIES = (
    MACOS_BUNDLE, f"{MACOS_BUNDLE}/Contents",
    f"{MACOS_BUNDLE}/Contents/MacOS", f"{MACOS_BUNDLE}/Contents/Resources",
)
MACOS_SIGNATURE_DIRECTORY = f"{MACOS_BUNDLE}/Contents/_CodeSignature"
MACOS_SIGNATURE_FILES = {
    f"{MACOS_SIGNATURE_DIRECTORY}/CodeResources": 64 * 1024,
    f"{MACOS_BUNDLE}/Contents/CodeResources": 64 * 1024,
}


def macos_members(signed):
    directories = MACOS_DIRECTORIES
    files = {MACOS_CLIENT: MAX_CLIENT_BYTES, MACOS_README: MAX_README_BYTES,
             MACOS_PLIST: MAX_PLIST_BYTES, MACOS_NOTICES: MAX_NOTICES_BYTES,
             MACOS_ICON: MAX_ICON_BYTES}
    if signed:
        directories += (MACOS_SIGNATURE_DIRECTORY,)
        files.update(MACOS_SIGNATURE_FILES)
    return directories, files


def macos_plist(target):
    """Canonical owned bundle schema, independent of host or build timestamp."""
    if target not in MACOS_TARGETS:
        raise ValueError(f"Unsupported macOS target: {target}")
    return plistlib.dumps({
        "CFBundleDevelopmentRegion": "en",
        "CFBundleDisplayName": "OpenCan",
        "CFBundleExecutable": "w2-client",
        "CFBundleIconFile": "OpenCan",
        "CFBundleIdentifier": "io.github.krazyjakee.opencan",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleName": "OpenCan",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": APP_VERSION,
        "CFBundleSupportedPlatforms": ["MacOSX"],
        "CFBundleVersion": APP_VERSION,
        "LSApplicationCategoryType": "public.app-category.strategy-games",
        "LSMinimumSystemVersion": "11.0",
        "NSHighResolutionCapable": True,
        "Worms2BuildTarget": target,
    }, fmt=plistlib.FMT_XML, sort_keys=True)


def validate_macos_plist(data, target=None):
    """Validate exact owned metadata and return its declared supported target."""
    if len(data) > MAX_PLIST_BYTES:
        raise ValueError("macOS Info.plist exceeds its byte limit")
    try:
        declaration = plistlib.loads(data)
    except (ValueError, TypeError, OverflowError, ExpatError) as error:
        raise ValueError("macOS app requires a valid owned Info.plist") from error
    if not isinstance(declaration, dict):
        raise ValueError("macOS app requires the owned Info.plist dictionary")
    declared_target = declaration.get("Worms2BuildTarget")
    if not isinstance(declared_target, str) or declared_target not in MACOS_TARGETS:
        raise ValueError("macOS Info.plist requires a supported declared target")
    if target is not None and target != declared_target:
        raise ValueError("macOS app target does not match its Info.plist declaration")
    if data != macos_plist(declared_target):
        raise ValueError("macOS Info.plist must equal the canonical owned bundle schema")
    return declared_target


def validate_macos_header(header, target):
    """Check the app's thin64 executable header/CPU against its declared target.

    Callers also apply the complete Mach-O file-size/load-command bounds check.
    Only the fixed32-byte header is required here, never the full executable.
    """
    if target not in MACOS_TARGETS:
        raise ValueError(f"Unsupported macOS target: {target}")
    if (len(header) < 32 or header[:4] != b"\xcf\xfa\xed\xfe"
            or int.from_bytes(header[4:8], "little") != MACOS_TARGETS[target][1]
            or int.from_bytes(header[12:16], "little") != 2):
        raise ValueError("macOS app requires a thin64-bit Intel/ARM64 Mach-O matching its target")


# Integrity metadata from INITIAL_REFERENCE_SURVEY.md, not original file reads.
ORIGINAL_BINARY_HASHES = frozenset({
    "5896fabf950b38f857ce0b256508dbc80f462e305101eafe6cf6b3dcfa9bbd6a",
    "6339de5dcdcab8e5efe532ea427570077386ccffd93de02414899a1a34595d57",
    "bda1c89f8144e1f8c2d978ea0de4a71dd44d844f375fda12a2aa61b4398f303f",
    "a8eb8e9904ca38a4cc38aa5f38003101057818313be7bb87f413ab5e1f1adf7e",
})


@contextlib.contextmanager
def _open_regular(path, expected):
    flags = os.O_RDONLY | getattr(os, "O_BINARY", 0) | getattr(os, "O_NOFOLLOW", 0)
    with os.fdopen(os.open(path, flags), "rb") as handle:
        actual = os.fstat(handle.fileno())
        # Windows lstat infers execute bits from the file extension. fstat has
        # only the handle and reports the file's attributes without those bits.
        mode_mask = ~0o111 if os.name == "nt" else ~0
        if (not stat.S_ISREG(actual.st_mode)
                or (actual.st_dev, actual.st_ino, actual.st_size)
                != (expected.st_dev, expected.st_ino, expected.st_size)
                or (actual.st_mode & mode_mask) != (expected.st_mode & mode_mask)
                or actual.st_nlink != expected.st_nlink):
            raise ValueError(f"Release file changed before checking: {path.name}")
        yield handle


def _regular_stat(path, limit):
    metadata = path.lstat()
    if not stat.S_ISREG(metadata.st_mode):
        raise ValueError(f"Release file must be regular and not a symlink: {path.name}")
    if metadata.st_size > limit:
        raise ValueError(f"Release file exceeds {limit} bytes: {path.name}")
    return metadata


def _digest(handle, expected_size, limit):
    handle.seek(0)
    digest = hashlib.sha256()
    count = 0
    while chunk := handle.read(min(HASH_CHUNK_BYTES, limit + 1 - count)):
        count += len(chunk)
        if count > limit:
            raise ValueError("Release file grew beyond its byte limit")
        digest.update(chunk)
    if count != expected_size:
        raise ValueError("Release file size changed while checking")
    return digest.hexdigest()


def _owned_notices_hash(path, metadata, root):
    owned = pathlib.Path(root) / NOTICES_NAME
    owned_stat = _regular_stat(owned, MAX_NOTICES_BYTES)
    with _open_regular(path, metadata) as staged, _open_regular(owned, owned_stat) as source:
        staged_bytes = staged.read(MAX_NOTICES_BYTES + 1)
        owned_bytes = source.read(MAX_NOTICES_BYTES + 1)
    if (len(staged_bytes) != metadata.st_size or len(owned_bytes) != owned_stat.st_size
            or staged_bytes != owned_bytes):
        raise ValueError(f"Release {NOTICES_NAME} must equal the owned root notices bytes")
    return hashlib.sha256(staged_bytes).hexdigest()


def _executable_format(handle, size, platform):
    header = handle.read(64)
    if platform == "linux":
        if (len(header) < 52 or header[:4] != b"\x7fELF"
                or header[4] not in (1, 2) or header[5] not in (1, 2)
                or header[6] != 1):
            raise ValueError("Linux client requires an ELF executable header")
        order = "little" if header[5] == 1 else "big"
        if (int.from_bytes(header[16:18], order) not in (2, 3)
                or int.from_bytes(header[20:24], order) != 1
                or (header[4] == 2 and size < 64)):
            raise ValueError("Linux client requires ELF executable/PIE metadata")
        return "elf"
    if platform == "windows":
        if len(header) < 64 or header[:2] != b"MZ":
            raise ValueError("Windows client requires a PE executable header")
        offset = int.from_bytes(header[60:64], "little")
        if offset < 64 or offset + 26 > size:
            raise ValueError("Windows PE header offset is outside the client")
        handle.seek(offset)
        pe = handle.read(26)
        optional_size = int.from_bytes(pe[20:22], "little")
        flags = int.from_bytes(pe[22:24], "little")
        magic = int.from_bytes(pe[24:26], "little")
        minimum = {0x10b: 96, 0x20b: 112}.get(magic)
        if (pe[:4] != b"PE\0\0" or not flags & 2 or flags & 0x2000
                or minimum is None or optional_size < minimum
                or offset + 24 + optional_size > size):
            raise ValueError("Windows client requires PE executable metadata, excluding DLLs")
        return "pe"
    # The supported macOS artifact profile is a thin 32/64-bit Mach-O executable.
    profiles = {
        b"\xce\xfa\xed\xfe": ("little", 28),
        b"\xcf\xfa\xed\xfe": ("little", 32),
        b"\xfe\xed\xfa\xce": ("big", 28),
        b"\xfe\xed\xfa\xcf": ("big", 32),
    }
    profile = profiles.get(header[:4])
    if profile is None or size < profile[1]:
        raise ValueError("macOS client requires a supported thin Mach-O executable header")
    order, header_size = profile
    commands = int.from_bytes(header[16:20], order)
    commands_bytes = int.from_bytes(header[20:24], order)
    if (int.from_bytes(header[12:16], order) != 2
            or header_size + commands_bytes > size or commands > commands_bytes // 8):
        raise ValueError("macOS client requires Mach-O executable metadata")
    cpu = int.from_bytes(header[4:8], order)
    known_cpus = {7, 12, 18} if header_size == 28 else {0x01000007, 0x0100000c, 0x01000012}
    if cpu not in known_cpus:
        raise ValueError("macOS client requires a known Mach-O CPU type matching its header width")
    return "mach-o"


def _check_macos_app(directory, root, target, layout):
    directories, files = macos_members(layout == "macos-app-signed")
    entries = {}
    found_directories = set()
    pending = [(directory, "")]
    while pending:
        parent, prefix = pending.pop()
        with os.scandir(parent) as iterator:
            for entry in iterator:
                relative = f"{prefix}/{entry.name}" if prefix else entry.name
                path = directory / relative
                metadata = path.lstat()
                if relative in directories:
                    if not stat.S_ISDIR(metadata.st_mode):
                        raise ValueError(f"macOS app directory must not be a symlink: {relative}")
                    if stat.S_IMODE(metadata.st_mode) != 0o755:
                        raise ValueError(f"macOS app directory requires mode0755: {relative}")
                    found_directories.add(relative)
                    pending.append((path, relative))
                elif relative in files:
                    metadata = _regular_stat(path, files[relative])
                    if metadata.st_nlink != 1:
                        raise ValueError(f"macOS app files cannot be hardlinked: {relative}")
                    mode = 0o755 if relative == MACOS_CLIENT else 0o644
                    if stat.S_IMODE(metadata.st_mode) != mode:
                        raise ValueError(f"macOS app file requires mode{mode:04o}: {relative}")
                    entries[relative] = (path, metadata)
                else:
                    raise ValueError(f"Unexpected macOS app entry: {relative}")
    if found_directories != set(directories) or entries.keys() != files.keys():
        raise ValueError("macOS app is missing required files or directories")
    total = sum(metadata.st_size for _, metadata in entries.values())
    if total > MAX_TOTAL_BYTES:
        raise ValueError(f"Release exceeds the total {MAX_TOTAL_BYTES}-byte limit")
    plist_path, plist_stat = entries[MACOS_PLIST]
    with _open_regular(plist_path, plist_stat) as handle:
        plist_bytes = handle.read(MAX_PLIST_BYTES + 1)
    declared_target = validate_macos_plist(plist_bytes, target)
    if len(plist_bytes) != plist_stat.st_size:
        raise ValueError("macOS Info.plist size changed while checking")
    readme_path, readme_stat = entries[MACOS_README]
    owned = pathlib.Path(root) / "README.md"
    owned_stat = _regular_stat(owned, MAX_README_BYTES)
    with _open_regular(readme_path, readme_stat) as staged, _open_regular(owned, owned_stat) as source:
        readme_bytes, owned_bytes = staged.read(MAX_README_BYTES + 1), source.read(MAX_README_BYTES + 1)
    if (len(readme_bytes) != readme_stat.st_size or len(owned_bytes) != owned_stat.st_size
            or readme_bytes != owned_bytes):
        raise ValueError("Release README.md must equal the owned root README bytes")
    notices_path, notices_stat = entries[MACOS_NOTICES]
    notices_hash = _owned_notices_hash(notices_path, notices_stat, root)
    icon_path, icon_stat = entries[MACOS_ICON]
    expected_icon = icon_gen.icns_bytes()
    with _open_regular(icon_path, icon_stat) as staged:
        icon_bytes = staged.read(MAX_ICON_BYTES + 1)
    if (len(icon_bytes) != icon_stat.st_size
            or hashlib.sha256(icon_bytes).hexdigest() != hashlib.sha256(expected_icon).hexdigest()
            or icon_bytes != expected_icon):
        raise ValueError("macOS app icon must equal the generated OpenCan.icns bytes")
    icon_hash = hashlib.sha256(icon_bytes).hexdigest()
    client_path, client_stat = entries[MACOS_CLIENT]
    with _open_regular(client_path, client_stat) as client:
        executable_format = _executable_format(client, client_stat.st_size, "macos")
        client.seek(0)
        header = client.read(32)
        validate_macos_header(header, declared_target)
        client_hash = _digest(client, client_stat.st_size, MAX_CLIENT_BYTES)
    if client_hash in ORIGINAL_BINARY_HASHES:
        raise ValueError("Release client matches a pinned original executable hash")
    signature = []
    if layout == "macos-app-signed":
        for name, limit in MACOS_SIGNATURE_FILES.items():
            path, metadata = entries[name]
            if metadata.st_size == 0:
                raise ValueError(f"Empty macOS signature file: {name}")
            with _open_regular(path, metadata) as handle:
                signature.append({"path": name, "bytes": metadata.st_size,
                                  "sha256": _digest(handle, metadata.st_size, limit)})
    return {
        "schema_version": 1, "platform": "macos", "layout": layout,
        "target": declared_target, "architecture": MACOS_TARGETS[declared_target][0],
        "total_bytes": total, "directories": list(directories),
        "files": [
            {"path": MACOS_CLIENT, "bytes": client_stat.st_size,
             "sha256": client_hash, "format": executable_format},
            {"path": MACOS_README, "bytes": readme_stat.st_size,
             "sha256": hashlib.sha256(readme_bytes).hexdigest()},
            {"path": MACOS_PLIST, "bytes": plist_stat.st_size,
             "sha256": hashlib.sha256(plist_bytes).hexdigest()},
            {"path": MACOS_NOTICES, "bytes": notices_stat.st_size, "sha256": notices_hash},
            {"path": MACOS_ICON, "bytes": icon_stat.st_size, "sha256": icon_hash},
            *signature,
        ],
    }


def check(directory, platform, root=REPO, layout="flat", target=None):
    """Validate only the staged allowlist and return bounded integrity metadata.

    This does not execute the client, prove a platform/runtime matrix, or certify
    gameplay. Callers stage their owned build; no copying or writes occur here.
    """
    if platform not in PLATFORMS:
        raise ValueError(f"Unsupported release platform: {platform}")
    if layout not in LAYOUTS or (layout != "flat" and platform != "macos"):
        raise ValueError(f"Unsupported release layout for {platform}: {layout}")
    if target is not None and (platform != "macos" or target not in MACOS_TARGETS):
        raise ValueError(f"Unsupported macOS target: {target}")
    directory = pathlib.Path(directory)
    if ".." in directory.parts:
        raise ValueError("Release directory cannot contain parent traversal")
    if not stat.S_ISDIR(directory.lstat().st_mode):
        raise ValueError("Release directory must be a directory, not a symlink")
    if layout != "flat":
        return _check_macos_app(directory, root, target, layout)
    if target is not None:
        raise ValueError("An explicit target requires the macos-app layout")
    client_name = "w2-client.exe" if platform == "windows" else "w2-client"
    expected_names = {client_name, "README.md", NOTICES_NAME}
    limits = {client_name: MAX_CLIENT_BYTES, "README.md": MAX_README_BYTES,
              NOTICES_NAME: MAX_NOTICES_BYTES}
    entries = {}
    with os.scandir(directory) as iterator:
        for entry in iterator:
            if entry.name not in expected_names:
                if entry.name in CLIENT_NAMES:
                    raise ValueError("Release must contain exactly one platform-named client")
                raise ValueError(f"Unexpected release entry: {entry.name}")
            path = directory / entry.name
            limit = limits[entry.name]
            entries[entry.name] = (path, _regular_stat(path, limit))
    if entries.keys() != expected_names:
        missing = ", ".join(sorted(expected_names - entries.keys()))
        raise ValueError(f"Release is missing required files: {missing}")
    total = sum(metadata.st_size for _, metadata in entries.values())
    if total > MAX_TOTAL_BYTES:
        raise ValueError(f"Release exceeds the total {MAX_TOTAL_BYTES}-byte limit")

    readme_path, readme_stat = entries["README.md"]
    owned_readme = pathlib.Path(root) / "README.md"
    owned_stat = _regular_stat(owned_readme, MAX_README_BYTES)
    with _open_regular(readme_path, readme_stat) as staged, _open_regular(owned_readme, owned_stat) as owned:
        staged_bytes = staged.read(MAX_README_BYTES + 1)
        owned_bytes = owned.read(MAX_README_BYTES + 1)
        if (len(staged_bytes) != readme_stat.st_size or len(owned_bytes) != owned_stat.st_size
                or staged_bytes != owned_bytes):
            raise ValueError("Release README.md must equal the owned root README bytes")
        readme_hash = hashlib.sha256(staged_bytes).hexdigest()
    notices_path, notices_stat = entries[NOTICES_NAME]
    notices_hash = _owned_notices_hash(notices_path, notices_stat, root)
    client_path, client_stat = entries[client_name]
    with _open_regular(client_path, client_stat) as client:
        executable_format = _executable_format(client, client_stat.st_size, platform)
        client_hash = _digest(client, client_stat.st_size, MAX_CLIENT_BYTES)
    if client_hash in ORIGINAL_BINARY_HASHES:
        raise ValueError("Release client matches a pinned original executable hash")
    return {
        "schema_version": 1,
        "platform": platform,
        "total_bytes": total,
        "files": [
            {"path": client_name, "bytes": client_stat.st_size,
             "sha256": client_hash, "format": executable_format},
            {"path": "README.md", "bytes": readme_stat.st_size, "sha256": readme_hash},
            {"path": NOTICES_NAME, "bytes": notices_stat.st_size, "sha256": notices_hash},
        ],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=pathlib.Path)
    parser.add_argument("--platform", choices=PLATFORMS, required=True)
    parser.add_argument("--layout", choices=LAYOUTS, default="flat")
    parser.add_argument("--target", choices=MACOS_TARGETS)
    args = parser.parse_args()
    try:
        print(json.dumps(check(args.directory, args.platform, layout=args.layout, target=args.target), sort_keys=True))
    except (OSError, ValueError) as error:
        parser.exit(1, f"release-policy: {error}\n")


if __name__ == "__main__":
    main()
