#!/usr/bin/env python3
"""Export an explicit source allowlist into a new directory outside the repo."""

import argparse
import pathlib
import shutil

REPO = pathlib.Path(__file__).resolve().parents[2]
ROOT_FILES = {
    "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "README.md", "CONTRIBUTING.md", "LICENSE",
    ".gitattributes", ".gitignore", "THIRD_PARTY_NOTICES.md",
    # The client's What's new test compares its notes with this file.
    "CHANGELOG.md",
}
SCRIPT_FILES = {"play.sh"}
SOURCE_TREES = {"crates", "tools", "docs"}
# `.wgsl` shaders are compiled into w2-ui; without them the export cannot build.
# `.svg` is the project's own text artwork in docs/art, shown by the README.
SUFFIXES = {".rs", ".toml", ".json", ".py", ".md", ".yml", ".yaml", ".wgsl", ".svg"}
# Exact SIL OFL-1.1 menu fonts compiled into w2-ui (#120). Arbitrary `.ttf`
# files remain excluded and rejected by release inspection.
BUNDLED_FONTS = {
    "crates/w2-ui/src/font/bundled/LilitaOne-Regular.ttf":
        "f5b641c45c69d772ee4eda687bc9fda411d5cad6b0b45371491da4580cbc8d59",
    "crates/w2-ui/src/font/bundled/Nunito-ExtraBold.ttf":
        "c5776505c7b3df3c3ca763477b795d6bbc6517760bede0462ab77d1fb44954a6",
}
MAX_BUNDLED_FONT_BYTES = 256 * 1024


def source_files(root=REPO):
    root = pathlib.Path(root)
    result = []
    for relative in ROOT_FILES:
        path = root / relative
        if path.is_symlink():
            raise ValueError(f"Symlink in source tree: {path}")
        if path.is_file():
            result.append(path)
    scripts = root / "scripts"
    if scripts.is_symlink():
        raise ValueError(f"Symlink in source tree: {scripts}")
    for name in SCRIPT_FILES:
        path = scripts / name
        if path.is_symlink():
            raise ValueError(f"Symlink in source tree: {path}")
        if path.is_file():
            result.append(path)
    for relative in SOURCE_TREES:
        directory = root / relative
        if directory.is_symlink():
            raise ValueError(f"Symlink in source tree: {directory}")
        if not directory.exists():
            continue
        for path in directory.rglob("*"):
            if path.is_symlink():
                raise ValueError(f"Symlink in source tree: {path}")
            if not path.is_file() or "__pycache__" in path.parts:
                continue
            relative_path = path.relative_to(root).as_posix()
            if path.suffix in SUFFIXES or relative_path in BUNDLED_FONTS:
                result.append(path)
    return sorted(result, key=lambda path: path.relative_to(root).as_posix())


def export(destination, root=REPO):
    root = pathlib.Path(root).resolve()
    destination = pathlib.Path(destination).resolve()
    if destination.is_relative_to(root) or root.is_relative_to(destination):
        raise ValueError("Export destination must be outside the repository and its ancestors")
    if destination.exists():
        raise ValueError("Export destination must not exist")
    files = source_files(root)
    destination.mkdir(parents=True)
    for source in files:
        target = destination / source.relative_to(root)
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(source, target)
    return len(files)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=pathlib.Path)
    args = parser.parse_args()
    try:
        print(f"Exported {export(args.destination)} source files")
    except (OSError, ValueError) as error:
        parser.exit(1, f"export-source: {error}\n")


if __name__ == "__main__":
    main()
