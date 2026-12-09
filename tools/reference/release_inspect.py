#!/usr/bin/env python3
"""Inspect a source export, client stage or release archive before publication.

Each member is checked against one explicit profile. Unsafe member types,
prohibited original/derived/local paths and suffixes, media or executable
magic outside the allowed client, nested archives and original-file digests
are rejected. Nothing is extracted, executed or written; results contain
only paths, sizes, hashes and the profile.
"""

import argparse
import codecs
import hashlib
import json
import os
import pathlib
import stat
import tarfile
import zipfile

import export_source
import icon_gen
import release_policy

MACOS_APP_PROFILES = ("client-macos-app", "client-macos-app-signed")
PROFILES = ("source", "client-linux", "client-windows", "client-macos", *MACOS_APP_PROFILES)
CLIENT_NAMES = {"client-linux": "w2-client", "client-windows": "w2-client.exe",
                "client-macos": "w2-client"}
CLIENT_FORMATS = {"client-linux": "linux", "client-windows": "windows",
                  "client-macos": "macos"}
MAX_MEMBER_BYTES = release_policy.MAX_CLIENT_BYTES
MAX_SOURCE_MEMBER_BYTES = 8 * 1024 * 1024
MAX_MEMBERS = 20000
MAGIC_BYTES = 32
CLIENT_MAGIC = {"client-linux": (b"\x7fELF",), "client-windows": (b"MZ",),
                "client-macos": (b"\xce\xfa\xed\xfe", b"\xcf\xfa\xed\xfe",
                                 b"\xfe\xed\xfa\xce", b"\xfe\xed\xfa\xcf")}

# Path components that only exist in the private checkout: the original
# installation, local analysis/captures, tool state, build output and VCS data.
PROHIBITED_COMPONENTS = {"game", "target",
                         "__pycache__", "local", "validation-target",
                         "validation-target-2", "compatdata"}
# Original data, executables, media, decompiler databases, recordings and
# caches. Text sources never use these suffixes.
PROHIBITED_SUFFIXES = {
    ".exe", ".dll", ".ocx", ".drv", ".sys", ".scr", ".com", ".so", ".dylib",
    ".dir", ".img", ".lnd", ".lev", ".bnk", ".wav", ".wgt", ".wsv", ".wwp",
    ".avi", ".smk", ".bik", ".mid", ".midi", ".rmi", ".ogg", ".mp3", ".flac",
    ".cda", ".bmp", ".pcx", ".spr", ".fnt", ".pal", ".dat", ".dsc", ".lbm",
    ".png", ".jpg", ".jpeg", ".gif", ".tga", ".ico", ".webp", ".mp4", ".mkv",
    ".ttf", ".otf", ".woff", ".woff2", ".fon",
    ".gpr", ".rep", ".gzf", ".idb", ".i64", ".id0", ".id1", ".id2", ".nam",
    ".til", ".sqlite", ".db", ".pdb", ".map", ".dmp", ".core", ".pcap",
    ".zip", ".7z", ".rar", ".cab", ".tar", ".gz", ".xz", ".bz2", ".zst", ".iso",
}
# Leading bytes of media, executables, databases and archives.
PROHIBITED_MAGIC = (
    (b"RIFF", "RIFF media"), (b"MZ", "DOS/PE executable"),
    (b"\x7fELF", "ELF executable"), (b"\xcf\xfa\xed\xfe", "Mach-O executable"),
    (b"\xce\xfa\xed\xfe", "Mach-O executable"), (b"\xca\xfe\xba\xbe", "Mach-O universal"),
    (b"\x89PNG", "PNG image"), (b"\xff\xd8\xff", "JPEG image"), (b"GIF8", "GIF image"),
    (b"OggS", "Ogg media"), (b"MThd", "MIDI"),
    (b"ID3", "MP3 media"), (b"fLaC", "FLAC media"), (b"SMK2", "Smacker video"),
    (b"SMK4", "Smacker video"), (b"BIK", "Bink video"),
    (b"SQLite format 3\0", "SQLite database"), (b"IDA1", "IDA database"),
    (b"IDA2", "IDA database"), (b"PK\x03\x04", "zip archive"),
    (b"\x1f\x8b", "gzip archive"), (b"7z\xbc\xaf", "7z archive"),
    (b"Rar!", "RAR archive"), (b"\xfd7zXZ", "xz archive"), (b"BZh", "bzip2 archive"),
    (b"\x28\xb5\x2f\xfd", "zstd archive"), (b"MSCF", "cabinet archive"),
    (b"\x00\x00\x01\x00", "icon image"),
)


