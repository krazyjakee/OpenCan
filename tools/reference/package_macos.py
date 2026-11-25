#!/usr/bin/env python3
"""Stage and archive an owned thin Mach-O build as a deterministic unsigned app.

The caller supplies a checked build and source identity. This tool never builds,
executes, signs, notarizes or embeds original data, and proves no native runtime.
"""
import argparse
import hashlib
import json
import os
import pathlib
import re
import shutil
import tempfile
import zipfile

import icon_gen
import release_policy

ZIP_TIMESTAMP = (1980, 1, 1, 0, 0, 0)


def _copy_stream(source, destination, expected_size):
    count = 0
    while chunk := source.read(min(release_policy.HASH_CHUNK_BYTES, expected_size + 1 - count)):
        count += len(chunk)
        if count > expected_size:
            raise ValueError("Staged input grew beyond its checked size")
        destination.write(chunk)
    if count != expected_size:
        raise ValueError("Staged input size changed while copying")


def _copy_checked(source, destination, entry, mode):
    metadata = release_policy._regular_stat(source, entry["bytes"])
    if metadata.st_size != entry["bytes"]:
        raise ValueError("Staged input size changed after allowlist check")
    with release_policy._open_regular(source, metadata) as handle:
        if release_policy._digest(handle, entry["bytes"], entry["bytes"]) != entry["sha256"]:
            raise ValueError("Staged input changed after allowlist check")
        handle.seek(0)
        with destination.open("xb") as output:
            _copy_stream(handle, output, entry["bytes"])
    destination.chmod(mode)
    metadata = release_policy._regular_stat(destination, entry["bytes"])
    with release_policy._open_regular(destination, metadata) as handle:
        if release_policy._digest(handle, entry["bytes"], entry["bytes"]) != entry["sha256"]:
            raise ValueError("Copied content differs from checked source")


def stage_app(flat_stage, app_stage, target, root=release_policy.REPO):
    """Create a new stage directory containing exactly the owned app bundle.

    Flat staging may use hardlinks; bundle files are independent regular copies.
    Existing destinations are never replaced. A failed new stage is removed.
    """
    if target not in release_policy.MACOS_TARGETS:
        raise ValueError(f"Unsupported macOS target: {target}")
    flat_stage, app_stage = pathlib.Path(flat_stage), pathlib.Path(app_stage)
    if ".." in app_stage.parts:
        raise ValueError("App staging directory cannot contain parent traversal")
    checked = release_policy.check(flat_stage, "macos", root=root)
    # Check the target before copying or creating an app stage.
    client_entry = checked["files"][0]
    source = flat_stage / client_entry["path"]
    metadata = release_policy._regular_stat(source, client_entry["bytes"])
    with release_policy._open_regular(source, metadata) as handle:
        header = handle.read(32)
    release_policy.validate_macos_header(header, target)
    app_stage.mkdir()
    try:
        for directory in release_policy.MACOS_DIRECTORIES:
            path = app_stage / directory
            path.mkdir(mode=0o755)
            path.chmod(0o755)
        for entry, relative, mode in [
            (checked["files"][0], release_policy.MACOS_CLIENT, 0o755),
            (checked["files"][1], release_policy.MACOS_README, 0o644),
            (checked["files"][2], release_policy.MACOS_NOTICES, 0o644),
        ]:
            _copy_checked(flat_stage / entry["path"], app_stage / relative, entry, mode)
        plist = app_stage / release_policy.MACOS_PLIST
        with plist.open("xb") as handle:
            handle.write(release_policy.macos_plist(target))
        plist.chmod(0o644)
        icon = app_stage / release_policy.MACOS_ICON
        with icon.open("xb") as handle:
            handle.write(icon_gen.icns_bytes())
        icon.chmod(0o644)
        result = release_policy.check(app_stage, "macos", root=root, layout="macos-app", target=target)
        # Keep the app's established client/README/plist rows and append notices.
        for index, expected in zip((0, 1, 3), checked["files"]):
            actual = result["files"][index]
            if (actual["bytes"], actual["sha256"]) != (expected["bytes"], expected["sha256"]):
                raise ValueError("App content differs from checked flat source")
        return result
    except BaseException:
        shutil.rmtree(app_stage)
        raise


def _members(checked):
    files = {entry["path"]: entry for entry in checked["files"]}
    return [(name, None if name.endswith("/") else files[name]) for name in sorted(
        [directory + "/" for directory in checked["directories"]] + list(files)
    )]


