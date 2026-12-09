#!/usr/bin/env python3
"""Build and package a checked commit directly in the shared checkout.

Hold one validation slot with CARGO_BUILD_JOBS=1 and CARGO_TARGET_DIR pointing
at that slot's warm target (GitHub Actions runners, hosted or self-hosted, run
on dedicated CI machines and are exempt). No source export, clone or private
build checkout is created. Compiler inputs must match HEAD and stay unchanged during the build.
Public-source inspection is metadata-only. Runtime/hardware QA is separate.
"""

import argparse
import datetime
import hashlib
import io
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tarfile
import tomllib
import zipfile
import zoneinfo

import export_source
import icon_gen
import package_installers
import package_preview
import release_inspect
import release_policy

TARGETS = {"linux": None, "windows": "x86_64-pc-windows-gnu", "macos": "x86_64-apple-darwin"}
CLIENT_FILES = {"linux": "w2-client", "windows": "w2-client.exe", "macos": "w2-client"}
SUPPORTED_TARGETS = {"linux": {"x86_64-unknown-linux-gnu"},
                     "windows": {"x86_64-pc-windows-gnu"},
                     "macos": {"x86_64-apple-darwin", "aarch64-apple-darwin"}}
# Each AND-term of a dependency licence must offer one of these.
PERMISSIVE = {"MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib",
              "BSL-1.0", "Unlicense", "0BSD", "Unicode-3.0", "Unicode-DFS-2016",
              "CC0-1.0"}
ZIP_EPOCH = (1980, 1, 1, 0, 0, 0)


def licence_permitted(expression):
    """True when every AND-term of an SPDX expression has a permissive choice."""
    if not expression:
        return False
    text = re.sub(r"\s+WITH\s+[A-Za-z0-9.+-]+", "", expression.replace("/", " OR "))
    for term in re.split(r"\s+AND\s+", text):
        choices = {choice.strip(" ()") for choice in re.split(r"\s+OR\s+", term)}
        if not choices & PERMISSIVE:
            return False
    return True


MPL_PACKAGES = frozenset({
    "symphonia", "symphonia-bundle-flac", "symphonia-codec-pcm", "symphonia-codec-vorbis", "symphonia-core",
    "symphonia-format-ogg", "symphonia-format-riff", "symphonia-metadata", "symphonia-utils-xiph",
})
MPL_VERSION = "0.5.5"
MPL_LICENSE_SHA256 = "c76f740d1521b9bed9ca7a04ad526c310493c62621b1341d623b431736533b30"


def verify_unmodified_registry(package, repo):
    """Compare MPL source to its locked cached crate archive, without extracting."""
    name, version = package["name"], package["version"]
    root = pathlib.Path(package["manifest_path"]).parent
    cache = root.parent.parent.parent / "cache" / root.parent.name / f"{name}-{version}.crate"
    lock = tomllib.loads((pathlib.Path(repo) / "Cargo.lock").read_text())
    pinned = [p for p in lock["package"] if p["name"] == name and p["version"] == version
              and p.get("source") == package["source"]]
    if len(pinned) != 1 or _digest(cache) != pinned[0].get("checksum"):
        raise ValueError(f"Unmodified MPL source requires its locked registry archive: {name}")
    seen, total = set(), 0
    with tarfile.open(cache, "r:gz") as archive:
        for member in archive:
            path = pathlib.PurePosixPath(member.name)
            if path.parts[0] != f"{name}-{version}" or any(p in (".", "..") for p in path.parts):
                raise ValueError(f"Invalid MPL registry archive path: {name}")
            if member.isdir():
                continue
            total += member.size
            if not member.isfile() or member.size > 8 * 1024 * 1024 or total > 64 * 1024 * 1024:
                raise ValueError(f"Invalid or oversized MPL registry source: {name}")
            relative = pathlib.Path(*path.parts[1:]); actual = root / relative
            if actual.is_symlink() or not actual.is_file() or actual.stat().st_size != member.size:
                raise ValueError(f"MPL dependency source was modified: {name}/{relative}")
            with archive.extractfile(member) as handle:
                expected = hashlib.file_digest(handle, "sha256").hexdigest()
            if _digest(actual) != expected:
                raise ValueError(f"MPL dependency source was modified: {name}/{relative}")
            seen.add(relative.as_posix())
    actual = {p.relative_to(root).as_posix() for p in root.rglob("*") if p.is_file()}
    if actual - seen - {".cargo-ok"}:
        raise ValueError(f"MPL dependency has additional source files: {name}")


