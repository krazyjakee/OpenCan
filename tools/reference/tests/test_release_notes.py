"""Synthetic changelogs and repository metadata checks for release_notes."""

import contextlib
import io
import pathlib
import sys
import tempfile
import tomllib
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import release_notes


SAMPLE_CHANGELOG = """\
# Changelog

Release history, newest first.

## Unreleased

- Upcoming change still in progress.

## 0.2.10 — 2026-11-20

- Tenth patch item.

## 0.2.2-rc.1 — 2026-11-19

- Release candidate specific fix.

## 0.2.2 — 2026-11-18

- Base 0.2.2 feature.

## 0.2.1 — 2026-11-16

- First 0.2.1 change.
- Second 0.2.1 change.

## 0.2.0

- Undated release heading change.

## 0.1.9 - 2026-11-02

- Hyphen separated date heading.
"""


class ReleaseNotesTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = pathlib.Path(self.directory.name)

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def test_extracts_existing_version_with_date_and_without_date(self):
        body = release_notes.extract_section(SAMPLE_CHANGELOG, "0.2.1")
        self.assertEqual(body, "- First 0.2.1 change.\n- Second 0.2.1 change.")
        self.assertNotIn("Tenth patch", body)
        self.assertNotIn("Undated", body)

        self.assertEqual(
            release_notes.extract_section(SAMPLE_CHANGELOG, "0.2.0"),
            "- Undated release heading change.",
        )
        self.assertEqual(
            release_notes.extract_section(SAMPLE_CHANGELOG, "0.1.9"),
            "- Hyphen separated date heading.",
        )
        self.assertEqual(
            release_notes.extract_section(SAMPLE_CHANGELOG, "0.2.10"),
            "- Tenth patch item.",
        )

    def test_real_repository_changelog_matches_workspace_version(self):
        cargo_toml = tomllib.loads((release_notes.REPO / "Cargo.toml").read_text(encoding="utf-8"))
        workspace_version = cargo_toml["workspace"]["package"]["version"]
        notes = release_notes.render_release_notes(workspace_version)
        self.assertTrue(notes.startswith("## What's new\n\n- "))
        self.assertIn("\n\n---\n\n", notes)
        self.assertTrue(notes.endswith(release_notes.RELEASE_FOOTER + "\n"))

    def test_rejects_missing_empty_duplicate_and_invalid_versions(self):
        with self.assertRaisesRegex(ValueError, "no section for version 0.9.9"):
            release_notes.extract_section(SAMPLE_CHANGELOG, "0.9.9")

        empty_section = "# Changelog\n\n## 0.2.1 — 2026-11-16\n\n## 0.2.0\n\n- Old item.\n"
        with self.assertRaisesRegex(ValueError, "has no bullet items"):
            release_notes.extract_section(empty_section, "0.2.1")

        prose_only = "# Changelog\n\n## 0.2.1\n\nNotes pending.\n-\n-   \n"
        with self.assertRaisesRegex(ValueError, "has no bullet items"):
            release_notes.extract_section(prose_only, "0.2.1")

        # Final releases must never fall back to Unreleased or a pre-release section.
        unreleased_only = "# Changelog\n\n## Unreleased\n\n- Draft.\n\n## 0.2.3-rc.1\n\n- RC.\n"
        with self.assertRaisesRegex(ValueError, "no section for version 0.2.3"):
            release_notes.extract_section(unreleased_only, "0.2.3", allow_unreleased=True)

        for bad in ("v0.2.1", "0.2", "0.2.1-", "0.2.1+build", "0.2.1-rc..1", ""):
            with self.assertRaisesRegex(ValueError, "Invalid release version"):
                release_notes.extract_section(SAMPLE_CHANGELOG, bad)

        duplicate = "# Changelog\n\n## 0.2.1\n\n- One.\n\n## 0.2.1 — 2026-11-16\n\n- Two.\n"
        with self.assertRaisesRegex(ValueError, "Duplicate changelog section for 0.2.1"):
            release_notes.extract_section(duplicate, "0.2.1")

    def test_prerelease_exact_base_fallback_and_unreleased_opt_in(self):
        # Exact pre-release heading takes precedence over the base version.
        self.assertEqual(
            release_notes.extract_section(SAMPLE_CHANGELOG, "0.2.2-rc.1"),
            "- Release candidate specific fix.",
        )
        # Missing exact pre-release heading falls back to the base version.
        self.assertEqual(
            release_notes.extract_section(SAMPLE_CHANGELOG, "0.2.2-rc.2"),
            "- Base 0.2.2 feature.",
        )
        # Falling back to Unreleased requires explicit opt-in.
        with self.assertRaisesRegex(ValueError, "no section for pre-release 0.2.3-rc.1"):
            release_notes.extract_section(SAMPLE_CHANGELOG, "0.2.3-rc.1")
        self.assertEqual(
            release_notes.extract_section(SAMPLE_CHANGELOG, "0.2.3-rc.1", allow_unreleased=True),
            "- Upcoming change still in progress.",
        )
        # An explicit empty pre-release section fails instead of silently falling back.
        empty_rc = "# Changelog\n\n## 0.2.2-rc.1\n\n## 0.2.2\n\n- Base.\n"
        with self.assertRaisesRegex(ValueError, "has no bullet items"):
            release_notes.extract_section(empty_rc, "0.2.2-rc.1")
        # An empty Unreleased section also fails when opted in.
        empty_unreleased = "# Changelog\n\n## Unreleased\n\n## 0.2.1\n\n- Released.\n"
        with self.assertRaisesRegex(ValueError, "has no bullet items"):
            release_notes.extract_section(empty_unreleased, "0.2.3-rc.1", allow_unreleased=True)

    def test_output_includes_extracted_bullets_and_install_footer(self):
        changelog = self.write("CHANGELOG.md", SAMPLE_CHANGELOG)
        notes = release_notes.render_release_notes("0.2.1", changelog_path=changelog)
        self.assertIn("## What's new\n\n- First 0.2.1 change.\n- Second 0.2.1 change.", notes)
        self.assertIn("--asset-root", notes)
        self.assertIn("DEB, RPM", notes)
        self.assertIn("MSI installer", notes)
        self.assertIn("DMG", notes)
        self.assertIn(".sha256", notes)
        self.assertIn(".provenance.json", notes)
        self.assertLess(notes.index("First 0.2.1 change."), notes.index("---"))
        self.assertLess(notes.index("---"), notes.index(".provenance.json"))

    def test_cli_writes_output_file_stdout_and_reports_errors(self):
        changelog = self.write("CHANGELOG.md", SAMPLE_CHANGELOG)
        output = self.root / "out" / "release-notes.md"

        rc = release_notes.main(["0.2.1", "--changelog", str(changelog), "--output", str(output)])
        self.assertEqual(rc, 0)
        written = output.read_text(encoding="utf-8")
        self.assertIn("- First 0.2.1 change.", written)
        self.assertTrue(written.endswith(release_notes.RELEASE_FOOTER + "\n"))

        stdout = io.StringIO()
        with contextlib.redirect_stdout(stdout):
            rc = release_notes.main(["0.2.1", "--changelog", str(changelog)])
        self.assertEqual(rc, 0)
        self.assertEqual(stdout.getvalue(), written)

        rc_unreleased = self.root / "unreleased.md"
        rc = release_notes.main([
            "0.2.3-rc.1",
            "--changelog", str(changelog),
            "--allow-unreleased",
            "--output", str(rc_unreleased),
        ])
        self.assertEqual(rc, 0)
        self.assertIn("- Upcoming change still in progress.", rc_unreleased.read_text(encoding="utf-8"))

        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            rc = release_notes.main(["9.9.9", "--changelog", str(changelog)])
        self.assertEqual(rc, 1)
        self.assertIn("no section for version 9.9.9", stderr.getvalue())

        link = self.root / "link.md"
        link.symlink_to(changelog)
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            rc = release_notes.main(["0.2.1", "--changelog", str(link)])
        self.assertEqual(rc, 1)
        self.assertIn("Missing or invalid changelog file", stderr.getvalue())

        out_link = self.root / "out-link.md"
        out_link.symlink_to(output)
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            rc = release_notes.main(["0.2.1", "--changelog", str(changelog), "--output", str(out_link)])
        self.assertEqual(rc, 1)
        self.assertIn("must not be a symlink", stderr.getvalue())


if __name__ == "__main__":
    unittest.main()
