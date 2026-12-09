"""Check the owned client source/dependency boundary without executing Cargo.

This conservative lexical policy is not a Rust compiler or a malicious-source
sandbox. It checks owned sources and direct dependency declarations, not the
implementation of approved transitive dependencies or external build settings.
New dependencies, source inclusion and build scripts require policy review.
"""

from __future__ import annotations

import argparse
from collections.abc import Iterator
import hashlib
import os
from pathlib import Path
import re
import tomllib

import export_source


REPO = Path(__file__).resolve().parents[2]
MEMBERS = {
    "crates/w2-app": "w2-app",
    "crates/w2-assets": "w2-assets",
    "crates/w2-client": "w2-client",
    "crates/w2-ui": "w2-ui",
    "crates/w2-content": "w2-content",
    "crates/w2-formats": "w2-formats",
    "crates/w2-render": "w2-render",
    "crates/w2-replay": "w2-replay",
    "crates/w2-platform": "w2-platform",
    "crates/w2-sim": "w2-sim",
    "crates/w2-terrain": "w2-terrain",
    "tools/asset-inspect": "w2-asset-inspect",
    "crates/w2-net": "w2-net",
    "crates/w2-update": "w2-update",
}
DEPENDENCIES = {
    "w2-assets": {"w2-formats": {"path": "../w2-formats"}},
    "w2-client": {
        name: {"path": f"../{name}"}
        for name in ("w2-app", "w2-assets", "w2-content", "w2-formats", "w2-render", "w2-sim", "w2-net", "w2-platform", "w2-replay", "w2-terrain", "w2-ui", "w2-update")
    },
    "w2-asset-inspect": {
        name: {"path": f"../../crates/{name}"}
        for name in ("w2-assets", "w2-formats")
    },
}
# Native UI owns window/input, GPU presentation, local system font reads,
# clipboard, native accessibility and a file dialog. No game-executable
# launch, network or game-rule capability is added. The simulation and CPU rendering crates stay pure.
DEPENDENCIES["w2-ui"] = {
    "accesskit": "=0.24.1",
    "accesskit_winit": "=0.32.2",
    "winit": {"version": "=0.30.13", "default-features": False, "features": ["x11", "wayland", "rwh_06"]},
    "wgpu": {"version": "=30.0.1", "default-features": False, "features": ["vulkan", "gles", "metal", "dx12", "wgsl"]},
    "pollster": "=0.4.0",
    "ab_glyph": "=0.2.32",
    "arboard": {"version": "=3.6.1", "default-features": False},
    # Native open-file dialog for locating the game: Win32 IFileOpenDialog,
    # AppKit NSOpenPanel or the xdg-desktop-portal FileChooser over D-Bus. When
    # no portal is running, rfd itself falls back to the system `zenity`
    # dialog. Only the chosen path is returned; nothing selected is executed.
    "rfd": "=0.17.2",
}
# #96: already transitive through accesskit_winit. The native Windows host
# applies UIA trees in callbacks and raises notifications between event pumps,
# on the owning thread. No AT feature, process or game capability is disabled.
UI_WINDOWS_DEPENDENCY = {"accesskit_windows": "=0.32.1"}
AUDIO_DEPENDENCY = {"rodio": {"version": "=0.22.2", "default-features": False, "features": ["playback", "wav", "vorbis", "flac"]}}
CONTROLLER_DEPENDENCY = {"gilrs": {"version": "=0.11.2", "default-features": False, "features": ["wgi"]}}
# Host input only. Gilrs owns native device enumeration/reads and hotplug;
# no original executable, network or simulation capability is granted.
DEPENDENCIES["w2-platform"] = {**AUDIO_DEPENDENCY, **CONTROLLER_DEPENDENCY}
# Approved memory-only hashing consumer. sha2 selects its built-in runtime
# CPU backend; standard/multiblock digest vectors and canonical/replay tests
# cover byte equivalence. No optional asm/native-library feature is enabled.
# Transitive CPU/compiler probing grants no owned/direct host capability.
DEPENDENCIES["w2-client"]["sha2"] = {
    "version": "=0.10.9", "default-features": False
}
# #89 native session transport. rusty_enet 0.4.0 is a pure-Rust translation of
# the reference ENet C library (MIT): no native library, build script or C
# toolchain on any desktop OS; its unsafe code stays inside the translated
# protocol core. The hosting or joining player's client owns its UDP sockets
# (std::net, as for Noray/nohub); no process launch, filesystem or simulation
# capability is granted, and offline hotseat opens no socket. getrandom draws
# per-join reconnect tokens from the operating system's secure source.
DEPENDENCIES["w2-client"]["rusty_enet"] = {
    "version": "=0.4.0", "default-features": False, "features": ["std"]
}
DEPENDENCIES["w2-client"]["getrandom"] = {"version": "=0.3.4", "default-features": False}
# Memory-only, bounded mission LEV inflation and exact known-file identity.
# No native zlib, executable, filesystem or network capability is granted.
DEPENDENCIES["w2-formats"] = {
    "flate2": {"version": "=1.1.10", "default-features": False, "features": ["rust_backend"]},
    "sha2": {"version": "=0.10.9", "default-features": False},
}
DEPENDENCIES["w2-replay"] = {
    "sha2": {"version": "=0.10.9", "default-features": False},
}
# Generated pixels/placements use only existing pure arithmetic/RNG/indexed
# drawing. Asset access, jobs, files and normal factory integration stay client.
DEPENDENCIES["w2-terrain"] = {
    name: {"path": f"../{name}"}
    for name in ("w2-content", "w2-render", "w2-sim")
}

