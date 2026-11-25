#!/usr/bin/env python3
"""Render GitHub release notes from CHANGELOG.md and the standard package footer."""

import argparse
import pathlib
import re
import sys

REPO = pathlib.Path(__file__).resolve().parents[2]
MAX_CHANGELOG_BYTES = 1024 * 1024
UNRELEASED_KEY = "unreleased"
# Matches the workspace SemVer format used by release_policy.py.
RELEASE_VERSION = re.compile(r"(\d+\.\d+\.\d+)(?:-([0-9A-Za-z]+(?:\.[0-9A-Za-z]+)*))?")
SECTION_HEADING = re.compile(r"^##\s+(.*?)\s*#*\s*$")
TOP_HEADING = re.compile(r"^#\s+")
FENCE = re.compile(r"^\s*(```|~~~)")
HEADING_VERSION = re.compile(
    r"^(?P<version>\d+\.\d+\.\d+(?:-[0-9A-Za-z]+(?:\.[0-9A-Za-z]+)*)?)(?=$|\s|[—–])"
)
HEADING_UNRELEASED = re.compile(r"^unreleased(?=$|\s|[—–-])", re.IGNORECASE)
BULLET_LINE = re.compile(r"^\s*[-*]\s+\S")

RELEASE_FOOTER = (
    "A behavioural Rust port of Worms 2 (1997) for Linux x86_64, Windows x86_64, "
    "macOS Intel and macOS Apple Silicon. Linux includes DEB, RPM and a portable "
    "archive (glibc 2.35 or newer); Windows includes a per-user MSI installer and "
    "a portable ZIP; macOS includes a DMG and a portable app ZIP for each "
    "architecture.\n"
    "\n"
    "Supply your own original Worms 2 data. No original binaries, artwork, audio "
    "or decoded assets are included. Choose the data folder in Settings, or start "
    'the client with `--asset-root "/path/to/Worms 2"`. See the README and the '
    "support matrix for what is supported.\n"
    "\n"
    "Linux x86_64 on X11 is the supported gameplay platform. CI verifies and starts "
    "the Linux packages, the Authenticode-signed Windows executable and MSI, and "
    "the Developer ID-signed, notarized macOS apps in the ZIP and DMG.\n"
    "\n"
    "Each file has an adjacent `.sha256`. The `.provenance.json` files record the "
    "source commit, toolchain, compiler inputs, dependency licences and artifact "
    "hashes for each platform."
)


def parse_version(version):
    """Return (base_version, prerelease) for a valid SemVer release string."""
    match = RELEASE_VERSION.fullmatch(version)
    if match is None:
        raise ValueError(f"Invalid release version: {version!r}")
    return match.group(1), match.group(2)


def _heading_key(heading):
    match = HEADING_VERSION.match(heading)
    if match:
        return match.group("version")
    if HEADING_UNRELEASED.match(heading):
        return UNRELEASED_KEY
    return None


def parse_sections(text):
    """Map changelog section keys to (heading_text, trimmed_body)."""
    sections = {}
    current_key = None
    current_heading = None
    current_lines = []
    fenced = False

    def flush():
        nonlocal current_key, current_heading, current_lines
        if current_key is not None:
            start = 0
            end = len(current_lines)
            while start < end and not current_lines[start].strip():
                start += 1
            while end > start and not current_lines[end - 1].strip():
                end -= 1
            sections[current_key] = (current_heading, "\n".join(current_lines[start:end]))
        current_key = None
        current_heading = None
        current_lines = []

    for line in text.splitlines():
        if FENCE.match(line):
            fenced = not fenced
            if current_key is not None:
                current_lines.append(line)
            continue
        if not fenced:
            heading_match = SECTION_HEADING.match(line)
            if heading_match:
                flush()
                heading = heading_match.group(1).strip()
                key = _heading_key(heading)
                if key is not None:
                    if key in sections:
                        raise ValueError(f"Duplicate changelog section for {key}")
                    current_key = key
                    current_heading = heading
                    current_lines = []
                continue
            if TOP_HEADING.match(line):
                flush()
                continue
        if current_key is not None:
            current_lines.append(line)
    flush()
    return sections


def _select_key(sections, version, base, prerelease, allow_unreleased):
    if prerelease is None:
        if version in sections:
            return version
        raise ValueError(f"Changelog has no section for version {version}")
    if version in sections:
        return version
    if base in sections:
        return base
    if allow_unreleased and UNRELEASED_KEY in sections:
        return UNRELEASED_KEY
    looked_for = f"{version} or {base}"
    if allow_unreleased:
        looked_for += " or Unreleased"
    raise ValueError(f"Changelog has no section for pre-release {version} (looked for {looked_for})")


def extract_section(text, version, *, allow_unreleased=False):
    """Extract and validate the changelog body for a release version."""
    base, prerelease = parse_version(version)
    sections = parse_sections(text)
    key = _select_key(sections, version, base, prerelease, allow_unreleased)
    heading, body = sections[key]
    if not any(BULLET_LINE.match(line) for line in body.splitlines()):
        raise ValueError(f"Changelog section '{heading}' has no bullet items")
    return body


def format_release_notes(body):
    """Combine extracted changelog bullets with the standard release footer."""
    cleaned = body.strip()
    if not cleaned:
        raise ValueError("Release notes body must not be empty")
    return f"## What's new\n\n{cleaned}\n\n---\n\n{RELEASE_FOOTER}\n"


def _read_changelog(path):
    path = pathlib.Path(path)
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"Missing or invalid changelog file: {path}")
    if path.stat().st_size > MAX_CHANGELOG_BYTES:
        raise ValueError(f"Changelog file exceeds bound: {path}")
    return path.read_text(encoding="utf-8")


def render_release_notes(version, changelog_path=REPO / "CHANGELOG.md", *, allow_unreleased=False):
    """Read CHANGELOG.md and render the full GitHub release notes body."""
    body = extract_section(_read_changelog(changelog_path), version, allow_unreleased=allow_unreleased)
    return format_release_notes(body)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("version", help="SemVer release version, e.g. 0.2.1 or 0.2.2-rc.1")
    parser.add_argument(
        "--changelog",
        type=pathlib.Path,
        default=REPO / "CHANGELOG.md",
        help="Path to CHANGELOG.md (default: repository CHANGELOG.md)",
    )
    parser.add_argument(
        "--output",
        type=pathlib.Path,
        help="Write formatted release notes to this file instead of stdout",
    )
    parser.add_argument(
        "--allow-unreleased",
        action="store_true",
        help="Allow pre-release versions to fall back to an Unreleased section",
    )
    args = parser.parse_args(argv)
    try:
        notes = render_release_notes(
            args.version,
            changelog_path=args.changelog,
            allow_unreleased=args.allow_unreleased,
        )
        if args.output is not None:
            if args.output.is_symlink():
                raise ValueError(f"Output path must not be a symlink: {args.output}")
            args.output.parent.mkdir(parents=True, exist_ok=True)
            args.output.write_text(notes, encoding="utf-8", newline="\n")
        else:
            sys.stdout.write(notes)
    except (OSError, ValueError) as error:
        print(f"release-notes: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