def load_digests(path):
    """Read a local JSON list of original-file SHA-256 digests (never published)."""
    data = json.loads(pathlib.Path(path).read_text())
    if not isinstance(data, list) or not all(
            isinstance(value, str) and len(value) == 64 for value in data):
        raise ValueError("Original digest file must be a JSON list of SHA-256 hex strings")
    return frozenset(data)


def build_digests(installation, output):
    """Hash every regular file of a local reference installation once."""
    installation = pathlib.Path(installation)
    digests = set()
    for path in sorted(installation.rglob("*")):
        if path.is_symlink() or not path.is_file():
            continue
        with path.open("rb") as handle:
            digests.add(hashlib.file_digest(handle, "sha256").hexdigest())
    pathlib.Path(output).write_text(json.dumps(sorted(digests)) + "\n")
    return len(digests)


def _source_allowed(name):
    if name in export_source.BUNDLED_FONTS:
        return True
    parts = name.split("/")
    if len(parts) == 1:
        return name in export_source.ROOT_FILES
    if parts[0] == "scripts":
        return len(parts) == 2 and parts[1] in export_source.SCRIPT_FILES
    suffix = pathlib.PurePosixPath(name).suffix
    if suffix not in export_source.SUFFIXES:
        return False
    return parts[0] in export_source.SOURCE_TREES


def _check_name(name, profile, seen):
    if not name or name.startswith("/") or "\\" in name or ":" in name:
        raise ValueError(f"Absolute or non-portable member path: {name!r}")
    parts = name.split("/")
    if any(part in ("", ".", "..") for part in parts):
        raise ValueError(f"Member path traversal or empty component: {name!r}")
    folded = name.casefold()
    if folded in seen:
        raise ValueError(f"Duplicate or case-colliding member: {name}")
    seen.add(folded)
    lowered = [part.casefold() for part in parts]
    for part in lowered[:-1] if profile == "source" else lowered:
        if part.startswith(".") or part in PROHIBITED_COMPONENTS:
            raise ValueError(f"Prohibited private path component in {name}")
    if lowered[:2] == ["research", "local"]:
        raise ValueError(f"Prohibited local research output: {name}")
    if profile.startswith("client-"):
        if name not in (CLIENT_NAMES[profile], "README.md", release_policy.NOTICES_NAME):
            raise ValueError(f"Unexpected client artifact member: {name}")
        return
    if name in export_source.BUNDLED_FONTS:
        return
    suffix = pathlib.PurePosixPath(lowered[-1]).suffix
    if suffix in PROHIBITED_SUFFIXES:
        raise ValueError(f"Prohibited original/derived file type: {name}")
    if not _source_allowed(name):
        raise ValueError(f"Member is outside the public source allowlist: {name}")


def _is_bitmap(head):
    # "BM" alone could begin text; require a Windows/OS2 DIB header size.
    return (head[:2] == b"BM" and len(head) >= 18
            and int.from_bytes(head[14:18], "little") in (12, 40, 52, 56, 64, 108, 124))


def _check_bytes(name, head, digest, profile, originals, readme_digest, notices_digest=None):
    if digest in release_policy.ORIGINAL_BINARY_HASHES or digest in originals:
        raise ValueError(f"Member matches an original file digest: {name}")
    if profile.startswith("client-"):
        if name == CLIENT_NAMES[profile]:
            if not head.startswith(CLIENT_MAGIC[profile]):
                raise ValueError(f"Client header does not match {profile}: {name}")
            return
        expected = notices_digest if name == release_policy.NOTICES_NAME else readme_digest
        if digest != expected:
            raise ValueError(f"Client artifact {name} must equal its owned root file")
    if profile == "source" and name in export_source.BUNDLED_FONTS:
        if not head.startswith(b"\x00\x01\x00\x00"):
            raise ValueError(f"Bundled font must be a TrueType outline file: {name}")
        if digest != export_source.BUNDLED_FONTS[name]:
            raise ValueError(f"Bundled font digest mismatch: {name}")
        return
    if _is_bitmap(head):
        raise ValueError(f"Prohibited bitmap image content in {name}")
    for magic, label in PROHIBITED_MAGIC:
        if head.startswith(magic):
            raise ValueError(f"Prohibited {label} content in {name}")