# Release updates: HTTPS GETs to the project's GitHub releases only, through
# ureq's pure-Rust rustls client on ring, trusting the operating system's
# certificate store (no bundled CA list). The archive is checked against its
# published SHA-256 and unpacked in memory by owned tar/zip readers; the new
# client is written beside the old one and swapped by rename, and the player
# restarts. An MSI install instead gets its checked MSI run by msiexec, and a
# .deb/.rpm install its checked package run by the system package manager
# under pkexec (see INSTALLER_LAUNCH). No game data, simulation or socket server.
DEPENDENCIES["w2-update"] = {
    "ureq": {"version": "=3.5.0", "default-features": False,
             "features": ["rustls-no-provider", "_ring", "platform-verifier"]},
    "sha2": {"version": "=0.10.9", "default-features": False},
    "flate2": {"version": "=1.1.10", "default-features": False, "features": ["rust_backend"]},
}

# Session protocol is memory-only: no transport, filesystem or host clock.
DEPENDENCIES["w2-net"] = {
    "w2-sim": {"path": "../w2-sim"},
    "sha2": {"version": "=0.10.9", "default-features": False},
}

MAX_MANIFEST_BYTES = 64 * 1024
MAX_SOURCE_BYTES = 2 * 1024 * 1024
SOURCE_ROOTS = ("src", "examples", "tests")
# no_std crates whose sources, tests included, may not name std or extern
# crates other than alloc/core.
PURE = {"w2-content", "w2-net", "w2-replay", "w2-sim", "w2-terrain"}
SAFE_PROCESS_ITEMS = {"exit", "id", "ExitCode"}
# The reviewed production launches: the updater hands a release installer it
# has checked against the published SHA-256 to the system's own installer —
# an MSI to msiexec (per-user Windows install), or a .deb/.rpm to apt-get,
# dpkg, dnf, zypper or rpm under pkexec (#105), found only in system binary
# folders, never PATH. `rpm --query --file` asks which package owns the
# client. Only this file may name process::Command.
INSTALLER_LAUNCH = ("w2-update", "src/msi.rs")


def _owned_path(root: Path, relative: str) -> Path:
    path = Path(relative)
    if path.is_absolute() or ".." in path.parts:
        raise ValueError(f"external source path: {relative}")
    current = root
    for part in path.parts:
        current /= part
        if current.is_symlink():
            raise ValueError(f"symlink in owned source: {current}")
    return current


def _read(path: Path, limit: int) -> str:
    if path.stat().st_size > limit:
        raise ValueError(f"input exceeds policy bound: {path}")
    with path.open("rb") as stream:
        data = stream.read(limit + 1)
    if len(data) > limit:
        raise ValueError(f"input exceeds policy bound: {path}")
    return data.decode("utf-8")


def _manifest(path: Path) -> dict:
    return tomllib.loads(_read(path, MAX_MANIFEST_BYTES))


