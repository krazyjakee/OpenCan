"""Synthetic documentation trees exercise link, anchor and content checks."""

import pathlib
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import doc_links


class DocLinksTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = pathlib.Path(self.directory.name)
        (self.root / "docs").mkdir()
        self.write("README.md", "See the [documentation index](docs/README.md).\n")
        self.write("docs/OTHER.md", "# Other\n\n## Some Section: Details\n\n## Repeat\n\n## Repeat\n")
        for relative, required in doc_links.GUIDES.items():
            body = "".join(f"## {name}\n\nText.\n\n" for name in required)
            self.write(relative, f"# Guide\n\n{body}")
        pages = sorted(path.name for path in (self.root / "docs").glob("*.md"))
        self.write("docs/README.md", "# Index\n\n" + "".join(f"- [{page}]({page})\n" for page in pages))

    def write(self, relative, text):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def test_accepts_complete_tree(self):
        self.assertEqual(doc_links.check(self.root), len(doc_links.CHECKED) + 1)

    def test_checks_links_in_every_docs_page(self):
        other = self.root / "docs/OTHER.md"
        other.write_text(other.read_text() + "[gone](MISSING.md)\n")
        with self.assertRaisesRegex(ValueError, "docs/OTHER.md:8: MISSING.md names a missing file"):
            doc_links.check(self.root)

    def test_heading_anchors_follow_github_slugs_and_duplicates(self):
        anchors = doc_links.anchors((self.root / "docs/OTHER.md").read_text())
        self.assertEqual(anchors, {"other", "some-section-details", "repeat", "repeat-1"})

    def test_rejects_missing_file_and_heading(self):
        guide = self.root / "docs/PLAYER_GUIDE.md"
        guide.write_text(
            guide.read_text()
            + "[gone](MISSING.md)\n[bad](OTHER.md#nowhere)\n[good](OTHER.md#repeat-1)\n"
        )
        with self.assertRaises(ValueError) as raised:
            doc_links.check(self.root)
        message = str(raised.exception)
        self.assertIn("MISSING.md names a missing file", message)
        self.assertIn("OTHER.md#nowhere names a missing heading", message)
        self.assertNotIn("repeat-1", message)

    def test_ignores_external_code_and_fenced_links(self):
        guide = self.root / "docs/PLAYER_GUIDE.md"
        guide.write_text(
            guide.read_text()
            + "[web](https://example.invalid/x)\n`[code](MISSING.md)`\n```\n[fenced](MISSING.md)\n```\n"
        )
        doc_links.check(self.root)

    def test_rejects_links_outside_the_repository(self):
        guide = self.root / "docs/PLAYER_GUIDE.md"
        guide.write_text(guide.read_text() + "[escape](../../outside.md)\n")
        with self.assertRaisesRegex(ValueError, "leaves the repository"):
            doc_links.check(self.root)

    def test_rejects_missing_required_section(self):
        self.write("docs/SUPPORT_MATRIX.md", "# Support\n\n## Platforms\n")
        with self.assertRaisesRegex(ValueError, "missing required section 'Consoles'"):
            doc_links.check(self.root)

    def test_index_must_list_every_page_and_readme_must_link_it(self):
        self.write("docs/NEW_PAGE.md", "# New\n")
        self.write("README.md", "No index link.\n")
        with self.assertRaises(ValueError) as raised:
            doc_links.check(self.root)
        self.assertIn("does not list docs/NEW_PAGE.md", str(raised.exception))
        self.assertIn("does not link the documentation index", str(raised.exception))

    def test_rejects_oversized_document(self):
        self.write("docs/README.md", "x" * (doc_links.MAX_DOCUMENT_BYTES + 1))
        with self.assertRaisesRegex(ValueError, "exceeds bound"):
            doc_links.check(self.root)


if __name__ == "__main__":
    unittest.main()