def _stream(handle, limit, text):
    """Hash a member and report whether it is NUL-free UTF-8 (when `text`)."""
    digest = hashlib.sha256()
    decoder = codecs.getincrementaldecoder("utf-8")() if text else None
    valid = True
    head = b""
    count = 0
    while chunk := handle.read(min(release_policy.HASH_CHUNK_BYTES, limit + 1 - count)):
        if len(head) < MAGIC_BYTES:
            head += chunk[:MAGIC_BYTES - len(head)]
        count += len(chunk)
        if count > limit:
            raise ValueError("Member exceeds its byte limit")
        digest.update(chunk)
        if decoder is not None:
            try:
                if b"\0" in chunk:
                    raise UnicodeDecodeError("utf-8", chunk, 0, 1, "NUL byte")
                decoder.decode(chunk)
            except UnicodeDecodeError:
                decoder = None
                valid = False
    if decoder is not None:
        try:
            decoder.decode(b"", final=True)
        except UnicodeDecodeError:
            valid = False
    return head, digest.hexdigest(), count, valid


def _members_directory(root):
    root = pathlib.Path(root)
    if not stat.S_ISDIR(root.lstat().st_mode):
        raise ValueError("Inspected directory must be a directory, not a symlink")
    for dirpath, dirnames, filenames in os.walk(root, followlinks=False):
        current = pathlib.Path(dirpath)
        for name in sorted(dirnames):
            if (current / name).is_symlink():
                raise ValueError(f"Symlink in inspected tree: {(current / name).relative_to(root)}")
        dirnames.sort()
        for name in sorted(filenames):
            path = current / name
            relative = path.relative_to(root).as_posix()
            metadata = path.lstat()
            if not stat.S_ISREG(metadata.st_mode):
                raise ValueError(f"Non-regular member: {relative}")
            yield relative, metadata.st_size, lambda path=path: path.open("rb")


def _members_tar(path):
    with tarfile.open(path, "r:*") as archive:
        for member in archive:
            if not member.isfile():
                kind = "symlink" if member.issym() else "hardlink" if member.islnk() else "non-regular"
                raise ValueError(f"Archive {kind} member: {member.name}")
            yield member.name, member.size, lambda member=member: archive.extractfile(member)


def _members_zip(path):
    with zipfile.ZipFile(path) as archive:
        for info in archive.infolist():
            # Unix creators record a file type; plain permission bits mean a file.
            kind = stat.S_IFMT(info.external_attr >> 16)
            if info.is_dir() or (kind and kind != stat.S_IFREG):
                raise ValueError(f"Archive non-regular member: {info.filename}")
            if info.flag_bits & 0x1:
                raise ValueError(f"Encrypted archive member: {info.filename}")
            yield info.filename, info.file_size, lambda info=info: archive.open(info)