def _tokens(source: str) -> list[str]:
    """Remove comments/literals while retaining identifiers and punctuation."""
    result = []
    i = 0
    while i < len(source):
        if source[i].isspace():
            i += 1
        elif source.startswith("//", i):
            end = source.find("\n", i + 2)
            i = len(source) if end < 0 else end + 1
        elif source.startswith("/*", i):
            depth = 1
            i += 2
            while depth and i < len(source):
                if source.startswith("/*", i):
                    depth += 1
                    i += 2
                elif source.startswith("*/", i):
                    depth -= 1
                    i += 2
                else:
                    i += 1
            if depth:
                raise ValueError("unterminated source comment")
        else:
            raw = re.match(r'(?:br|r)(#{0,255})"', source[i:])
            if raw:
                terminator = '"' + raw.group(1)
                end = source.find(terminator, i + raw.end())
                if end < 0:
                    raise ValueError("unterminated raw source literal")
                i = end + len(terminator)
                result.append("<literal>")
                continue
            if source[i] == '"' or source.startswith('b"', i):
                i += 2 if source[i] == "b" else 1
                while i < len(source) and source[i] != '"':
                    i += 2 if source[i] == "\\" else 1
                if i >= len(source):
                    raise ValueError("unterminated source literal")
                i += 1
                result.append("<literal>")
                continue
            # A char literal has a closing quote; lifetimes do not.
            char = re.match(r"(?:b)?'(?:\\(?:u\{[0-9a-fA-F_]+\}|x[0-9a-fA-F]{2}|.)|[^'\\\n])'", source[i:])
            if char:
                i += char.end()
                result.append("<literal>")
                continue
            identifier = re.match(r"(?:r#)?[A-Za-z_][A-Za-z_0-9]*", source[i:])
            if identifier:
                result.append(identifier.group().removeprefix("r#"))
                i += identifier.end()
            elif source.startswith("::", i):
                result.append("::")
                i += 2
            else:
                result.append(source[i])
                i += 1
    return result


def _without_unit_tests(tokens: list[str]) -> list[str]:
    """Exclude only exact cfg(test) items, never mixed production/test cfgs."""
    result = []
    i = 0
    attribute = ["#", "[", "cfg", "(", "test", ")", "]"]
    while i < len(tokens):
        if tokens[i:i + len(attribute)] != attribute:
            result.append(tokens[i])
            i += 1
            continue
        i += len(attribute)
        # Skip subsequent attributes and the item through its body/semicolon.
        brackets = 0
        while i < len(tokens):
            token = tokens[i]
            i += 1
            if token in ("[", "("):
                brackets += 1
            elif token in ("]", ")"):
                brackets -= 1
            elif not brackets and token == ";":
                break
            elif not brackets and token == "{":
                depth = 1
                while depth and i < len(tokens):
                    depth += (tokens[i] == "{") - (tokens[i] == "}")
                    i += 1
                if depth:
                    raise ValueError("unbalanced test fixture body")
                break
        else:
            raise ValueError("unterminated cfg(test) item")
    return result


def _use_paths(tokens: list[str]) -> list[list[str]]:
    """Flatten Rust use trees so grouped and aliased imports get checked."""
    paths = []

    def tree(index: int, prefix: list[str]) -> int:
        path = list(prefix)
        while index < len(tokens):
            token = tokens[index]
            if token == "{":
                index += 1
                while index < len(tokens) and tokens[index] != "}":
                    index = tree(index, path)
                    if index < len(tokens) and tokens[index] == ",":
                        index += 1
                    elif index < len(tokens) and tokens[index] != "}":
                        raise ValueError("unsupported use tree")
                if index >= len(tokens):
                    raise ValueError("unterminated use tree")
                return index + 1
            if token in (",", ";", "}"):
                paths.append(path)
                return index
            if token == "as":
                paths.append(path)
                return index + 2
            if token != "::":
                path.append(token)
            index += 1
        raise ValueError("unterminated use declaration")

    for i, token in enumerate(tokens):
        if token == "use":
            tree(i + 1, [])
    return paths


