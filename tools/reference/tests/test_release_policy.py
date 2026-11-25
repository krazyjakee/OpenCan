"""Synthetic staging directories exercise the release allowlist boundary."""

import hashlib
import io
import json
import os
import pathlib
import plistlib
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import icon_gen
import release_policy


def elf():
    header = bytearray(64)
    header[:7] = b"\x7fELF\x02\x01\x01"
    header[16:18] = (3).to_bytes(2, "little")
    header[18:20] = (62).to_bytes(2, "little")
    header[20:24] = (1).to_bytes(4, "little")
    return bytes(header) + b"synthetic owned client"


def pe():
    header = bytearray(128 + 24 + 112)
    header[:2] = b"MZ"
    header[60:64] = (128).to_bytes(4, "little")
    header[128:132] = b"PE\0\0"
    header[132:134] = (0x8664).to_bytes(2, "little")
    header[148:150] = (112).to_bytes(2, "little")
    header[150:152] = (2).to_bytes(2, "little")
    header[152:154] = (0x20b).to_bytes(2, "little")
    return bytes(header)


def mach_o(cpu=0x01000007):
    header = bytearray(32)
    header[:4] = b"\xcf\xfa\xed\xfe"
    header[4:8] = cpu.to_bytes(4, "little")
    header[12:16] = (2).to_bytes(4, "little")
    return bytes(header)


class ReleasePolicyTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.base = pathlib.Path(self.directory.name)
        self.root = self.base / "owned-source"
        self.root.mkdir()
        self.readme = b"Owned reconstruction instructions.\nSupply external game data.\n"
        self.notices = b"Owned synthetic third-party licence notices.\n"
        (self.root / "README.md").write_bytes(self.readme)
        (self.root / release_policy.NOTICES_NAME).write_bytes(self.notices)
        self.stage = self.base / "stage"
        self.stage.mkdir()

    def populate(self, platform="linux", data=None):
        name = "w2-client.exe" if platform == "windows" else "w2-client"
        if data is None:
            data = {"linux": elf, "windows": pe, "macos": mach_o}[platform]()
        path = self.stage / name
        path.write_bytes(data)
        (self.stage / "README.md").write_bytes(self.readme)
        (self.stage / release_policy.NOTICES_NAME).write_bytes(self.notices)
        return path, data

    def check(self, platform="linux", directory=None):
        return release_policy.check(directory or self.stage, platform, root=self.root)

    def test_accepts_each_explicit_platform_header_and_returns_only_metadata(self):
        for platform, kind in [("linux", "elf"), ("windows", "pe"), ("macos", "mach-o")]:
            with self.subTest(platform=platform):
                for path in self.stage.iterdir():
                    path.unlink()
                client, data = self.populate(platform)
                result = self.check(platform)
                self.assertEqual(result["platform"], platform)
                self.assertEqual(result["total_bytes"], len(data) + len(self.readme) + len(self.notices))
                self.assertEqual(result["files"][0], {
                    "path": client.name, "bytes": len(data), "format": kind,
                    "sha256": hashlib.sha256(data).hexdigest(),
                })
                self.assertEqual(result["files"][1]["sha256"], hashlib.sha256(self.readme).hexdigest())
                self.assertEqual(result["files"][2], {
                    "path": release_policy.NOTICES_NAME, "bytes": len(self.notices),
                    "sha256": hashlib.sha256(self.notices).hexdigest(),
                })
                self.assertLess(len(json.dumps(result)), 1024)

    def test_rejects_missing_files_both_clients_and_wrong_platform_filename(self):
        with self.assertRaisesRegex(ValueError, "missing"):
            self.check()
        client, _ = self.populate()
        (self.stage / "README.md").unlink()
        with self.assertRaisesRegex(ValueError, "missing"):
            self.check()
        (self.stage / "README.md").write_bytes(self.readme)
        extra = self.stage / "w2-client.exe"
        extra.write_bytes(pe())
        with self.assertRaisesRegex(ValueError, "exactly one"):
            self.check()
        client.unlink()
        with self.assertRaisesRegex(ValueError, "platform-named"):
            self.check()

    def test_rejects_extra_assets_and_even_empty_subdirectories(self):
        self.populate()
        for name in ["game", "research", "decoded", "cache"]:
            extra = self.stage / name
            extra.mkdir()
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "Unexpected"):
                self.check()
            extra.rmdir()
        for name in ["worms2.exe", "pixel.bmp", "level.lnd", "original.json", "extra.md"]:
            extra = self.stage / name
            extra.write_bytes(b"synthetic excluded extra")
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "Unexpected"):
                self.check()
            extra.unlink()

    def test_rejects_stage_and_file_symlinks_without_accepting_matching_readme(self):
        self.populate()
        alias = self.base / "stage-link"
        alias.symlink_to(self.stage, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "symlink"):
            self.check(directory=alias)
        readme = self.stage / "README.md"
        readme.unlink()
        readme.symlink_to(self.root / "README.md")
        with self.assertRaisesRegex(ValueError, "symlink"):
            self.check()
        readme.unlink()
        readme.write_bytes(self.readme)
        client = self.stage / "w2-client"
        client.unlink()
        client.symlink_to(self.root / "README.md")
        with self.assertRaisesRegex(ValueError, "symlink"):
            self.check()

    @unittest.skipUnless(hasattr(os, "mkfifo"), "FIFO metadata is unavailable")
    def test_rejects_nonregular_client_before_opening_it(self):
        client, _ = self.populate()
        client.unlink()
        os.mkfifo(client)
        with self.assertRaisesRegex(ValueError, "regular"):
            self.check()

    def test_rejects_parent_traversal_and_unsupported_platform(self):
        self.populate()
        with self.assertRaisesRegex(ValueError, "traversal"):
            self.check(directory=self.stage / ".." / self.stage.name)
        with self.assertRaisesRegex(ValueError, "Unsupported"):
            self.check(platform="unknown")

    def test_readme_must_equal_owned_bytes_including_line_endings(self):
        self.populate()
        (self.stage / "README.md").write_bytes(self.readme.replace(b"\n", b"\r\n"))
        with self.assertRaisesRegex(ValueError, "owned root README"):
            self.check()

    def test_notices_are_required_exact_owned_bytes_and_cannot_be_symlinked(self):
        self.populate()
        path = self.stage / release_policy.NOTICES_NAME
        path.unlink()
        with self.assertRaisesRegex(ValueError, "missing"):
            self.check()
        path.write_bytes(self.notices.replace(b"\n", b"\r\n"))
        with self.assertRaisesRegex(ValueError, "owned root notices"):
            self.check()
        path.unlink()
        path.symlink_to(self.root / release_policy.NOTICES_NAME)
        with self.assertRaisesRegex(ValueError, "symlink"):
            self.check()

    def test_enforces_each_file_limit_and_aggregate_limit_without_large_fixtures(self):
        _, data = self.populate()
        for name, limit in [
            ("MAX_CLIENT_BYTES", len(data) - 1),
            ("MAX_README_BYTES", len(self.readme) - 1),
            ("MAX_NOTICES_BYTES", len(self.notices) - 1),
            ("MAX_TOTAL_BYTES", len(data) + len(self.readme) + len(self.notices) - 1),
        ]:
            with self.subTest(name=name), mock.patch.object(release_policy, name, limit):
                with self.assertRaisesRegex(ValueError, "exceeds"):
                    self.check()

    def test_known_original_hash_is_rejected_even_under_an_allowed_client_name(self):
        _, data = self.populate()
        known = release_policy.ORIGINAL_BINARY_HASHES | {hashlib.sha256(data).hexdigest()}
        with mock.patch.object(release_policy, "ORIGINAL_BINARY_HASHES", known):
            with self.assertRaisesRegex(ValueError, "pinned original"):
                self.check()

    def test_rejects_wrong_format_and_nonexecuting_header_roles(self):
        client, _ = self.populate()
        for data in [b"#!/bin/sh\n", pe(), mach_o()]:
            client.write_bytes(data)
            with self.assertRaisesRegex(ValueError, "ELF"):
                self.check()
        bad = bytearray(elf())
        bad[16:18] = (1).to_bytes(2, "little")
        client.write_bytes(bad)
        with self.assertRaisesRegex(ValueError, "executable/PIE"):
            self.check()

    def test_pe_offsets_truncation_and_dll_flag_fail_clearly(self):
        client, _ = self.populate("windows")
        bad_offset = bytearray(pe())
        bad_offset[60:64] = (0xffffffff).to_bytes(4, "little")
        bad_dll = bytearray(pe())
        bad_dll[150:152] = (0x2002).to_bytes(2, "little")
        for data in [bad_offset, bad_dll, pe()[:-1]]:
            client.write_bytes(data)
            with self.assertRaisesRegex(ValueError, "PE"):
                self.check("windows")

    def test_mach_o_roles_and_command_bounds_fail_clearly(self):
        client, _ = self.populate("macos")
        dylib = bytearray(mach_o())
        dylib[12:16] = (6).to_bytes(4, "little")
        commands = bytearray(mach_o())
        commands[16:20] = (1).to_bytes(4, "little")
        for data in [dylib, commands, mach_o()[:-1]]:
            client.write_bytes(data)
            with self.assertRaisesRegex(ValueError, "Mach-O"):
                self.check("macos")

    def test_hardlinked_owned_client_is_allowed_and_unchanged(self):
        original = self.root / "built-client"
        original.write_bytes(elf())
        os.link(original, self.stage / "w2-client")
        (self.stage / "README.md").write_bytes(self.readme)
        (self.stage / release_policy.NOTICES_NAME).write_bytes(self.notices)
        self.check()
        self.assertEqual(original.read_bytes(), elf())

    def test_streaming_digest_rejects_changed_sizes_and_growth(self):
        with mock.patch.object(release_policy, "HASH_CHUNK_BYTES", 3):
            self.assertEqual(release_policy._digest(io.BytesIO(b"abcdefg"), 7, 7), hashlib.sha256(b"abcdefg").hexdigest())
            with self.assertRaisesRegex(ValueError, "size changed"):
                release_policy._digest(io.BytesIO(b"abc"), 4, 7)
            with self.assertRaisesRegex(ValueError, "grew"):
                release_policy._digest(io.BytesIO(b"abcdefgh"), 7, 7)

    def populate_app(self, target="x86_64-apple-darwin"):
        for relative in release_policy.MACOS_DIRECTORIES:
            path = self.stage / relative
            path.mkdir()
            path.chmod(0o755)
        data = mach_o(release_policy.MACOS_TARGETS[target][1])
        for relative, content, mode in [
            (release_policy.MACOS_CLIENT, data, 0o755),
            (release_policy.MACOS_README, self.readme, 0o644),
            (release_policy.MACOS_PLIST, release_policy.macos_plist(target), 0o644),
            (release_policy.MACOS_NOTICES, self.notices, 0o644),
            (release_policy.MACOS_ICON, icon_gen.icns_bytes(), 0o644),
        ]:
            path = self.stage / relative
            path.write_bytes(content)
            path.chmod(mode)
        return data

    def check_app(self, target=None):
        return release_policy.check(self.stage, "macos", root=self.root,
                                    layout="macos-app", target=target)

    def test_macos_app_declares_and_checks_both_thin_64_bit_targets(self):
        self.populate_app()
        for target, (architecture, cpu) in release_policy.MACOS_TARGETS.items():
            with self.subTest(target=target):
                (self.stage / release_policy.MACOS_CLIENT).write_bytes(mach_o(cpu))
                (self.stage / release_policy.MACOS_PLIST).write_bytes(release_policy.macos_plist(target))
                result = self.check_app(target)
                self.assertEqual(result["layout"], "macos-app")
                self.assertEqual(result["target"], target)
                self.assertEqual(result["architecture"], architecture)
                self.assertEqual(result["directories"], list(release_policy.MACOS_DIRECTORIES))
                self.assertEqual([entry["path"] for entry in result["files"]], [
                    release_policy.MACOS_CLIENT, release_policy.MACOS_README, release_policy.MACOS_PLIST,
                    release_policy.MACOS_NOTICES, release_policy.MACOS_ICON,
                ])
                self.assertEqual(self.check_app(), result)

    def test_macos_app_rejects_any_additional_member_including_empty_directories(self):
        self.populate_app()
        for relative in [
            "README.md",
            f"{release_policy.MACOS_BUNDLE}/.DS_Store",
            f"{release_policy.MACOS_BUNDLE}/Contents/Resources/movie.wmv",
        ]:
            extra = self.stage / relative
            extra.write_bytes(b"synthetic excluded entry")
            with self.subTest(relative=relative), self.assertRaisesRegex(ValueError, "Unexpected"):
                self.check_app()
            extra.unlink()
        extra = self.stage / f"{release_policy.MACOS_BUNDLE}/Contents/Frameworks"
        extra.mkdir()
        with self.assertRaisesRegex(ValueError, "Unexpected"):
            self.check_app()

    def test_macos_app_rejects_symlinked_required_directories_and_hardlinked_files(self):
        self.populate_app()
        client = self.stage / release_policy.MACOS_CLIENT
        owned = self.base / "owned-client"
        client.rename(owned)
        os.link(owned, client)
        with self.assertRaisesRegex(ValueError, "hardlinked"):
            self.check_app()
        client.unlink()
        client.write_bytes(owned.read_bytes())
        client.chmod(0o755)
        directory = client.parent
        saved = self.base / "saved-MacOS"
        directory.rename(saved)
        directory.symlink_to(saved, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "symlink"):
            self.check_app()

    def test_macos_app_requires_canonical_executable_data_and_directory_modes(self):
        self.populate_app()
        for relative, original, changed in [
            (release_policy.MACOS_CLIENT, 0o755, 0o644),
            (release_policy.MACOS_README, 0o644, 0o755),
            (release_policy.MACOS_PLIST, 0o644, 0o600),
            (release_policy.MACOS_NOTICES, 0o644, 0o755),
            (release_policy.MACOS_ICON, 0o644, 0o755),
            (release_policy.MACOS_DIRECTORIES[0], 0o755, 0o700),
        ]:
            path = self.stage / relative
            path.chmod(changed)
            with self.subTest(relative=relative), self.assertRaisesRegex(ValueError, "mode"):
                self.check_app()
            path.chmod(original)

    def test_macos_app_plist_is_the_exact_owned_schema_not_an_extra_capability_channel(self):
        self.populate_app()
        path = self.stage / release_policy.MACOS_PLIST
        original = path.read_bytes()
        declaration = plistlib.loads(original)
        for changed in [
            b"invalid plist", b"<?xml version='1.0'?><plist>",
            plistlib.dumps({**declaration, "NSHighResolutionCapable": False}),
            plistlib.dumps({**declaration, "LSEnvironment": {"UNOWNED": "value"}}),
            plistlib.dumps({**declaration, "Worms2BuildTarget": "unsupported"}),
        ]:
            path.write_bytes(changed)
            with self.subTest(changed=changed[:40]), self.assertRaisesRegex(ValueError, "plist|Plist|target"):
                self.check_app()
        path.write_bytes(original)
        self.check_app()

    def test_macos_app_rejects_cpu_target_mismatch_missing_files_and_original_hashes(self):
        self.populate_app()
        with self.assertRaisesRegex(ValueError, "target"):
            self.check_app("aarch64-apple-darwin")
        client = self.stage / release_policy.MACOS_CLIENT
        client.write_bytes(mach_o(0x0100000c))
        with self.assertRaisesRegex(ValueError, "matching its target"):
            self.check_app()
        client.write_bytes(mach_o(12345))
        with self.assertRaisesRegex(ValueError, "CPU type"):
            self.check_app()
        client.write_bytes(mach_o())
        with mock.patch.object(release_policy, "ORIGINAL_BINARY_HASHES", {hashlib.sha256(mach_o()).hexdigest()}):
            with self.assertRaisesRegex(ValueError, "pinned original"):
                self.check_app()
        client.unlink()
        with self.assertRaisesRegex(ValueError, "missing"):
            self.check_app()

    def test_macos_app_includes_plist_in_bounded_stage_total_and_requires_macos(self):
        self.populate_app()
        total = self.check_app()["total_bytes"]
        with mock.patch.object(release_policy, "MAX_TOTAL_BYTES", total - 1):
            with self.assertRaisesRegex(ValueError, "exceeds"):
                self.check_app()
        with self.assertRaisesRegex(ValueError, "Unsupported release layout"):
            release_policy.check(self.stage, "linux", root=self.root, layout="macos-app")

    def test_macos_app_requires_exact_owned_bounded_notices(self):
        self.populate_app()
        notices = self.stage / release_policy.MACOS_NOTICES
        notices.write_bytes(b"replacement licence bytes")
        with self.assertRaisesRegex(ValueError, "owned root notices"):
            self.check_app()
        notices.write_bytes(self.notices)
        with mock.patch.object(release_policy, "MAX_NOTICES_BYTES", len(self.notices) - 1):
            with self.assertRaisesRegex(ValueError, "exceeds"):
                self.check_app()
        notices.unlink()
        with self.assertRaisesRegex(ValueError, "missing"):
            self.check_app()

    def test_macos_app_requires_exact_generated_icon(self):
        self.populate_app()
        icon = self.stage / release_policy.MACOS_ICON
        icon.write_bytes(b"icns\x00\x00\x00\x08")
        with self.assertRaisesRegex(ValueError, "OpenCan.icns"):
            self.check_app()
        icon.unlink()
        with self.assertRaisesRegex(ValueError, "missing"):
            self.check_app()


if __name__ == "__main__":
    unittest.main()