def _inspect_macos_app(target, profile, originals, root):
    """Check a strict app directory or canonical ZIP without extraction/execution."""
    import package_macos
    target = pathlib.Path(target)
    if target.is_dir():
        checked = release_policy.check(target, "macos", root=root, layout=profile.removeprefix("client-"))
        kind = "directory"
    elif target.is_file() and zipfile.is_zipfile(target):
        kind = "zip"
        directories, expected = release_policy.macos_members(profile == "client-macos-app-signed")
        names = sorted([d + "/" for d in directories] + list(expected))
        with zipfile.ZipFile(target) as archive:
            infos = archive.infolist()
            if [i.filename for i in infos] != names or archive.comment:
                raise ValueError("macOS app archive must contain exactly its owned bundle layout")
            for info in infos:
                directory = info.filename.endswith("/")
                canonical = package_macos._zip_info(info.filename, None if directory else {})
                if (info.external_attr != canonical.external_attr or info.flag_bits
                        or info.date_time != package_macos.ZIP_TIMESTAMP
                        or info.create_system != 3 or info.extra or info.comment
                        or info.compress_type != zipfile.ZIP_DEFLATED
                        or info.internal_attr or info.create_version != 20 or info.extract_version != 20):
                    raise ValueError("macOS app archive type, mode or metadata mismatch")
                maximum = 0 if directory else expected[info.filename]
                if (info.file_size > maximum
                        or (info.filename in release_policy.MACOS_SIGNATURE_FILES and not info.file_size)):
                    raise ValueError("macOS app member exceeds its byte limit")
            plist = archive.read(release_policy.MACOS_PLIST)
            declared = release_policy.validate_macos_plist(plist)
            rows, total = [], 0
            for name in expected:
                info = archive.getinfo(name)
                with archive.open(info) as handle:
                    if name == release_policy.MACOS_CLIENT:
                        release_policy._executable_format(handle, info.file_size, "macos")
                        handle.seek(0); release_policy.validate_macos_header(handle.read(32), declared)
                with archive.open(info) as handle:
                    header, digest, size, _ = _stream(handle, expected[name], False)
                if size != info.file_size:
                    raise ValueError("macOS app member size changed")
                rows.append({"path": name, "bytes": size, "sha256": digest}); total += size
            by_path = {row["path"]: row for row in rows}
            with (pathlib.Path(root) / "README.md").open("rb") as handle:
                owned_readme = hashlib.file_digest(handle, "sha256").hexdigest()
            if by_path[release_policy.MACOS_README]["sha256"] != owned_readme:
                raise ValueError("macOS app README must equal the owned root README")
            with (pathlib.Path(root) / release_policy.NOTICES_NAME).open("rb") as handle:
                owned_notices = hashlib.file_digest(handle, "sha256").hexdigest()
            if by_path[release_policy.MACOS_NOTICES]["sha256"] != owned_notices:
                raise ValueError("macOS app notices must equal the owned root notices")
            expected_icon = hashlib.sha256(icon_gen.icns_bytes()).hexdigest()
            if by_path[release_policy.MACOS_ICON]["sha256"] != expected_icon:
                raise ValueError("macOS app icon must equal the generated OpenCan.icns")
            if total > release_policy.MAX_TOTAL_BYTES:
                raise ValueError("macOS app exceeds total byte limit")
            checked = {"files": rows, "directories": list(directories),
                       "target": declared, "architecture": release_policy.MACOS_TARGETS[declared][0],
                       "total_bytes": total}
        package_macos.verify_archive(target, checked)
    else:
        raise ValueError("macOS app inspection requires a directory or ZIP")
    for row in checked["files"]:
        if row["sha256"] in originals or row["sha256"] in release_policy.ORIGINAL_BINARY_HASHES:
            raise ValueError(f"Member matches an original file digest: {row['path']}")
    tree = hashlib.sha256("".join(f"{r['path']}\0{r['sha256']}\n" for r in sorted(
        checked["files"], key=lambda row: row["path"])).encode()).hexdigest()
    return {"schema_version": 1, "profile": profile, "kind": kind,
            "members": len(checked["files"]), "total_bytes": checked["total_bytes"],
            "tree_sha256": tree, "files": checked["files"], "target": checked["target"],
            "architecture": checked["architecture"], "directories": checked["directories"]}


