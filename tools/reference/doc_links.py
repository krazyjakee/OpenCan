#!/usr/bin/env python3
"""Check repository links and required content in the documentation.

In the root README and every top-level docs page, relative Markdown links must
name an existing repository file, and a `#fragment` on a Markdown target must
match one of its GitHub-style heading anchors. The docs index must list every top-level docs page, and each guide
must keep its required sections. External links are not fetched.
"""

import argparse
import pathlib
import re
import sys

REPO = pathlib.Path(__file__).resolve().parents[2]
MAX_DOCUMENT_BYTES = 1024 * 1024
INDEX = "docs/README.md"
# Required headings keep these guide topics from silently disappearing.
GUIDES = {
    "docs/PLAYER_GUIDE.md": (
        "Supported original data",
        "First offline match",
        "Controls",
        "Accessibility",
        "Editors",
        "Missions",
        "Networking",
        "Replays",
        "Storage",
    ),
    "docs/RECOVERY_GUIDE.md": (
        "Missing or wrong original data",
        "Permission loss",
        "Corrupt saves and settings",
        "Network desync and disconnects",
    ),
    "docs/DEVELOPER_GUIDE.md": (
        "Toolchain and build",
        "Validation",
        "Reference tooling",
        "Release packaging",
    ),
    "docs/SUPPORT_MATRIX.md": (
        "Platforms",
        "Consoles",
        "Gameplay coverage",
        "Known differences",
    ),
    "docs/FIDELITY_REPORT.md": (
        "Reference build",
        "Rules versions",
        "Compatibility corpus",
        "Missions",
        "Presentation tolerance",
        "First-divergence diagnostics",
        "Accepted differences",
        "Known gaps",
    ),
}
CHECKED = ("README.md", INDEX, *GUIDES)
LINK = re.compile(r"(?<!!)\[(?:[^\]\[]|\[[^\]]*\])*\]\(([^()\s]+)(?:\s+\"[^\"]*\")?\)")
FENCE = re.compile(r"^\s*(```|~~~)")
INLINE_CODE = re.compile(r"`[^`]*`")


def _read(path):
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"missing documentation file: {path}")
    if path.stat().st_size > MAX_DOCUMENT_BYTES:
        raise ValueError(f"documentation file exceeds bound: {path}")
    return path.read_text(encoding="utf-8")


def _prose(text):
    """Yield (line number, line) outside fenced blocks, without inline code."""
    fenced = False
    for number, line in enumerate(text.splitlines(), 1):
        if FENCE.match(line):
            fenced = not fenced
            continue
        if not fenced:
            yield number, INLINE_CODE.sub("", line)


def slug(heading):
    """GitHub-style heading anchor."""
    text = re.sub(r"<[^>]+>", "", heading.strip().lower())
    text = re.sub(r"[^\w\- ]", "", text)
    return text.replace(" ", "-")


def anchors(text):
    seen = {}
    result = set()
    for _, line in _prose(text):
        match = re.match(r"^#{1,6}\s+(.*?)\s*#*\s*$", line)
        if not match:
            continue
        base = slug(match.group(1))
        count = seen.get(base, 0)
        seen[base] = count + 1
        result.add(base if count == 0 else f"{base}-{count}")
    return result


def headings(text):
    return {
        match.group(1).strip()
        for _, line in _prose(text)
        if (match := re.match(r"^#{2,6}\s+(.*?)\s*#*\s*$", line))
    }


def links(text):
    for number, line in _prose(text):
        for match in LINK.finditer(line):
            yield number, match.group(1)


def check_links(root, relative):
    root = pathlib.Path(root).resolve()
    source = root / relative
    errors = []
    cache = {}
    for number, target in links(_read(source)):
        if re.match(r"^[a-z][a-z0-9+.-]*:", target, re.IGNORECASE):
            continue
        path, _, fragment = target.partition("#")
        resolved = (source.parent / path).resolve() if path else source.resolve()
        where = f"{relative}:{number}: {target}"
        if root not in resolved.parents and resolved != root:
            errors.append(f"{where} leaves the repository")
            continue
        if not resolved.exists():
            errors.append(f"{where} names a missing file")
            continue
        if fragment and resolved.suffix.lower() == ".md":
            if resolved not in cache:
                cache[resolved] = anchors(_read(resolved))
            if fragment.lower() not in cache[resolved]:
                errors.append(f"{where} names a missing heading")
    return errors


def check_content(root):
    root = pathlib.Path(root).resolve()
    errors = []
    for relative, required in GUIDES.items():
        present = headings(_read(root / relative))
        errors.extend(
            f"{relative}: missing required section '{name}'"
            for name in required
            if name not in present
        )
    index = root / INDEX
    listed = {
        (index.parent / target.partition("#")[0]).resolve()
        for _, target in links(_read(index))
        if not re.match(r"^[a-z][a-z0-9+.-]*:", target, re.IGNORECASE)
    }
    for page in sorted((root / "docs").glob("*.md")):
        if page.name != "README.md" and page.resolve() not in listed:
            errors.append(f"{INDEX}: does not list docs/{page.name}")
    readme = _read(root / "README.md")
    if "docs/README.md" not in {target.partition("#")[0] for _, target in links(readme)}:
        errors.append("README.md: does not link the documentation index")
    return errors


def check(root=REPO):
    root = pathlib.Path(root).resolve()
    files = list(CHECKED)
    files.extend(
        str(path.relative_to(root))
        for path in sorted((root / "docs").glob("*.md"))
        if str(path.relative_to(root)) not in files
    )
    errors = []
    for relative in files:
        errors.extend(check_links(root, relative))
    errors.extend(check_content(root))
    if errors:
        raise ValueError("\n".join(errors))
    return len(files)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", default=REPO, type=pathlib.Path)
    arguments = parser.parse_args()
    try:
        count = check(arguments.root)
    except ValueError as error:
        print(f"documentation check failed:\n{error}", file=sys.stderr)
        return 1
    print(f"documentation check: {count} files, links and required content pass")
    return 0


if __name__ == "__main__":
    sys.exit(main())