def check_licences(metadata, repo=None):
    """Require a permissive choice or the reviewed unmodified MPL notice policy."""
    workspace = set(metadata["workspace_members"])
    counts = {}
    notices = None
    for package in metadata["packages"]:
        if package["id"] in workspace:
            continue
        expression = package.get("license")
        if not licence_permitted(expression):
            if (expression != "MPL-2.0" or package["name"] not in MPL_PACKAGES
                    or package["version"] != MPL_VERSION or repo is None
                    or not str(package.get("source", "")).startswith("registry+")):
                raise ValueError(f"Dependency licence is missing or not permitted: "
                                 f"{package['name']} {package['version']} ({expression})")
            if notices is None:
                notices = (pathlib.Path(repo) / "THIRD_PARTY_NOTICES.md").read_text()
                marker = "<!-- MPL-2.0 license text -->\n"
                if marker not in notices or hashlib.sha256(notices.split(marker, 1)[1].encode()).hexdigest() != MPL_LICENSE_SHA256:
                    raise ValueError("MPL requires its complete unmodified licence text in THIRD_PARTY_NOTICES.md")
            link = f"https://crates.io/api/v1/crates/{package['name']}/{package['version']}/download"
            if f"| {package['name']} | {package['version']} | MPL-2.0 |" not in notices or link not in notices:
                raise ValueError(f"MPL requires its exact-version source notice: {package['name']}")
            verify_unmodified_registry(package, repo)
        counts[expression] = counts.get(expression, 0) + 1
    return dict(sorted(counts.items()))


def archive_commit(repo, commit, destination):
    """Extract only the commit's allowlisted top-level trees without history."""
    # ls-tree and archive pathspecs are relative to the working directory.
    repo = subprocess.run(["git", "-C", str(repo), "rev-parse", "--show-toplevel"],
                          check=True, capture_output=True, text=True).stdout.strip()
    names = subprocess.run(["git", "-C", repo, "ls-tree", "--name-only", commit],
                           check=True, capture_output=True, text=True).stdout.split()
    wanted = export_source.ROOT_FILES | {"scripts"} | export_source.SOURCE_TREES
    selected = [name for name in names if name in wanted]
    if not selected:
        raise ValueError("Commit has no allowlisted source trees")
    data = subprocess.run(["git", "-C", repo, "archive", "--format=tar", commit, "--",
                           *selected], check=True, capture_output=True).stdout
    destination.mkdir(parents=True)
    with tarfile.open(fileobj=io.BytesIO(data)) as archive:
        archive.extractall(destination, filter="data")


def package_zip(stage, output, platform, root):
    """Write a deterministic three-member zip after the stage policy passes."""
    checked = release_policy.check(stage, platform, root=root)
    if not output.name.endswith(".zip") or output.exists():
        raise ValueError("Output must be a new .zip path")
    try:
        with zipfile.ZipFile(output, "x", compression=zipfile.ZIP_DEFLATED) as archive:
            for entry in checked["files"]:
                info = zipfile.ZipInfo(entry["path"], date_time=ZIP_EPOCH)
                info.compress_type = zipfile.ZIP_DEFLATED
                info.create_system = 3
                info.external_attr = (0o100755 if entry["path"] == CLIENT_FILES[platform]
                                      else 0o100644) << 16
                data = (stage / entry["path"]).read_bytes()
                if hashlib.sha256(data).hexdigest() != entry["sha256"]:
                    raise ValueError("Staged input changed after allowlist check")
                archive.writestr(info, data)
    except BaseException:
        output.unlink(missing_ok=True)
        raise
    return checked