def inspect(target, profile, originals=frozenset(), root=release_policy.REPO):
    """Return member metadata or raise ValueError at the first violation."""
    if profile not in PROFILES:
        raise ValueError(f"Unsupported inspection profile: {profile}")
    target = pathlib.Path(target)
    if ".." in target.parts:
        raise ValueError("Inspected path cannot contain parent traversal")
    metadata = target.lstat()
    if profile in MACOS_APP_PROFILES:
        if not (stat.S_ISDIR(metadata.st_mode) or stat.S_ISREG(metadata.st_mode)):
            raise ValueError("Inspected app must not be a symlink or special file")
        return _inspect_macos_app(target, profile, originals, root)
    if stat.S_ISDIR(metadata.st_mode):
        members, kind = _members_directory(target), "directory"
    elif not stat.S_ISREG(metadata.st_mode):
        raise ValueError("Inspected path must be a regular archive or directory")
    elif zipfile.is_zipfile(target):
        members, kind = _members_zip(target), "zip"
    elif tarfile.is_tarfile(target):
        members, kind = _members_tar(target), "tar"
    else:
        raise ValueError("Unsupported archive format; expected a directory, tar or zip")
    limit = MAX_SOURCE_MEMBER_BYTES if profile == "source" else MAX_MEMBER_BYTES
    readme_digest = notices_digest = None
    if profile.startswith("client-"):
        with (pathlib.Path(root) / "README.md").open("rb") as handle:
            readme_digest = hashlib.file_digest(handle, "sha256").hexdigest()
        with (pathlib.Path(root) / release_policy.NOTICES_NAME).open("rb") as handle:
            notices_digest = hashlib.file_digest(handle, "sha256").hexdigest()
    seen, rows, total = set(), [], 0
    for name, size, opener in members:
        if len(rows) >= MAX_MEMBERS:
            raise ValueError(f"More than {MAX_MEMBERS} members")
        _check_name(name, profile, seen)
        is_bundled_font = profile == "source" and name in export_source.BUNDLED_FONTS
        member_limit = export_source.MAX_BUNDLED_FONT_BYTES if is_bundled_font else limit
        if size > member_limit:
            raise ValueError(f"Member exceeds {member_limit} bytes: {name}")
        with opener() as handle:
            head, digest, count, text = _stream(handle, member_limit, profile == "source" and not is_bundled_font)
        if count != size:
            raise ValueError(f"Member size changed while inspecting: {name}")
        _check_bytes(name, head, digest, profile, originals, readme_digest, notices_digest)
        if not text:
            raise ValueError(f"Source member is not NUL-free UTF-8 text: {name}")
        total += size
        rows.append({"path": name, "bytes": size, "sha256": digest})
    if profile.startswith("client-"):
        expected = {CLIENT_NAMES[profile], "README.md", release_policy.NOTICES_NAME}
        if {row["path"] for row in rows} != expected:
            raise ValueError("Client artifact must contain exactly its client, README.md and THIRD_PARTY_NOTICES.md")
        if total > release_policy.MAX_TOTAL_BYTES:
            raise ValueError("Client artifact exceeds the total byte limit")
    elif not rows:
        raise ValueError("Source export is empty")
    tree = hashlib.sha256("".join(f"{row['path']}\0{row['sha256']}\n" for row in sorted(
        rows, key=lambda row: row["path"])).encode()).hexdigest()
    return {"schema_version": 1, "profile": profile, "kind": kind, "members": len(rows),
            "total_bytes": total, "tree_sha256": tree, "original_digests_checked": len(originals),
            "files": rows}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    check = sub.add_parser("check", help="inspect a directory or archive")
    check.add_argument("target", type=pathlib.Path)
    check.add_argument("--profile", choices=PROFILES, required=True)
    check.add_argument("--original-digests", type=pathlib.Path,
                       help="local JSON digest list of the reference installation")
    check.add_argument("--summary", action="store_true", help="omit the per-file list")
    digests = sub.add_parser("digests", help="hash a local reference installation")
    digests.add_argument("installation", type=pathlib.Path)
    digests.add_argument("output", type=pathlib.Path)
    args = parser.parse_args()
    try:
        if args.command == "digests":
            print(f"Recorded {build_digests(args.installation, args.output)} original digests")
            return
        originals = load_digests(args.original_digests) if args.original_digests else frozenset()
        result = inspect(args.target, args.profile, originals)
        if args.summary:
            result.pop("files")
        print(json.dumps(result, sort_keys=True))
    except (OSError, ValueError, tarfile.TarError, zipfile.BadZipFile) as error:
        parser.exit(1, f"release-inspect: {error}\n")


if __name__ == "__main__":
    main()
