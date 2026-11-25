"""Installer metadata from synthetic archives; no packaging tool or client is run."""
import hashlib
import json
import pathlib
import sys
import tarfile
import tempfile
import unittest
import xml.etree.ElementTree as ET
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import icon_gen
import package_installers
import package_preview
import release_inspect
import release_policy
import verify_installation
from test_release_policy import elf, mach_o, pe


class VersionTests(unittest.TestCase):
    def test_pre_releases_sort_before_the_final_package(self):
        self.assertEqual(package_installers.deb_version("0.1.0"), "0.1.0")
        self.assertEqual(package_installers.deb_version("0.1.0-rc.1"), "0.1.0~rc.1")
        self.assertEqual(package_installers.rpm_version("0.1.0"), ("0.1.0", "1"))
        self.assertEqual(package_installers.rpm_version("0.1.0-dev.gabc"), ("0.1.0", "0.1.dev.gabc"))

    def test_release_version_pattern_accepts_semver_pre_releases_only(self):
        for version in ("0.1.0", "0.1.0-rc.1", "1.2.3-dev.g0123abcdef01"):
            self.assertIsNotNone(release_policy.RELEASE_VERSION.fullmatch(version))
        for version in ("0.1", "v0.1.0", "0.1.0-", "0.1.0-rc..1", "0.1.0+build", "0.1.0-a/b"):
            self.assertIsNone(release_policy.RELEASE_VERSION.fullmatch(version))


class DependencyTests(unittest.TestCase):
    READELF = """
 0x0000000000000001 (NEEDED)             Shared library: [libasound.so.2]
 0x0000000000000001 (NEEDED)             Shared library: [libudev.so.1]
 0x0000000000000001 (NEEDED)             Shared library: [libgcc_s.so.1]
 0x0000000000000001 (NEEDED)             Shared library: [libm.so.6]
 0x0000000000000001 (NEEDED)             Shared library: [libc.so.6]
 0x000000000000000c (INIT)               0x1000
"""

    def test_debian_depends_name_reviewed_packages_and_the_glibc_floor(self):
        needed = package_installers.needed_libraries(self.READELF)
        self.assertEqual(needed, ["libasound.so.2", "libudev.so.1", "libgcc_s.so.1", "libm.so.6", "libc.so.6"])
        self.assertEqual(package_installers.deb_depends(needed, "2.35"),
                         "libc6 (>= 2.35), libasound2 | libasound2t64, libudev1, libgcc-s1")

    def test_rpm_requires_sonames_and_the_glibc_symbol_version(self):
        self.assertEqual(package_installers.rpm_requires(["libasound.so.2", "libc.so.6"], "2.34"),
                         ["libc.so.6(GLIBC_2.34)(64bit)", "libasound.so.2()(64bit)", "libc.so.6()(64bit)"])

    def test_unreviewed_libraries_fail_both_formats(self):
        for check in (package_installers.deb_depends, package_installers.rpm_requires):
            with self.assertRaisesRegex(ValueError, "Unreviewed shared library dependency: libSDL2"):
                check(["libc.so.6", "libSDL2-2.0.so.0"], "2.35")


class ArchiveTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.base = pathlib.Path(self.temp.name)
        self.root = self.base / "owned"
        self.stage = self.base / "stage"
        self.out = self.base / "out"
        for directory in (self.root, self.stage, self.out):
            directory.mkdir()
        for name, data in (("README.md", b"Owned README.\n"), (release_policy.NOTICES_NAME, b"Notices.\n")):
            (self.root / name).write_bytes(data)
            (self.stage / name).write_bytes(data)
        (self.stage / "w2-client").write_bytes(elf())
        self.archive = self.out / "opencan-0.1.0-linux-x86_64.tar.gz"
        package_preview.package(self.stage, self.archive, "a" * 40, root=self.root)
        inspected = release_inspect.inspect(self.archive, "client-linux", root=self.root)
        self.provenance = self.out / "opencan-0.1.0-linux-x86_64.provenance.json"
        self.provenance.write_text(json.dumps({
            "source_commit": "a" * 40, "release_version": "0.1.0", "platform": "linux",
            "target": "x86_64-unknown-linux-gnu",
            "archive": {"path": self.archive.name, "sha256": hashlib.sha256(self.archive.read_bytes()).hexdigest(),
                        "members": inspected["files"]}}))

    def test_load_binds_archive_to_provenance_and_extracts_checked_members(self):
        provenance, archive, inspected = package_installers.load(self.provenance, root=self.root)
        self.assertEqual(archive, self.archive)
        stage = package_installers.extract(archive, inspected["files"], self.base / "extracted")
        self.assertEqual((stage / "w2-client").read_bytes(), elf())
        self.assertEqual((stage / "w2-client").stat().st_mode & 0o777, 0o755)
        payload = package_installers.linux_payload(stage)
        self.assertEqual(sorted(payload), ["usr/bin/w2-client", "usr/share/applications/opencan.desktop",
                                           "usr/share/doc/opencan/README.md",
                                           f"usr/share/doc/opencan/{release_policy.NOTICES_NAME}",
                                           "usr/share/icons/hicolor/scalable/apps/opencan.svg"])
        desktop = payload["usr/share/applications/opencan.desktop"]
        self.assertIn(b"Exec=w2-client\n", desktop)
        self.assertIn(b"Icon=opencan\n", desktop)
        self.assertIn(b"StartupWMClass=opencan\n", desktop)
        self.assertEqual(payload["usr/share/icons/hicolor/scalable/apps/opencan.svg"], icon_gen.svg_bytes())

    def test_load_refuses_a_replaced_archive_or_missing_release_version(self):
        self.archive.write_bytes(self.archive.read_bytes() + b"\0")
        with self.assertRaisesRegex(ValueError, "provenance digest"):
            package_installers.load(self.provenance, root=self.root)
        data = json.loads(self.provenance.read_text())
        data["release_version"] = None
        self.provenance.write_text(json.dumps(data))
        with self.assertRaisesRegex(ValueError, "release_version"):
            package_installers.load(self.provenance, root=self.root)

    def test_formats_must_match_the_archive_platform(self):
        with self.assertRaisesRegex(ValueError, "msi does not match the linux archive"):
            package_installers.build(self.provenance, ["msi"], root=self.root)

    def test_verifier_requires_the_exact_release_file_set_and_checksums(self):
        package_installers.write_checksum(self.archive)
        for kind in ("deb", "rpm"):
            installer = self.out / f"opencan-0.1.0-linux-x86_64.{kind}"
            installer.write_bytes(kind.encode())
            package_installers.write_checksum(installer)
        provenance, installers = verify_installation.select(self.out, "linux")
        self.assertEqual(provenance, self.provenance)
        self.assertEqual(sorted(installers), ["deb", "rpm"])
        (self.out / "opencan-0.1.0-linux-x86_64.rpm").write_bytes(b"replaced")
        with self.assertRaisesRegex(ValueError, "Checksum file does not match"):
            verify_installation.select(self.out, "linux")
        (self.out / "stray.log").write_text("")
        with self.assertRaisesRegex(ValueError, r"extra \['stray.log'\]"):
            verify_installation.select(self.out, "linux")