def _zip_info(name, entry):
    info = zipfile.ZipInfo(name, ZIP_TIMESTAMP)
    info.create_system = 3
    mode = 0o40755 if entry is None else (0o100755 if name == release_policy.MACOS_CLIENT else 0o100644)
    info.external_attr = mode << 16
    if entry is None:
        info.external_attr |= 0x10
    info.compress_type = zipfile.ZIP_DEFLATED
    return info


def verify_archive(output, checked):
    """Verify archived hashes and exact canonical ZIP member metadata in place."""
    expected = _members(checked)
    with zipfile.ZipFile(output, "r") as archive:
        members = archive.infolist()
        if archive.comment or [member.filename for member in members] != [name for name, _ in expected]:
            raise ValueError("macOS archive member allowlist/order mismatch")
        for member, (name, entry) in zip(members, expected):
            canonical = _zip_info(name, entry)
            if (member.date_time != ZIP_TIMESTAMP or member.create_system != 3
                    or member.external_attr != canonical.external_attr
                    or member.internal_attr or member.create_version != 20 or member.extract_version != 20
                    or member.compress_type != zipfile.ZIP_DEFLATED
                    or member.comment or member.extra or member.flag_bits
                    or member.file_size != (0 if entry is None else entry["bytes"])):
                raise ValueError("macOS archive member type, mode, size or metadata mismatch")
            with archive.open(member) as source:
                if entry is None:
                    if source.read(1):
                        raise ValueError("macOS archive directory contains bytes")
                elif release_policy._digest(source, entry["bytes"], entry["bytes"]) != entry["sha256"]:
                    raise ValueError("Archived content differs from checked source")


def archive_app(app_stage, output, checked):
    """Write a new canonical ZIP of an already checked app bundle."""
    created = False
    try:
        with output.open("xb") as raw:
            created = True
            with zipfile.ZipFile(raw, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
                for name, entry in _members(checked):
                    member = _zip_info(name, entry)
                    if entry is None:
                        archive.writestr(member, b"")
                        continue
                    source = app_stage / name
                    metadata = release_policy._regular_stat(source, entry["bytes"])
                    with release_policy._open_regular(source, metadata) as handle:
                        if release_policy._digest(handle, entry["bytes"], entry["bytes"]) != entry["sha256"]:
                            raise ValueError("Staged input changed after app allowlist check")
                        handle.seek(0)
                        with archive.open(member, "w") as destination:
                            _copy_stream(handle, destination, entry["bytes"])
            raw.flush()
            os.fsync(raw.fileno())
        verify_archive(output, checked)
    except BaseException:
        if created:
            output.unlink()
        raise


def package(stage, output, source_commit, target, root=release_policy.REPO):
    """Package flat owned inputs; return provenance and explicit delivery limits."""
    if re.fullmatch(r"[0-9a-f]{40}", source_commit) is None:
        raise ValueError("Source commit must be a full lowercase Git object ID")
    output = pathlib.Path(output)
    if not output.name.endswith(".zip") or ".." in output.parts:
        raise ValueError("Output must be a new .zip path without parent traversal")
    created = False
    try:
        with tempfile.TemporaryDirectory(prefix="w2-macos-", dir=output.parent) as temporary:
            app_stage = pathlib.Path(temporary) / "stage"
            checked = stage_app(stage, app_stage, target, root=root)
            archive_app(app_stage, output, checked)
            created = True
        with output.open("rb") as handle:
            digest = hashlib.file_digest(handle, "sha256").hexdigest()
        return {
            "schema_version": 1, "source_commit": source_commit,
            "platform": "macos", "layout": "macos-app", "target": target,
            "architecture": checked["architecture"],
            "archive": {"path": output.name, "bytes": output.stat().st_size, "sha256": digest},
            "contents": checked["files"], "directories": checked["directories"],
            "signing": "unsigned", "notarized": False,
            "data_folder": "The user explicitly selects an external original data folder; no original data is bundled.",
            "limits": "Caller-recorded owned build provenance. Packaging does not establish native runtime acceptance, signing or notarization.",
        }
    except BaseException:
        if created:
            output.unlink(missing_ok=True)
        raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage", type=pathlib.Path)
    parser.add_argument("output", type=pathlib.Path)
    parser.add_argument("--source-commit", required=True)
    parser.add_argument("--target", choices=release_policy.MACOS_TARGETS, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(package(args.stage, args.output, args.source_commit, args.target), sort_keys=True))
    except (OSError, ValueError, zipfile.BadZipFile, zipfile.LargeZipFile) as error:
        parser.exit(1, f"macos-package: {error}\n")


if __name__ == "__main__":
    main()