def _digest(path):
    with path.open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def _run(command, cwd, env, log):
    with log.open("w") as stream:
        result = subprocess.run(command, cwd=cwd, env=env, stdout=stream, stderr=subprocess.STDOUT)
    if result.returncode:
        tail = "\n".join(log.read_text(errors="replace").splitlines()[-30:])
        raise RuntimeError(f"{' '.join(command)} exited {result.returncode}\n{tail}")


# The mingw linker stamps the COFF header time and keeps a symbol table naming
# rustc's random temporary objects; both would differ between clean rebuilds.
# On macOS, ThinLTO stages native rlibs (e.g. ring) under a random rustcXXXXXX
# directory; passing -Wl,-S drops STABS debug-map (N_OSO) paths before ld64/lld
# hashes the binary for LC_UUID, keeping a valid, deterministic LC_UUID.
# Stripping symbols on Linux also trims release binary size.
PLATFORM_RUSTFLAGS = {"linux": " -C strip=symbols",
                      "windows": " -C link-arg=-Wl,--no-insert-timestamp -C strip=symbols",
                      "macos": " -C link-arg=-Wl,-S -C strip=symbols"}
WINDRES = "x86_64-w64-mingw32-windres"


def windows_rc_source(version):
    """Windows resource script for OpenCan.ico and VS_VERSION_INFO."""
    base = version.partition("-")[0]
    major, minor, patch = (int(part) for part in base.split(".")[:3])
    return (
        '1 ICON "OpenCan.ico"\n\n'
        "1 VERSIONINFO\n"
        f"FILEVERSION {major},{minor},{patch},0\n"
        f"PRODUCTVERSION {major},{minor},{patch},0\n"
        "FILEOS 0x40004\n"
        "FILETYPE 0x1\n"
        "BEGIN\n"
        '  BLOCK "StringFileInfo"\n'
        "  BEGIN\n"
        '    BLOCK "040904B0"\n'
        "    BEGIN\n"
        '      VALUE "FileDescription", "OpenCan"\n'
        f'      VALUE "FileVersion", "{version}"\n'
        '      VALUE "InternalName", "w2-client"\n'
        '      VALUE "OriginalFilename", "w2-client.exe"\n'
        '      VALUE "ProductName", "OpenCan"\n'
        f'      VALUE "ProductVersion", "{version}"\n'
        "    END\n"
        "  END\n"
        '  BLOCK "VarFileInfo"\n'
        "  BEGIN\n"
        '    VALUE "Translation", 0x0409, 1200\n'
        "  END\n"
        "END\n"
    )


def compile_windows_resources(source, build_dir, log):
    """Compile OpenCan.ico and version info to a deterministic COFF .o if windres is on PATH."""
    windres = shutil.which(WINDRES)
    if not windres:
        return None
    manifest = tomllib.loads((pathlib.Path(source) / "Cargo.toml").read_text())
    version = manifest.get("workspace", {}).get("package", {}).get("version", release_policy.APP_VERSION)
    res_dir = pathlib.Path(build_dir) / "windows-res"
    res_dir.mkdir(parents=True, exist_ok=True)
    (res_dir / "OpenCan.ico").write_bytes(icon_gen.ico_bytes())
    rc = res_dir / "opencan.rc"
    rc.write_text(windows_rc_source(version), encoding="utf-8", newline="\n")
    obj = res_dir / "opencan.res.o"
    _run([windres, "-O", "coff", "-i", rc.name, "-o", obj.name], res_dir, dict(os.environ), log)
    data = bytearray(obj.read_bytes())
    if len(data) < 20:
        raise ValueError("Windows resource object is truncated")
    # Zero the 4-byte COFF TimeDateStamp (offset 4..8) so --repeat stays bit-identical.
    data[4:8] = b"\x00\x00\x00\x00"
    obj.write_bytes(data)
    return obj.resolve()


