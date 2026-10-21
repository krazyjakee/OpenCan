#!/usr/bin/env python3
"""Package a checked owned Linux preview as exactly client + root README + third-party notices.

Run only at the whole-issue final release gate. No build, game-data read, native
execution or network operation occurs here. The caller supplies build provenance;
the allowlist and content hashes establish bytes, not compiler reproducibility.
"""
import argparse
import gzip
import hashlib
import json
import os
import pathlib
import re
import tarfile

import release_policy


def package(stage, output, source_commit, root=release_policy.REPO):
    if re.fullmatch(r"[0-9a-f]{40}", source_commit) is None:
        raise ValueError("Source commit must be a full lowercase Git object ID")
    stage, output = pathlib.Path(stage), pathlib.Path(output)
    # This delivery has actual Linux acceptance. Other header profiles alone
    # do not authorize a runtime/platform support claim.
    checked = release_policy.check(stage, "linux", root=root)
    client = stage / "w2-client"
    metadata = release_policy._regular_stat(client, release_policy.MAX_CLIENT_BYTES)
    with release_policy._open_regular(client, metadata) as source:
        header = source.read(64)
    if header[4:6] != b"\x02\x01" or int.from_bytes(header[18:20], "little") != 62:
        raise ValueError("This preview supports the accepted Linux x86_64 ELF profile only")
    if not output.name.endswith(".tar.gz") or ".." in output.parts:
        raise ValueError("Output must be a new .tar.gz path without parent traversal")
    created = False
    try:
        with output.open("xb") as raw:
            created = True
            with gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0) as compressed:
                with tarfile.open(mode="w|", fileobj=compressed, format=tarfile.USTAR_FORMAT) as archive:
                    for entry in checked["files"]:
                        path = stage / entry["path"]
                        metadata = release_policy._regular_stat(path, entry["bytes"])
                        if metadata.st_size != entry["bytes"]:
                            raise ValueError("Staged input size changed after allowlist check")
                        with release_policy._open_regular(path, metadata) as source:
                            if release_policy._digest(source, entry["bytes"], entry["bytes"]) != entry["sha256"]:
                                raise ValueError("Staged input changed after allowlist check")
                            source.seek(0)
                            member = tarfile.TarInfo(entry["path"])
                            member.size = entry["bytes"]
                            member.mode = 0o755 if entry["path"] == "w2-client" else 0o644
                            member.mtime = member.uid = member.gid = 0
                            member.uname = member.gname = ""
                            archive.addfile(member, source)
            raw.flush()
            os.fsync(raw.fileno())
        # Check the bytes actually archived, including a same-size concurrent
        # input write during streaming. Never publish a successful partial file.
        with tarfile.open(output, "r:gz") as archive:
            members = archive.getmembers()
            if [member.name for member in members] != [entry["path"] for entry in checked["files"]]:
                raise ValueError("Archive member allowlist mismatch")
            for member, entry in zip(members, checked["files"]):
                if not member.isfile() or member.size != entry["bytes"]:
                    raise ValueError("Archive member type or size mismatch")
                with archive.extractfile(member) as source:
                    if release_policy._digest(source, entry["bytes"], entry["bytes"]) != entry["sha256"]:
                        raise ValueError("Archived content differs from checked source")
        with output.open("rb") as source:
            digest = hashlib.file_digest(source, "sha256").hexdigest()
        return {"schema_version": 1, "source_commit": source_commit,
                "platform": "linux", "architecture": "x86_64",
                "archive": {"path": output.name, "bytes": output.stat().st_size, "sha256": digest},
                "contents": checked["files"],
                "limits": "Owned build provenance is caller-recorded; excludes original assets/code/executables and source. Actual runtime acceptance is recorded separately."}
    except BaseException:
        if created:
            output.unlink(missing_ok=True)
        raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage", type=pathlib.Path)
    parser.add_argument("output", type=pathlib.Path)
    parser.add_argument("--source-commit", required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(package(args.stage, args.output, args.source_commit), sort_keys=True))
    except (OSError, ValueError, tarfile.TarError) as error:
        parser.exit(1, f"preview-package: {error}\n")


if __name__ == "__main__":
    main()
