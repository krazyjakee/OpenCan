"""Only synthetic binaries and text enter packaging regression fixtures."""
import hashlib
import io
import json
import pathlib
import sys
import tarfile
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import package_preview
import release_policy
from test_release_policy import elf


class PreviewPackageTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.base = pathlib.Path(self.temp.name)
        self.root = self.base / "owned"
        self.stage = self.base / "stage"
        self.root.mkdir()
        self.stage.mkdir()
        self.readme = b"Owned Linux preview. Supply external data.\n"
        (self.root / "README.md").write_bytes(self.readme)
        (self.stage / "README.md").write_bytes(self.readme)
        self.notices = b"Synthetic third-party notices.\n"
        (self.root / "THIRD_PARTY_NOTICES.md").write_bytes(self.notices)
        (self.stage / "THIRD_PARTY_NOTICES.md").write_bytes(self.notices)
        (self.stage / "w2-client").write_bytes(elf())
        self.output = self.base / "preview.tar.gz"

    def package(self, output=None, commit="a" * 40):
        return package_preview.package(self.stage, output or self.output, commit, root=self.root)

    def test_exact_three_regular_members_modes_hashes_and_repeat_equal_archive(self):
        result = self.package()
        repeat = self.base / "repeat.tar.gz"
        self.package(repeat)
        self.assertEqual(self.output.read_bytes(), repeat.read_bytes())
        self.assertEqual(result["archive"]["sha256"], hashlib.sha256(self.output.read_bytes()).hexdigest())
        self.assertLess(len(json.dumps(result)), 2048)
        with tarfile.open(self.output, "r:gz") as archive:
            members = archive.getmembers()
            self.assertEqual([member.name for member in members], ["w2-client", "README.md", "THIRD_PARTY_NOTICES.md"])
            self.assertEqual([member.mode for member in members], [0o755, 0o644, 0o644])
            for member, expected in zip(members, [elf(), self.readme, self.notices]):
                self.assertTrue(member.isfile())
                self.assertEqual((member.uid, member.gid, member.mtime), (0, 0, 0))
                self.assertEqual(archive.extractfile(member).read(), expected)

    def test_rejects_extra_assets_and_symlinks_before_creating_archive(self):
        extra = self.stage / "land.dat"
        extra.write_bytes(b"excluded synthetic resource")
        with self.assertRaisesRegex(ValueError, "Unexpected"):
            self.package()
        extra.unlink()
        (self.stage / "w2-client").unlink()
        (self.stage / "w2-client").symlink_to(self.root / "README.md")
        with self.assertRaisesRegex(ValueError, "regular"):
            self.package()
        self.assertFalse(self.output.exists())

    def test_rejects_original_digest_wrong_readme_and_incomplete_provenance(self):
        for commit in ["main", "a" * 39, "A" * 40, "0" * 40 + ";"]:
            with self.subTest(commit=commit), self.assertRaisesRegex(ValueError, "commit"):
                self.package(commit=commit)
        with mock.patch.object(release_policy, "ORIGINAL_BINARY_HASHES", {hashlib.sha256(elf()).hexdigest()}):
            with self.assertRaisesRegex(ValueError, "pinned original"):
                self.package()
        (self.stage / "README.md").write_bytes(b"changed onboarding")
        with self.assertRaisesRegex(ValueError, "owned root README"):
            self.package()
        self.assertFalse(self.output.exists())

    def test_existing_output_is_preserved_and_partial_write_is_removed(self):
        self.output.write_bytes(b"existing delivery")
        with self.assertRaises(FileExistsError):
            self.package()
        self.assertEqual(self.output.read_bytes(), b"existing delivery")
        self.output.unlink()
        with mock.patch.object(tarfile.TarFile, "addfile", side_effect=OSError("disk full")):
            with self.assertRaisesRegex(OSError, "disk full"):
                self.package()
        self.assertFalse(self.output.exists())

    def test_same_size_changed_stream_cannot_be_reported_as_checked_delivery(self):
        original = tarfile.TarFile.addfile

        def mutate(archive, member, source=None):
            if member.name == "w2-client":
                data = bytearray((self.stage / "w2-client").read_bytes())
                data[-1] ^= 1
                source = io.BytesIO(data)
            return original(archive, member, source)

        with mock.patch.object(tarfile.TarFile, "addfile", mutate):
            with self.assertRaisesRegex(ValueError, "Archived content"):
                self.package()
        self.assertFalse(self.output.exists())

    def test_header_support_is_limited_to_the_accepted_linux_architecture(self):
        data = bytearray(elf())
        data[18:20] = (183).to_bytes(2, "little")
        (self.stage / "w2-client").write_bytes(data)
        with self.assertRaisesRegex(ValueError, "x86_64"):
            self.package()
        self.assertFalse(self.output.exists())


if __name__ == "__main__":
    unittest.main()