def _cargo_env(source, target_dir, platform="linux"):
    env = dict(os.environ)
    # The slot rule shares the development host; Actions runners (hosted or the
    # self-hosted CI VM) do not run there.
    if env.get("CARGO_BUILD_JOBS") != "1" and env.get("GITHUB_ACTIONS") != "true":
        raise ValueError("Run under one validation slot with CARGO_BUILD_JOBS=1")
    cargo_home = pathlib.Path(env.get("CARGO_HOME", pathlib.Path.home() / ".cargo")).resolve()
    # Shared machine: cap libtest parallelism unless the caller chose lower.
    env.setdefault("RUST_TEST_THREADS", "4")
    env.update(CARGO_TARGET_DIR=str(target_dir), CARGO_INCREMENTAL="0",
               RUSTFLAGS=f"--remap-path-prefix={source}=/w2 --remap-path-prefix={cargo_home}=/cargo"
                         + PLATFORM_RUSTFLAGS[platform])
    return env


def verify_export(source, env, logs):
    """Run the export's own tests to completion; report counts and failing names."""
    report = {}
    for label, command in (
            ("python", [sys.executable, "-m", "unittest", "discover", "-s", "tools/reference/tests"]),
            ("cargo", ["cargo", "test", "--offline", "--locked", "--workspace", "--no-fail-fast"])):
        log = logs / f"export-{label}-tests.log"
        with log.open("w") as stream:
            code = subprocess.run(command, cwd=source, env=env, stdout=stream,
                                  stderr=subprocess.STDOUT).returncode
        text = log.read_text(errors="replace")
        passed = sum(int(n) for n in re.findall(r"test result: \w+\. (\d+) passed", text))
        failed = sorted(set(re.findall(r"^    ([A-Za-z_][\w:]*)$", text, re.MULTILINE)))
        if label == "python":
            ran = re.search(r"^Ran (\d+) tests", text, re.MULTILINE)
            passed = int(ran[1]) if ran and code == 0 else passed
        report[label] = {"command": " ".join(command[1:] if label == "python" else command),
                         "exit": code, "passed": passed, "failed": failed}
    return report


def selected_target(platform, target=None):
    if platform not in TARGETS:
        raise ValueError(f"Unsupported pipeline platform: {platform}")
    if target is not None and target not in SUPPORTED_TARGETS[platform]:
        raise ValueError(f"Unsupported {platform} target: {target}")
    return target if target is not None else TARGETS[platform]


def dependency_build_command(metadata, target=None):
    """Best-effort prewarm of registry packages, never workspace code.

    The release build still compiles workspace code and may rebuild registry
    packages whose features differ from this warm graph.
    """
    workspace = set(metadata["workspace_members"])
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    selected = set()
    for identity in workspace:
        for dependency in nodes[identity]["deps"]:
            package = packages[dependency["pkg"]]
            if str(package.get("source", "")).startswith("registry+"):
                selected.add(package["id"])
    if not selected:
        raise ValueError("No registry dependencies to prebuild")
    command = ["cargo", "build", "--release", "--offline", "--locked"]
    for identity in sorted(selected, key=lambda key: (packages[key]["name"], packages[key]["version"])):
        package = packages[identity]
        command += ["-p", f"{package['name']}@{package['version']}"]
    if target:
        command += ["--target", target]
    return command


