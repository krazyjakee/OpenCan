"""Synthetic thin Mach-O bytes exercise app staging; no native client is run."""
import hashlib
import io
import json
import os
import pathlib
import plistlib
import stat
import sys
import tempfile
import unittest
import zipfile
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import icon_gen
import package_macos
import release_inspect
import release_policy
from test_release_policy import mach_o


class MacosPackageTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.base = pathlib.Path(self.temp.name)
        self.root = self.base / "owned"
        self.stage = self.base / "flat"
        self.root.mkdir()
        self.stage.mkdir()
        self.readme = b"Owned instructions. Explicitly select external game data.\n"
        self.notices = b"Owned synthetic third-party licence notices.\n"
        (self.root / "README.md").write_bytes(self.readme)
        (self.stage / "README.md").write_bytes(self.readme)
        (self.root / release_policy.NOTICES_NAME).write_bytes(self.notices)
        (self.stage / release_policy.NOTICES_NAME).write_bytes(self.notices)
        (self.stage / "w2-client").write_bytes(mach_o())
        self.output = self.base / "macos.zip"
        self.target = "x86_64-apple-darwin"

    def package(self, output=None, commit="a" * 40, target=None):
        return package_macos.package(self.stage, output or self.output, commit,
                                     target or self.target, root=self.root)

    def test_staged_app_exact_layout_modes_owned_plist_and_checked_independent_bytes(self):
        owned_client = self.root / "built-client"
        (self.stage / "w2-client").rename(owned_client)
        os.link(owned_client, self.stage / "w2-client")
        destination = self.base / "app-stage"
        checked = package_macos.stage_app(self.stage, destination, self.target, root=self.root)
        self.assertEqual(checked, release_policy.check(destination, "macos", root=self.root,
                                                      layout="macos-app", target=self.target))
        self.assertEqual([entry["path"] for entry in checked["files"]], [
            release_policy.MACOS_CLIENT, release_policy.MACOS_README,
            release_policy.MACOS_PLIST, release_policy.MACOS_NOTICES,
            release_policy.MACOS_ICON,
        ])
        actual = sorted(path.relative_to(destination).as_posix() for path in destination.rglob("*"))
        expected = sorted(list(release_policy.MACOS_DIRECTORIES) + [
            release_policy.MACOS_CLIENT, release_policy.MACOS_README, release_policy.MACOS_PLIST,
            release_policy.MACOS_NOTICES, release_policy.MACOS_ICON,
        ])
        self.assertEqual(actual, expected)
        for entry in checked["files"]:
            path = destination / entry["path"]
            self.assertEqual(path.stat().st_nlink, 1)
            self.assertEqual(stat.S_IMODE(path.stat().st_mode),
                             0o755 if entry["path"] == release_policy.MACOS_CLIENT else 0o644)
        declaration = plistlib.loads((destination / release_policy.MACOS_PLIST).read_bytes())
        self.assertTrue(declaration["NSHighResolutionCapable"])
        self.assertEqual(declaration["CFBundleExecutable"], "w2-client")
        self.assertEqual(declaration["CFBundleName"], "OpenCan")
        self.assertEqual(declaration["CFBundleDisplayName"], "OpenCan")
        self.assertEqual(declaration["CFBundleIdentifier"], "io.github.krazyjakee.opencan")
        self.assertEqual(declaration["CFBundleIconFile"], "OpenCan")
        self.assertEqual(declaration["LSApplicationCategoryType"], "public.app-category.strategy-games")
        self.assertEqual(declaration["Worms2BuildTarget"], self.target)
        self.assertEqual((destination / release_policy.MACOS_ICON).read_bytes(), icon_gen.icns_bytes())
        self.assertEqual(owned_client.read_bytes(), mach_o())

    def test_zip_exact_order_modes_timestamps_hashes_and_repeat_bytes_for_both_targets(self):
        for target, (architecture, cpu) in release_policy.MACOS_TARGETS.items():
            with self.subTest(target=target):
                (self.stage / "w2-client").write_bytes(mach_o(cpu))
                output = self.base / f"{architecture}.zip"
                result = self.package(output, target=target)
                repeat = self.base / f"{architecture}-repeat.zip"
                self.package(repeat, target=target)
                self.assertEqual(output.read_bytes(), repeat.read_bytes())
                self.assertEqual(result["archive"]["sha256"], hashlib.sha256(output.read_bytes()).hexdigest())
                self.assertEqual(result["architecture"], architecture)
                self.assertEqual(result["signing"], "unsigned")
                self.assertFalse(result["notarized"])
                self.assertIn("explicitly selects", result["data_folder"])
                self.assertIn("runtime acceptance", result["limits"])
                self.assertLess(len(json.dumps(result)), 4096)
                checked = {"files": result["contents"], "directories": result["directories"]}
                package_macos.verify_archive(output, checked)
                with zipfile.ZipFile(output) as archive:
                    names = archive.namelist()
                    self.assertEqual(names, sorted(names))
                    self.assertEqual(len(names), 9)
                    for member in archive.infolist():
                        self.assertEqual(member.date_time, package_macos.ZIP_TIMESTAMP)
                        mode = member.external_attr >> 16
                        if member.is_dir():
                            self.assertEqual(mode, stat.S_IFDIR | 0o755)
                        elif member.filename == release_policy.MACOS_CLIENT:
                            self.assertEqual(mode, stat.S_IFREG | 0o755)
                            self.assertEqual(archive.read(member), mach_o(cpu))
                        else:
                            self.assertEqual(mode, stat.S_IFREG | 0o644)
                    self.assertEqual(archive.read(release_policy.MACOS_README), self.readme)
                    self.assertEqual(archive.read(release_policy.MACOS_PLIST), release_policy.macos_plist(target))
                    self.assertEqual(archive.read(release_policy.MACOS_NOTICES), self.notices)
                    self.assertEqual(archive.read(release_policy.MACOS_ICON), icon_gen.icns_bytes())

    def test_signed_archive_requires_only_the_resource_seal_and_ticket(self):
        stage = self.base / "signed-stage"
        package_macos.stage_app(self.stage, stage, self.target, root=self.root)
        signature = stage / release_policy.MACOS_SIGNATURE_DIRECTORY
        signature.mkdir()
        signature.chmod(0o755)
        for name in release_policy.MACOS_SIGNATURE_FILES:
            path = stage / name
            path.write_bytes(b"synthetic signature metadata")
            path.chmod(0o644)
        checked = release_policy.check(stage, "macos", root=self.root, layout="macos-app-signed")
        package_macos.archive_app(stage, self.output, checked)
        profile = "client-macos-app-signed"
        archived = release_inspect.inspect(self.output, profile, root=self.root)
        staged = release_inspect.inspect(stage, profile, root=self.root)
        self.assertEqual(archived["tree_sha256"], staged["tree_sha256"])
        with self.assertRaisesRegex(ValueError, "owned bundle layout"):
            release_inspect.inspect(self.output, "client-macos-app", root=self.root)
        ticket = stage / f"{release_policy.MACOS_BUNDLE}/Contents/CodeResources"
        ticket.unlink()
        with self.assertRaisesRegex(ValueError, "missing required files"):
            release_inspect.inspect(stage, profile, root=self.root)

    def test_invalid_flat_inputs_targets_and_source_identity_create_no_delivery(self):
        for target in ["unknown", "aarch64-apple-darwin"]:
            with self.subTest(target=target), self.assertRaisesRegex(ValueError, "target"):
                self.package(target=target)
        for commit in ["main", "A" * 40, "a" * 39]:
            with self.subTest(commit=commit), self.assertRaisesRegex(ValueError, "commit"):
                self.package(commit=commit)
        extra = self.stage / "movie.wmv"
        extra.write_bytes(b"excluded synthetic member")
        with self.assertRaisesRegex(ValueError, "Unexpected"):
            self.package()
        extra.unlink()
        (self.stage / "README.md").write_bytes(b"changed onboarding")
        with self.assertRaisesRegex(ValueError, "owned root README"):
            self.package()
        self.assertFalse(self.output.exists())
        self.assertFalse(list(self.base.glob("w2-macos-*")))

    def test_existing_stage_and_archive_are_preserved_and_failed_new_stage_is_removed(self):
        destination = self.base / "app-stage"
        destination.mkdir()
        retained = destination / "retained.txt"
        retained.write_bytes(b"user bytes")
        with self.assertRaises(FileExistsError):
            package_macos.stage_app(self.stage, destination, self.target, root=self.root)
        self.assertEqual(retained.read_bytes(), b"user bytes")
        self.output.write_bytes(b"existing delivery")
        with self.assertRaises(FileExistsError):
            self.package()
        self.assertEqual(self.output.read_bytes(), b"existing delivery")
        new_stage = self.base / "failed-stage"
        with mock.patch.object(package_macos, "_copy_checked", side_effect=OSError("disk full")):
            with self.assertRaisesRegex(OSError, "disk full"):
                package_macos.stage_app(self.stage, new_stage, self.target, root=self.root)
        self.assertFalse(new_stage.exists())

    def test_missing_or_changed_notices_prevent_app_staging_and_packaging(self):
        notices = self.stage / release_policy.NOTICES_NAME
        notices.unlink()
        with self.assertRaisesRegex(ValueError, "missing"):
            self.package()
        notices.write_bytes(b"altered licence notice")
        with self.assertRaisesRegex(ValueError, "owned root notices"):
            self.package()
        self.assertFalse(self.output.exists())
        self.assertFalse(list(self.base.glob("w2-macos-*")))

    def test_archive_write_failure_and_same_size_changed_stream_remove_partial_zip(self):
        with mock.patch.object(zipfile.ZipFile, "writestr", side_effect=OSError("disk full")):
            with self.assertRaisesRegex(OSError, "disk full"):
                self.package()
        self.assertFalse(self.output.exists())
        original = package_macos._copy_stream
        client_copies = 0

        def mutate(source, destination, expected_size):
            nonlocal client_copies
            if expected_size == len(mach_o()):
                client_copies += 1
                if client_copies == 2:  # The second copy streams the checked app into its ZIP.
                    data = bytearray(source.read())
                    data[-1] ^= 1
                    source = io.BytesIO(data)
            original(source, destination, expected_size)

        with mock.patch.object(package_macos, "_copy_stream", mutate):
            with self.assertRaisesRegex(ValueError, "Archived content"):
                self.package()
        self.assertFalse(self.output.exists())
        self.assertFalse(list(self.base.glob("w2-macos-*")))

    def test_post_archive_check_rejects_changed_permissions_and_plist_content(self):
        result = self.package()
        checked = {"files": result["contents"], "directories": result["directories"]}
        for alteration in ["mode", "content"]:
            changed = self.base / f"changed-{alteration}.zip"
            with zipfile.ZipFile(self.output) as source, zipfile.ZipFile(changed, "w") as destination:
                for member in source.infolist():
                    data = source.read(member)
                    if member.filename == release_policy.MACOS_PLIST:
                        if alteration == "mode":
                            member.external_attr = (stat.S_IFLNK | 0o644) << 16
                        else:
                            data = data.replace(b"OpenCan", b"OtherApp")
                    destination.writestr(member, data)
            with self.subTest(alteration=alteration), self.assertRaisesRegex(ValueError, "metadata|Archived content"):
                package_macos.verify_archive(changed, checked)

    def test_bounded_copy_rejects_shrink_and_growth(self):
        for data in [b"ab", b"abcd"]:
            with self.subTest(data=data), self.assertRaisesRegex(ValueError, "size|grew"):
                package_macos._copy_stream(io.BytesIO(data), io.BytesIO(), 3)


if __name__ == "__main__":
    unittest.main()