def _check_source(source: str, fixture: bool, pure: bool = False, native_shader: str | None = None,
                  launch: bool = False, bundled_fonts: tuple[str, ...] = ()) -> None:
    safe = SAFE_PROCESS_ITEMS | ({"Command"} if launch else set())
    if native_shader:
        # Exactly one reviewed shader name for this renderer source. Other
        # inclusions, including the sibling renderer's shader, remain rejected.
        source = source.replace(f'include_str!("{native_shader}")', '"owned shader"')
    for font_rel in bundled_fonts:
        source = source.replace(f'include_bytes!("{font_rel}")', 'b"bundled OFL-1.1 font"')
    tokens = _tokens(source)
    if pure:
        for i, token in enumerate(tokens):
            if token == "std" and tokens[i + 1:i + 2] == ["::"]:
                raise ValueError("pure source cannot import host capabilities")
            if tokens[i:i + 2] == ["extern", "crate"] and tokens[i + 2:i + 3] not in (["alloc"], ["core"]):
                raise ValueError("pure source cannot import host capabilities")
    # Reject code/data inclusion even in tests: fixtures should use owned
    # literals or bounded runtime reads, not compile external source/assets.
    attribute_depth = 0
    for i, token in enumerate(tokens):
        if token == "[" and (
            attribute_depth
            or tokens[max(0, i - 1):i] == ["#"]
            or tokens[max(0, i - 2):i] == ["#", "!"]
        ):
            attribute_depth += 1
        elif token == "]" and attribute_depth:
            attribute_depth -= 1
        if token in ("include", "include_str", "include_bytes") and tokens[i + 1:i + 2] == ["!"]:
            raise ValueError("source inclusion requires explicit policy review")
        if attribute_depth and token == "path" and tokens[i + 1:i + 2] == ["="]:
            raise ValueError("source path attribute requires explicit policy review")
    if fixture:
        return
    tokens = _without_unit_tests(tokens)
    for path in _use_paths(tokens):
        if path in (["std"], ["std", "self"], ["std", "*"]):
            raise ValueError("aliased/wildcard std namespace may expose process launch")
        if "process" in path:
            position = path.index("process")
            if path[position + 1:] not in ([name] for name in safe):
                raise ValueError("process launch namespace in production import")
    for i, token in enumerate(tokens):
        if token == "extern" and tokens[i + 1:i + 2] == ["<literal>"]:
            raise ValueError("foreign ABI requires explicit production capability review")
        if token == "process" and tokens[i + 1:i + 2] == ["::"]:
            # Grouped use trees have already been flattened and validated above.
            # A brace here is legal Rust only in such a use declaration.
            if i + 2 >= len(tokens) or tokens[i + 2] not in safe | {"{"}:
                raise ValueError("process launch API in production source")
        if tokens[i:i + 4] == ["extern", "crate", "std", "as"]:
            raise ValueError("aliased std namespace may expose process launch")


def _check_member(root: Path, relative: str, name: str) -> Iterator[Path]:
    crate = _owned_path(root, relative)
    manifest = _manifest(_owned_path(crate, "Cargo.toml"))
    package = manifest.get("package", {})
    if package.get("name") != name:
        raise ValueError(f"unexpected package identity in {relative}")
    if package.get("build") not in (None, False) or (crate / "build.rs").exists():
        raise ValueError(f"build script forbidden in {name}")
    if manifest.get("dependencies", {}) != DEPENDENCIES.get(name, {}):
        raise ValueError(f"unapproved dependency identity in {name}")
    if manifest.get("dev-dependencies") or manifest.get("build-dependencies"):
        raise ValueError(f"unapproved development/build dependency in {name}")
    expected_target = {"cfg(windows)": {"dependencies": UI_WINDOWS_DEPENDENCY}} if name == "w2-ui" else {}
    if manifest.get("target", {}) != expected_target:
        raise ValueError(f"unapproved target dependency identity in {name}")
    if manifest.get("patch") or manifest.get("replace") or manifest.get("workspace"):
        raise ValueError(f"dependency/workspace override forbidden in {name}")
    if manifest.get("features"):
        raise ValueError(f"unapproved feature identities in {name}")
    for kind in ("lib", "bin", "example", "test", "bench"):
        targets = manifest.get(kind, [])
        if isinstance(targets, dict):
            targets = [targets]
        for target in targets:
            if target.get("proc-macro"):
                raise ValueError(f"proc macro forbidden in {name}")
            if "path" in target:
                path = target["path"]
                if Path(path).parts[:1] not in [(directory,) for directory in SOURCE_ROOTS]:
                    raise ValueError(f"external source target in {name}: {path}")
                if not _owned_path(crate, path).is_file():
                    raise ValueError(f"missing owned source target in {name}: {path}")
    default_found = False
    for directory in SOURCE_ROOTS:
        source_root = _owned_path(crate, directory)
        if not source_root.exists():
            continue
        pending = [source_root]
        while pending:
            with os.scandir(pending.pop()) as children:
                for child in children:
                    if child.is_symlink():
                        raise ValueError(f"symlink in owned source: {child.path}")
                    if child.is_dir(follow_symlinks=False):
                        pending.append(Path(child.path))
                    elif child.name.endswith(".rs"):
                        if not child.is_file(follow_symlinks=False):
                            raise ValueError(f"non-regular owned source: {child.path}")
                        file = Path(child.path)
                        default_found |= file.parent == crate / "src" and file.name in ("lib.rs", "main.rs")
                        yield file
    if not default_found:
        raise ValueError(f"missing default owned source in {name}")