class WindowsInstallerTests(unittest.TestCase):
    def test_per_user_msi_installs_exactly_the_archive_files_and_a_shortcut(self):
        ns = {"w": package_installers.WIX}
        with tempfile.TemporaryDirectory() as directory:
            stage = pathlib.Path(directory)
            package_installers.wix_source(stage, "0.1.0-rc.2", stage / "first.wxs")
            package_installers.wix_source(stage, "9.9.9", stage / "later.wxs")
            root = ET.parse(stage / "first.wxs").getroot()
            later = ET.parse(stage / "later.wxs").getroot()
        product = root.find("w:Product", ns)
        self.assertEqual(product.get("Version"), "0.1.0")
        self.assertEqual(root.find(".//w:Package", ns).get("InstallScope"), "perUser")
        self.assertEqual(package_installers.WINDOWS_KEY, "Software\\OpenCan")
        install_dir = root.find(".//w:Directory[@Id='INSTALLDIR']", ns)
        self.assertEqual(install_dir.get("Name"), "OpenCan")
        icon = root.find("w:Product/w:Icon", ns)
        self.assertIsNotNone(icon)
        self.assertEqual(icon.get("Id"), package_installers.WINDOWS_ICON_ID)
        arp_icon = root.find("w:Product/w:Property[@Id='ARPPRODUCTICON']", ns)
        self.assertIsNotNone(arp_icon)
        self.assertEqual(arp_icon.get("Value"), package_installers.WINDOWS_ICON_ID)
        files = [element.get("Name") for element in root.iterfind(".//w:File", ns)]
        self.assertEqual(files, list(package_installers.WINDOWS_FILES))
        shortcut = root.find(".//w:Shortcut", ns)
        self.assertEqual(shortcut.get("Target"), "[INSTALLDIR]w2-client.exe")
        self.assertEqual(shortcut.get("Icon"), package_installers.WINDOWS_ICON_ID)
        referenced = {element.get("Id") for element in root.iterfind(".//w:ComponentRef", ns)}
        self.assertEqual(referenced, {element.get("Id") for element in root.iterfind(".//w:Component", ns)})
        # Major upgrades find earlier installs by this code; it must never change.
        self.assertEqual(later.find("w:Product", ns).get("UpgradeCode"), product.get("UpgradeCode"))
        # wixl accepts only stage-relative sources and has no Package/@Platform,
        # MajorUpgrade/@Schedule or RemoveFolder/@Directory.
        self.assertEqual([element.get("Source") for element in root.iterfind(".//w:File", ns)], files)
        self.assertIsNone(root.find(".//w:Package", ns).get("Platform"))
        self.assertIsNone(root.find(".//w:MajorUpgrade", ns).get("Schedule"))
        parents = {child: parent for parent in root.iter() for child in parent}
        removed = {}
        for folder in root.iterfind(".//w:RemoveFolder", ns):
            self.assertIsNone(folder.get("Directory"))
            removed[folder.get("Id")] = parents[parents[folder]].get("Id")
        self.assertEqual(removed, {"RemoveInstallDir": "INSTALLDIR", "RemoveUserPrograms": "UserPrograms"})


class VerificationTests(unittest.TestCase):
    def test_architecture_checks_match_each_platform(self):
        with tempfile.TemporaryDirectory() as directory:
            client = pathlib.Path(directory) / "client"
            for platform, data, target in (("linux", elf(), None), ("windows", pe(), None),
                                           ("macos", mach_o(), "x86_64-apple-darwin"),
                                           ("macos", mach_o(0x0100000c), "aarch64-apple-darwin")):
                client.write_bytes(data)
                verify_installation.check_architecture(client, platform, target)
            client.write_bytes(elf())
            with self.assertRaises(ValueError):
                verify_installation.check_architecture(client, "windows", None)
            client.write_bytes(mach_o())
            with self.assertRaises(ValueError):
                verify_installation.check_architecture(client, "macos", "aarch64-apple-darwin")

    def test_smoke_requires_usage_and_refusal_of_unknown_options(self):
        usage = mock.Mock(returncode=0, stdout="Usage: w2-client [--asset-root <directory>]\n", stderr="")
        refused = mock.Mock(returncode=1, stdout="", stderr="Unknown or repeated option. Use --help for usage.\n")
        with mock.patch("subprocess.run", side_effect=[usage, refused]):
            verify_installation.smoke("w2-client")
        with mock.patch("subprocess.run", side_effect=[usage, mock.Mock(returncode=0, stderr="")]):
            with self.assertRaisesRegex(RuntimeError, "accepted an unknown option"):
                verify_installation.smoke("w2-client")
        with mock.patch("subprocess.run", side_effect=[mock.Mock(returncode=127, stdout="", stderr="libasound.so.2")]):
            with self.assertRaisesRegex(RuntimeError, "--help failed"):
                verify_installation.smoke("w2-client")


if __name__ == "__main__":
    unittest.main()