def prebuild_dependencies(repo, workdir, platform, target=None):
    """Compile external dependencies before a short workspace-source freeze."""
    target = selected_target(platform, target)
    repo = pathlib.Path(repo).resolve(); workdir = pathlib.Path(workdir).resolve()
    target_dir = os.environ.get("CARGO_TARGET_DIR")
    if not target_dir:
        raise ValueError("CARGO_TARGET_DIR must select the held validation slot's warm target")
    env = _cargo_env(repo, pathlib.Path(target_dir).resolve(), platform)
    command = ["cargo", "metadata", "--offline", "--locked", "--format-version", "1"]
    command += ["--filter-platform", target or "x86_64-unknown-linux-gnu"]
    metadata = json.loads(subprocess.run(command, cwd=repo, env=env, check=True, capture_output=True, text=True).stdout)
    build = dependency_build_command(metadata, target)
    workdir.mkdir(parents=True, exist_ok=True)
    _run(build, repo, env, workdir / f"prebuild-{platform}.log")
    receipt = {"schema_version": 1, "platform": platform, "target": target,
               "command": build, "workspace_sources_compiled": False,
               "cargo_lock_sha256": _digest(repo / "Cargo.lock"),
               "limits": "Registry prewarm only. The release build may rebuild dependencies; no client artifact or source/runtime acceptance."}
    (workdir / f"prebuild-{platform}.json").write_text(json.dumps(receipt, indent=2)+"\n")
    return receipt


def source_manifest(repo, commit, originals=frozenset(), allow_head_move=False):
    """Inspect allowlisted source without copying it; bind compiler inputs to HEAD."""
    repo = pathlib.Path(subprocess.run(
        ["git", "-C", str(repo), "rev-parse", "--show-toplevel"], check=True,
        capture_output=True, text=True).stdout.strip())
    head = subprocess.run(["git", "-C", str(repo), "rev-parse", "HEAD"], check=True,
                          capture_output=True, text=True).stdout.strip()
    if head != commit:
        ancestry = subprocess.run(["git", "-C", str(repo), "merge-base", "--is-ancestor", commit, head], capture_output=True)
        if not allow_head_move or ancestry.returncode:
            raise ValueError("Build directly in the shared checkout at the requested HEAD; do not switch or copy source")
    tracked = set(subprocess.run(["git", "-C", str(repo), "ls-files", "-z"], check=True,
                                capture_output=True, text=True).stdout.split("\0"))
    dirty = set(subprocess.run(["git", "-C", str(repo), "diff", "--name-only", "HEAD", "--"],
                              check=True, capture_output=True, text=True).stdout.splitlines())
    def compiler_input(name):
        return (pathlib.PurePosixPath(name).suffix in {".rs", ".toml", ".wgsl"}
                or name in export_source.BUNDLED_FONTS
                or name in {"Cargo.lock", "README.md", "THIRD_PARTY_NOTICES.md"})
    changed_inputs = sorted(name for name in dirty if compiler_input(name))
    if changed_inputs:
        raise ValueError(f"Publish compiler/release inputs before packaging: {changed_inputs[0]}")
    rows, inputs, seen, total = [], [], set(), 0
    for path in export_source.source_files(repo):
        name = path.relative_to(repo).as_posix()
        release_inspect._check_name(name, "source", seen)
        is_bundled_font = name in export_source.BUNDLED_FONTS
        member_limit = (export_source.MAX_BUNDLED_FONT_BYTES
                        if is_bundled_font else release_inspect.MAX_SOURCE_MEMBER_BYTES)
        with path.open("rb") as stream:
            header, digest, size, text = release_inspect._stream(
                stream, member_limit, not is_bundled_font)
        release_inspect._check_bytes(name, header, digest, "source", originals, None)
        if not text:
            raise ValueError(f"Source input is not NUL-free UTF-8: {name}")
        row = {"path": name, "bytes": size, "sha256": digest}
        rows.append(row); total += size
        if compiler_input(name):
            if name not in tracked or name in dirty:
                raise ValueError(f"Publish compiler/release inputs before packaging: {name}")
            inputs.append(row)
    def tree(entries):
        return hashlib.sha256("".join(f"{r['path']}\0{r['sha256']}\n" for r in entries).encode()).hexdigest()
    return {"repo": str(repo), "commit": commit, "observed_head": head, "files": len(rows), "tree_sha256": tree(rows),
            "total_bytes": total, "original_digests_checked": len(originals),
            "compiler_inputs": inputs, "compiler_inputs_sha256": tree(inputs),
            "dirty_non_build_paths": sorted(dirty - {r['path'] for r in inputs}),
            "source_copy_created": False}