def check(root: Path = REPO) -> int:
    root = Path(root).resolve()
    manifest = _manifest(_owned_path(root, "Cargo.toml"))
    if "package" in manifest:
        raise ValueError("unapproved package at virtual workspace root")
    workspace = manifest.get("workspace", {})
    members = workspace.get("members", [])
    if len(members) != len(MEMBERS) or set(members) != set(MEMBERS):
        raise ValueError("unapproved workspace member identities")
    if not set(workspace.get("default-members", [])).issubset(MEMBERS):
        raise ValueError("unapproved default workspace member identities")
    if workspace.get("exclude") or workspace.get("dependencies"):
        raise ValueError("workspace dependency/member overrides require policy review")
    if manifest.get("patch") or manifest.get("replace"):
        raise ValueError("dependency overrides require policy review")
    for directory in (root, *(root / path for path in MEMBERS)):
        for filename in (".cargo/config", ".cargo/config.toml"):
            if (directory / filename).exists() or (directory / filename).is_symlink():
                raise ValueError("local Cargo configuration requires policy review")
    count = 0
    for relative, name in MEMBERS.items():
        if name in PURE and not re.search(
            r"^#!\[no_std\]$", _read(_owned_path(root, f"{relative}/src/lib.rs"), MAX_SOURCE_BYTES), re.MULTILINE
        ):
            raise ValueError(f"{name} library must declare no_std")
        for file in _check_member(root, relative, name):
            count += 1
            source = _read(file, MAX_SOURCE_BYTES)
            native_shader = None
            bundled_fonts: tuple[str, ...] = ()
            if name == "w2-ui":
                native_shader = {
                    root / relative / "src/gpu.rs": "shader.wgsl",
                    root / relative / "src/gpu/indexed.rs": "indexed.wgsl",
                }.get(file)
                if file == root / relative / "src/font/menu.rs":
                    bundled_fonts = (
                        "bundled/LilitaOne-Regular.ttf",
                        "bundled/Nunito-ExtraBold.ttf",
                    )
            if native_shader and f'include_str!("{native_shader}")' in source:
                shader_path = file.relative_to(root / relative).parent / native_shader
                _read(_owned_path(root / relative, str(shader_path)), 64 * 1024)
            for font_rel in bundled_fonts:
                if f'include_bytes!("{font_rel}")' in source:
                    font_path = _owned_path(
                        root / relative,
                        str(file.relative_to(root / relative).parent / font_rel),
                    )
                    if not font_path.is_file() or font_path.stat().st_size > export_source.MAX_BUNDLED_FONT_BYTES:
                        raise ValueError(f"bundled font exceeds policy bound: {font_rel}")
                    repo_rel = font_path.relative_to(root).as_posix()
                    expected_digest = export_source.BUNDLED_FONTS.get(repo_rel)
                    actual_digest = hashlib.sha256(font_path.read_bytes()).hexdigest()
                    if expected_digest is None or actual_digest != expected_digest:
                        raise ValueError(f"bundled font digest mismatch: {repo_rel}")
            owned = file.relative_to(root / relative)
            _check_source(source, owned.parts[0] == "tests", name in PURE, native_shader,
                          (name, owned.as_posix()) == INSTALLER_LAUNCH, bundled_fonts)
    return count


def main() -> int:
    argparse.ArgumentParser(description=__doc__).parse_args()
    try:
        count = check()
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f"client policy: {error}")
        return 1
    print(f"client policy: {len(MEMBERS)} owned packages, {count} Rust sources; "
          "no production launch API beyond the reviewed installer hand-off")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
