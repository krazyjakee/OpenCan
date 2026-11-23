#!/usr/bin/env python3
"""Finalize checked cross-builds on native release runners."""

import argparse
import base64
import json
import os
import pathlib
import re
import subprocess
import tempfile

import package_installers
import package_macos
import release_inspect
import release_pipeline
import release_policy
import verify_installation


def input_release(work, platform):
    paths = list((work / "unsigned").glob("*.provenance.json"))
    if len(paths) != 1:
        raise ValueError("Expected one unsigned build provenance file")
    provenance, archive, inspected = package_installers.load(paths[0])
    if (provenance["source_commit"] != os.environ["GITHUB_SHA"]
            or provenance["platform"] != platform or provenance.get("signing")):
        raise ValueError("Unsigned build does not match this release job")
    client = next(row for row in inspected["files"] if row["path"] == verify_installation.CLIENTS[platform])
    for key in ("bytes", "sha256"):
        if client[key] != provenance["client"][key]:
            raise ValueError("Unsigned archive client differs from its build provenance")
    return provenance, archive, inspected


def stage_release(work, archive, inspected):
    stage = work / "stage"
    stage.mkdir()
    package_installers.extract(archive, inspected["files"], stage)
    for name in inspected.get("directories", []):
        (stage / name).chmod(0o755)
    return stage


def artifact(path):
    return {"path": path.name, "bytes": path.stat().st_size,
            "sha256": package_installers._digest(path)}


def record_release(provenance, archive, installer, signing):
    platform = provenance["platform"]
    inspected = release_inspect.inspect(archive, package_installers.profile(platform, signing))
    provenance["archive"] = {**artifact(archive), "members": inspected["files"]}
    provenance["installers"] = {installer.suffix[1:]: artifact(installer)}
    provenance["signing"] = signing
    path = archive.with_suffix(".provenance.json")
    path.write_text(json.dumps(provenance, indent=2) + "\n", encoding="utf-8", newline="\n")
    for path in (archive, installer):
        package_installers.write_checksum(path)


def windows(work, phase):
    provenance, archive, inspected = input_release(work, "windows")
    if phase == "stage-windows":
        stage_release(work, archive, inspected)
        return
    output = work / "out" / archive.name
    if phase == "package-windows":
        output.parent.mkdir()
        stage = work / "stage"
        release_pipeline.package_zip(stage, output, "windows", release_policy.REPO)
        with tempfile.TemporaryDirectory(prefix="w2-msi-") as temporary:
            package_installers.msi(stage, provenance["release_version"], output.with_suffix(""),
                                   pathlib.Path(temporary))
        return
    record_release(provenance, output, output.with_suffix(".msi"), {
        "method": "authenticode", "certificate_thumbprint": os.environ["WINDOWS_CERT_SHA1"],
    })


def notarize(path, key):
    auth = ["--key", str(key), "--key-id", os.environ["ASC_KEY_ID"],
            "--issuer", os.environ["ASC_ISSUER_ID"]]
    result = subprocess.run(["xcrun", "notarytool", "submit", str(path), *auth, "--wait",
                             "--timeout", "25m", "--output-format", "json"],
                            check=True, capture_output=True, text=True)
    submission = json.loads(result.stdout)
    print(f"Notarization for {path.name}: {submission['id']} ({submission['status']})", flush=True)
    if submission["status"] != "Accepted":
        subprocess.run(["xcrun", "notarytool", "log", submission["id"], *auth], check=False)
        raise ValueError(f"Notarization failed for {path.name}")


def macos(work):
    provenance, archive, inspected = input_release(work, "macos")
    if inspected["target"] != provenance["target"]:
        raise ValueError("Unsigned bundle architecture differs from its build provenance")
    stage = stage_release(work, archive, inspected)
    output = work / "out" / archive.name
    output.parent.mkdir()
    team = os.environ["APPLE_TEAM_ID"]
    if not re.fullmatch(r"[A-Z0-9]{10}", team):
        raise ValueError("APPLE_TEAM_ID must be a ten-character Apple team ID")
    identities = subprocess.check_output(["security", "find-identity", "-v", "-p", "codesigning"], text=True)
    identity, = re.findall(rf'^\s*\d+\) ([A-F0-9]{{40}}) "Developer ID Application: .* \({team}\)"$',
                           identities, flags=re.MULTILINE)
    app = stage / release_policy.MACOS_BUNDLE
    sign = ["codesign", "--force", "--sign", identity, "--timestamp"]
    subprocess.run([*sign, "--options", "runtime", str(app)], check=True)
    with tempfile.TemporaryDirectory(prefix="w2-notarize-") as temporary:
        scratch = pathlib.Path(temporary)
        key = scratch / "notary.p8"
        key.write_bytes(base64.b64decode(os.environ["ASC_KEY_P8_BASE64"]))
        submission = scratch / "app.zip"
        subprocess.run(["ditto", "-c", "-k", "--keepParent", str(app), str(submission)], check=True)
        notarize(submission, key)
        subprocess.run(["xcrun", "stapler", "staple", str(app)], check=True)
        (stage / release_policy.MACOS_SIGNATURE_DIRECTORY).chmod(0o755)
        for name in release_policy.MACOS_SIGNATURE_FILES:
            (stage / name).chmod(0o644)
        signing = {"method": "developer-id", "team_id": team, "notarized": True}
        checked = release_policy.check(stage, "macos", layout="macos-app-signed", target=provenance["target"])
        package_macos.archive_app(stage, output, checked)
        image = package_installers.dmg(stage, provenance["release_version"], output.with_suffix(""), scratch)
        subprocess.run([*sign, str(image)], check=True)
        notarize(image, key)
        subprocess.run(["xcrun", "stapler", "staple", str(image)], check=True)
        record_release(provenance, output, image, signing)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("phase", choices=("stage-windows", "package-windows", "finish-windows", "macos"))
    parser.add_argument("workdir", type=pathlib.Path)
    args = parser.parse_args()
    try:
        if args.phase == "macos":
            macos(args.workdir)
        else:
            windows(args.workdir, args.phase)
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        if isinstance(error, subprocess.CalledProcessError) and error.stderr:
            print(error.stderr)
        parser.exit(1, f"release-signing: {error}\n")


if __name__ == "__main__":
    main()