def build_once(repo, commit, build, platform, originals, logs, verify, target=None, force=False,
               linux_sysroot=None):
    """Inspect and build in place using the caller's held warm validation target."""
    target = selected_target(platform, target)
    manifest = source_manifest(repo, commit, originals)
    source = pathlib.Path(manifest["repo"])
    target_dir = os.environ.get("CARGO_TARGET_DIR")
    if not target_dir:
        raise ValueError("CARGO_TARGET_DIR must select the held validation slot's warm target")
    target_dir = pathlib.Path(target_dir).resolve()
    if platform == "macos" and sys.platform != "darwin":
        sdk = os.environ.get("SDKROOT")
        if not sdk or not pathlib.Path(sdk).is_dir():
            raise ValueError("A macOS host or a licensed SDK is required for a Darwin build; no SDK is downloaded")
    env = _cargo_env(source, target_dir, platform)
    build_env = dict(env)
    windows_res = None
    if platform == "windows":
        windows_res = compile_windows_resources(source, build, logs / "windres-windows.log")
        if windows_res is not None:
            build_env["RUSTFLAGS"] += f" -C link-arg={windows_res}"
    metadata = subprocess.run(["cargo", "metadata", "--offline", "--locked", "--format-version", "1",
                               "--filter-platform",
                               target or "x86_64-unknown-linux-gnu"],
                              cwd=source, env=env, check=True, capture_output=True, text=True).stdout
    licences = check_licences(json.loads(metadata), source)
    if force:
        clean = ["cargo", "clean", "--release", "-p", "w2-client"]
        if target: clean += ["--target", target]
        _run(clean, source, build_env, logs / f"clean-{platform}.log")
    baseline = None
    if linux_sysroot is not None:
        if platform != "linux":
            raise ValueError("The Linux sysroot option requires the Linux platform")
        import linux_sysroot as baseline_tool
        baseline = baseline_tool.verify(linux_sysroot)
    command = ["cargo", "rustc" if baseline else "build", "--release", "--offline", "--locked", "-p", "w2-client"]
    if target: command += ["--target", target]
    if baseline:
        # Extra rustc arguments apply only to the binary, preserving the warm
        # dependency/library artifacts. Symbol versions are selected at link.
        command += ["--bin", "w2-client", "--", "-C", f"linker={baseline['linker']}"]
    _run(command, source, build_env, logs / f"build-{platform}.log")
    if baseline and baseline_tool.verify(linux_sysroot) != baseline:
        raise ValueError("Linux sysroot inputs changed during the final link")
    after = source_manifest(source, commit, originals, allow_head_move=True)
    if after["compiler_inputs_sha256"] != manifest["compiler_inputs_sha256"]:
        raise ValueError("Compiler inputs changed during the build; no artifact is published")
    client = target_dir / (target or "") / "release" / CLIENT_FILES[platform]
    if baseline:
        baseline["observed_glibc_floor"] = baseline_tool.check_abi(client, baseline["max_glibc"])
    verified = verify_export(source, env, logs) if verify else None
    if verify and source_manifest(source, commit, originals, allow_head_move=True)["compiler_inputs_sha256"] != manifest["compiler_inputs_sha256"]:
        raise ValueError("Compiler inputs changed during verification")
    return {"source": source, "client": client, "export_files": manifest["files"],
            "inspection": manifest, "licences": licences, "verified": verified,
            "build_command": command, "target": target,
            "linux_sysroot": baseline,
            "rustflags": "--remap-path-prefix=<checkout>=/w2 --remap-path-prefix=<CARGO_HOME>=/cargo"
                         + PLATFORM_RUSTFLAGS[platform]
                         + (" -C link-arg=<windows-res.o>" if windows_res is not None else "")}


def check_release_version(version, root):
    """Accept the source workspace version, optionally with a pre-release suffix."""
    workspace = tomllib.loads((pathlib.Path(root) / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    match = release_policy.RELEASE_VERSION.fullmatch(version)
    if match is None or match[1] != workspace:
        raise ValueError(f"Release version must be {workspace} or {workspace}-<pre-release>, not {version!r}")
    return version


def artifact_name(commit, platform, target=None, release_version=None):
    architecture = "aarch64" if target and target.startswith("aarch64-") else "x86_64"
    if release_version:
        return f"opencan-{release_version}-{platform}-{architecture}"
    return f"w2-client-{commit[:12]}-{platform}-{architecture}"


def run(repo, commit, workdir, platform, originals=frozenset(), repeat=False, verify=False, target=None,
        linux_sysroot=None, release_version=None):
    repo, workdir = pathlib.Path(repo).resolve(), pathlib.Path(workdir).resolve()
    if re.fullmatch(r"[0-9a-f]{40}", commit) is None:
        raise ValueError("Commit must be a full lowercase Git object ID")
    target = selected_target(platform, target)
    if release_version is not None:
        check_release_version(release_version, repo)
    logs = workdir / "logs"
    out = workdir / "out"
    for directory in (logs, out):
        directory.mkdir(parents=True, exist_ok=True)
    build = workdir / "build"
    first = build_once(repo, commit, build, platform, originals, logs, verify, target,
                       linux_sysroot=linux_sysroot)
    client_digest = _digest(first["client"])
    reproduced = None
    if repeat:
        kept = out / f"first-{CLIENT_FILES[platform]}"
        shutil.copy2(first["client"], kept)
        second = build_once(repo, commit, build, platform, originals, logs, False, target, force=True,
                            linux_sysroot=linux_sysroot)
        reproduced = _digest(second["client"]) == client_digest
        if not reproduced:
            raise ValueError("Owned-client rebuild produced a different client digest")
        kept.unlink()
        first = {**first, "source": second["source"], "client": second["client"]}
    stage = workdir / "stage"
    if stage.exists():
        shutil.rmtree(stage)
    stage.mkdir()
    os.link(first["client"], stage / CLIENT_FILES[platform])
    shutil.copy2(first["source"] / "README.md", stage / "README.md")
    shutil.copy2(first["source"] / "THIRD_PARTY_NOTICES.md", stage / "THIRD_PARTY_NOTICES.md")
    name = artifact_name(commit, platform, target, release_version)
    if platform == "linux":
        archive = out / f"{name}.tar.gz"
        archive.unlink(missing_ok=True)
        package_preview.package(stage, archive, commit, root=first["source"])
    else:
        archive = out / f"{name}.zip"
        archive.unlink(missing_ok=True)
        if platform == "macos":
            import package_macos
            package_macos.package(stage, archive, commit, target, root=first["source"])
        else:
            package_zip(stage, archive, platform, first["source"])
    profile = "client-macos-app" if platform == "macos" else f"client-{platform}"
    artifact = release_inspect.inspect(archive, profile, originals, root=first["source"])
    verification_failed = bool(first["verified"]) and any(
        row["exit"] for row in first["verified"].values())
    toolchain = subprocess.run(["rustc", "-vV"], cwd=first["source"], check=True,
                               capture_output=True, text=True).stdout.strip().splitlines()
    provenance = {
        "schema_version": 2,
        "source_mode": "shared-checkout",
        "source_commit": commit,
        "release_version": release_version,
        "platform": platform,
        "target": target or "x86_64-unknown-linux-gnu",
        "export": {"created": False, "files": first["export_files"], "tree_sha256": first["inspection"]["tree_sha256"],
                   "total_bytes": first["inspection"]["total_bytes"],
                   "original_digests_checked": len(originals), "source_copy_created": False},
        "source_inputs": {"tree_sha256": first["inspection"]["compiler_inputs_sha256"],
                          "files": first["inspection"]["compiler_inputs"],
                          "dirty_non_build_paths": first["inspection"]["dirty_non_build_paths"]},
        "cargo_lock_sha256": _digest(first["source"] / "Cargo.lock"),
        "toolchain": toolchain,
        "build": {"command": first["build_command"], "rustflags": first["rustflags"],
                  "environment": {"CARGO_BUILD_JOBS": os.environ.get("CARGO_BUILD_JOBS", "default"),
                                  "CARGO_INCREMENTAL": "0",
                                  "RUNNER_ENVIRONMENT": os.environ.get("RUNNER_ENVIRONMENT"),
                                  "GITHUB_ACTIONS": os.environ.get("GITHUB_ACTIONS")},
                  "build_root": str(first["source"]), "target_directory": str(first["client"].parent)},
        "linux_sysroot": first["linux_sysroot"],
        "dependency_licences": first["licences"],
        "export_verification": first["verified"],
        "client": {"path": CLIENT_FILES[platform], "sha256": client_digest,
                   "bytes": first["client"].stat().st_size},
        "reproduced_at_same_build_root": reproduced,
        "archive": {"path": archive.name, "sha256": _digest(archive), "bytes": archive.stat().st_size,
                    "members": [{k: row[k] for k in ("path", "bytes", "sha256")} for row in artifact["files"]]},
        "limits": "Excludes original game files, analysis databases, captures and local caches; "
                  "runtime/platform acceptance is recorded separately.",
        "finished_london": datetime.datetime.now(zoneinfo.ZoneInfo("Europe/London")).isoformat(),
    }
    (out / f"{name}.provenance.json").write_text(json.dumps(provenance, indent=2) + "\n")
    package_installers.write_checksum(archive)
    shutil.rmtree(stage)
    if verification_failed:
        raise RuntimeError("Export verification failed; see export_verification in "
                           f"{name}.provenance.json")
    return provenance


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("commit")
    parser.add_argument("workdir", type=pathlib.Path)
    parser.add_argument("--platform", choices=sorted(TARGETS), default="linux")
    parser.add_argument("--original-digests", type=pathlib.Path)
    parser.add_argument("--repeat", action="store_true", help="rebuild the owned client package at the same source/target root and compare digests")
    parser.add_argument("--verify-export", "--verify-checkout", dest="verify_export", action="store_true",
                        help="run Python and default-feature Cargo tests in the shared checkout")
    parser.add_argument("--prebuild-dependencies", action="store_true", help="prewarm registry dependencies only, before the workspace source freeze")
    parser.add_argument("--target", help="explicit supported target triple, required to select Apple Silicon")
    parser.add_argument("--linux-sysroot", type=pathlib.Path,
                        help="verified linux_sysroot.py receipt directory for the final link")
    parser.add_argument("--release-version",
                        help="name artifacts opencan-<version>-<platform>-<arch>; must be the workspace version")
    args = parser.parse_args()
    try:
        if args.prebuild_dependencies:
            result = prebuild_dependencies(release_policy.REPO, args.workdir, args.platform, args.target)
            print(json.dumps(result, sort_keys=True)); return
        originals = (release_inspect.load_digests(args.original_digests)
                     if args.original_digests else frozenset())
        result = run(release_policy.REPO, args.commit, args.workdir, args.platform, originals,
                     args.repeat, args.verify_export, args.target, args.linux_sysroot,
                     args.release_version)
        print(json.dumps({k: result[k] for k in ("source_commit", "release_version", "platform", "client", "archive",
                                                  "reproduced_at_same_build_root")}, sort_keys=True))
    except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"release-pipeline: {error}\n")


if __name__ == "__main__":
    main()
