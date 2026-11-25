"""Seeded prohibited members; every fixture byte is synthetic."""
import hashlib
import io
import json
import os
import pathlib
import sys
import tarfile
import tempfile
import unittest
import zipfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import package_preview
import release_inspect
from test_release_policy import elf, pe


def tar_bytes(members):
    """members: (name, bytes) for files or (name, None, kind, link) for links."""
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w:gz") as archive:
        for member in members:
            info = tarfile.TarInfo(member[0])
            if member[1] is None:
                info.type = tarfile.SYMTYPE if member[2] == "sym" else tarfile.LNKTYPE
                info.linkname = member[3]
                archive.addfile(info)
            else:
                info.size = len(member[1])
                archive.addfile(info, io.BytesIO(member[1]))
    return raw.getvalue()


class InspectTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.base = pathlib.Path(self.temp.name)
        self.root = self.base / "owned"
        self.root.mkdir()
        self.readme = b"Owned client. Supply your own game data.\n"
        (self.root / "README.md").write_bytes(self.readme)
        self.notices = b"Synthetic third-party notices.\n"
        (self.root / "THIRD_PARTY_NOTICES.md").write_bytes(self.notices)
        self.export = self.base / "export"
        for name, data in {
            "README.md": self.readme,
            "Cargo.toml": b"[workspace]\n",
            "crates/w2-ui/src/shader.wgsl": b"// synthetic shader\n",
            "crates/w2-sim/src/lib.rs": b"#![no_std]\n",
            "docs/PLAN.md": b"# Plan\n",
            "tools/reference/tool.py": b"print('ok')\n",
            "scripts/play.sh": b"#!/bin/sh\n",
        }.items():
            path = self.export / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)

    def inspect(self, target, profile="source", originals=frozenset()):
        return release_inspect.inspect(target, profile, originals, root=self.root)

    def seed(self, name, data):
        path = self.export / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)

    def assert_rejected(self, pattern, target=None, profile="source", originals=frozenset()):
        with self.assertRaisesRegex(ValueError, pattern):
            self.inspect(target or self.export, profile, originals)

    def test_clean_source_export_passes_with_a_stable_tree_digest(self):
        first = self.inspect(self.export)
        self.assertEqual(first["members"], 7)
        self.assertEqual(first["profile"], "source")
        again = self.inspect(self.export)
        self.assertEqual(first["tree_sha256"], again["tree_sha256"])
        self.seed("docs/PLAN.md", b"# Changed\n")
        self.assertNotEqual(self.inspect(self.export)["tree_sha256"], first["tree_sha256"])

    def test_rejects_seeded_original_installation_and_local_research_paths(self):
        for name in ("game/Data/Gfx/Gfx.dir", "research/local/capture.md",
                     "crates/target/release/notes.md", "tools/.analysis/state.json",
                     "docs/.git/config.md"):
            with self.subTest(name=name):
                self.seed(name, b"synthetic\n")
                self.assert_rejected("Prohibited|outside the public")
                (self.export / name).unlink()

    def test_rejects_seeded_original_data_media_and_decompiler_suffixes(self):
        for name in ("docs/Gfx.dir", "docs/land.dat", "docs/Fire.wav", "docs/intro.avi",
                     "docs/frame.png", "docs/font.ttf", "docs/worms2.gpr", "docs/w2.i64",
                     "docs/bundle.zip", "docs/WORMS2.EXE"):
            with self.subTest(name=name):
                self.seed(name, b"synthetic\n")
                self.assert_rejected("Prohibited original/derived file type")
                (self.export / name).unlink()

    def test_rejects_media_executable_and_archive_magic_under_text_names(self):
        bitmap = b"BM" + b"\0" * 12 + (40).to_bytes(4, "little") + b"\0" * 8
        for data in (b"RIFF\0\0\0\0WAVEfmt ", b"MZ\x90\0", elf(), bitmap,
                     b"\x89PNG\r\n\x1a\n", b"PK\x03\x04", b"\x1f\x8b\x08",
                     b"SQLite format 3\0", b"SMK2", b"OggS"):
            with self.subTest(magic=data[:4]):
                self.seed("docs/notes.md", data)
                self.assert_rejected("Prohibited .* content")
        self.seed("docs/notes.md", b"BM text that is not a bitmap header at all\n")
        self.inspect(self.export)

    def test_rejects_binary_payloads_without_magic_in_source_text(self):
        for data in (b"XXXX\x10\x00\x00\x00raw pcm", "caf\u00e9".encode("latin-1"),
                     b"text then \x00 nul\n"):
            with self.subTest(data=data[:8]):
                self.seed("docs/notes.md", data)
                self.assert_rejected("not NUL-free UTF-8 text")
        self.seed("docs/notes.md", "UTF-8 caf\u00e9 and \u2014 dashes\n".encode())
        self.inspect(self.export)

    def test_rejects_a_renamed_original_by_digest(self):
        data = b"synthetic stand-in for an original level file\n"
        self.seed("docs/renamed.md", data)
        self.inspect(self.export)
        self.assert_rejected("original file digest",
                             originals=frozenset({hashlib.sha256(data).hexdigest()}))

    def test_rejects_files_outside_the_export_allowlist_and_unknown_suffixes(self):
        for name in ("notes.txt", "scripts/other.sh", "crates/w2-ui/blob.bin",
                     "research/notes/x.md"):
            with self.subTest(name=name):
                self.seed(name, b"synthetic\n")
                self.assert_rejected("outside the public source allowlist")
                (self.export / name).unlink()

    def test_rejects_symlinks_in_directories_and_links_or_traversal_in_archives(self):
        if os.name == "posix":
            (self.export / "docs/link.md").symlink_to(self.export / "docs/PLAN.md")
            self.assert_rejected("Non-regular|Symlink")
            (self.export / "docs/link.md").unlink()
        for members, pattern in (
                ([("docs/a.md", b"x"), ("docs/b.md", None, "sym", "/etc/passwd")], "symlink"),
                ([("docs/a.md", b"x"), ("docs/b.md", None, "lnk", "docs/a.md")], "hardlink"),
                ([("../escape.md", b"x")], "traversal"),
                ([("/abs/x.md", b"x")], "Absolute"),
                ([("docs/A.md", b"x"), ("docs/a.md", b"y")], "case-colliding")):
            with self.subTest(pattern=pattern):
                archive = self.base / "seeded.tar.gz"
                archive.write_bytes(tar_bytes(members))
                self.assert_rejected(pattern, target=archive)

    def test_client_archive_accepts_only_client_and_owned_readme(self):
        stage = self.base / "stage"
        stage.mkdir()
        (stage / "w2-client").write_bytes(elf())
        (stage / "README.md").write_bytes(self.readme)
        (stage / "THIRD_PARTY_NOTICES.md").write_bytes(self.notices)
        archive = self.base / "client.tar.gz"
        package_preview.package(stage, archive, "b" * 40, root=self.root)
        result = self.inspect(archive, "client-linux")
        self.assertEqual([row["path"] for row in result["files"]], ["w2-client", "README.md", "THIRD_PARTY_NOTICES.md"])
        seeded = self.base / "seeded.tar.gz"
        for members, pattern in (
                ([("w2-client", elf()), ("README.md", self.readme), ("Data/Gfx.dir", b"x")],
                 "Unexpected client artifact member"),
                ([("w2-client", elf()), ("README.md", b"other\n")], "owned root"),
                ([("w2-client", pe()), ("README.md", self.readme)], "Client header"),
                ([("w2-client", elf())], "exactly its client")):
            with self.subTest(pattern=pattern):
                seeded.write_bytes(tar_bytes(members))
                self.assert_rejected(pattern, target=seeded, profile="client-linux")

    def test_zip_client_artifact_and_seeded_zip_members(self):
        archive = self.base / "client.zip"
        with zipfile.ZipFile(archive, "w") as handle:
            handle.writestr("w2-client.exe", pe())
            handle.writestr("README.md", self.readme)
            handle.writestr("THIRD_PARTY_NOTICES.md", self.notices)
        self.assertEqual(self.inspect(archive, "client-windows")["members"], 3)
        seeded = self.base / "seeded.zip"
        with zipfile.ZipFile(seeded, "w") as handle:
            handle.writestr("w2-client.exe", pe())
            handle.writestr("README.md", self.readme)
            handle.writestr("THIRD_PARTY_NOTICES.md", self.notices)
            handle.writestr("WORMS2.EXE", b"MZ synthetic")
        self.assert_rejected("Unexpected client artifact member", target=seeded,
                             profile="client-windows")
        linked = self.base / "linked.zip"
        with zipfile.ZipFile(linked, "w") as handle:
            link = zipfile.ZipInfo("w2-client.exe")
            link.external_attr = 0o120777 << 16
            handle.writestr(link, "C:/Games/Worms2/WORMS2.EXE")
            handle.writestr("README.md", self.readme)
            handle.writestr("THIRD_PARTY_NOTICES.md", self.notices)
        self.assert_rejected("non-regular", target=linked, profile="client-windows")

    def test_digest_list_round_trip_and_validation(self):
        installation = self.base / "installation"
        (installation / "Data").mkdir(parents=True)
        (installation / "Data" / "a.bin").write_bytes(b"one")
        (installation / "b.bin").write_bytes(b"two")
        output = self.base / "digests.json"
        self.assertEqual(release_inspect.build_digests(installation, output), 2)
        loaded = release_inspect.load_digests(output)
        self.assertIn(hashlib.sha256(b"one").hexdigest(), loaded)
        output.write_text(json.dumps(["short"]))
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            release_inspect.load_digests(output)

    def test_rejects_unknown_profile_and_non_archive_files(self):
        with self.assertRaisesRegex(ValueError, "profile"):
            self.inspect(self.export, "client-plan9")
        loose = self.base / "loose.bin"
        loose.write_bytes(b"not an archive")
        with self.assertRaisesRegex(ValueError, "Unsupported archive format"):
            self.inspect(loose)



class MacosAppInspectionTests(unittest.TestCase):
    def test_owned_app_zip_and_directory_share_exact_target_bound_contents(self):
        import package_macos
        import release_policy
        from test_release_policy import mach_o
        for target, (_, cpu) in release_policy.MACOS_TARGETS.items():
            with self.subTest(target=target), tempfile.TemporaryDirectory() as directory:
                base = pathlib.Path(directory); root = base/"owned"; root.mkdir()
                (root/"README.md").write_text("Owned app, external data.\n")
                flat = base/"flat"; flat.mkdir()
                client = bytearray(mach_o()); client[4:8] = cpu.to_bytes(4,"little")
                (flat/"w2-client").write_bytes(client)
                (flat/"README.md").write_bytes((root/"README.md").read_bytes())
                (root/"THIRD_PARTY_NOTICES.md").write_text("Synthetic notices.\n")
                (flat/"THIRD_PARTY_NOTICES.md").write_bytes((root/"THIRD_PARTY_NOTICES.md").read_bytes())
                app = base/"app"
                checked = package_macos.stage_app(flat, app, target, root=root)
                first = release_inspect.inspect(app,"client-macos-app",root=root)
                archive = base/"app.zip"
                package_macos.package(flat,archive,"a"*40,target,root=root)
                second = release_inspect.inspect(archive,"client-macos-app",root=root)
                self.assertEqual(first["target"],target)
                self.assertEqual(first["tree_sha256"],second["tree_sha256"])
                self.assertEqual(len(second["files"]),5)
                with self.assertRaisesRegex(ValueError,"original file digest"):
                    release_inspect.inspect(archive,"client-macos-app",{checked["files"][0]["sha256"]},root=root)
                tampered = base/"tampered-icon.zip"
                with zipfile.ZipFile(archive) as src, zipfile.ZipFile(tampered, "w") as dst:
                    for info in src.infolist():
                        payload = b"icns\x00\x00\x00\x08" if info.filename == release_policy.MACOS_ICON else src.read(info)
                        dst.writestr(info, payload)
                with self.assertRaisesRegex(ValueError,"OpenCan.icns"):
                    release_inspect.inspect(tampered,"client-macos-app",root=root)
                extra = app/f"{release_policy.MACOS_BUNDLE}/Contents/Resources/Intro.wmv"
                extra.write_bytes(b"synthetic forbidden extra")
                with self.assertRaisesRegex(ValueError,"Unexpected macOS app entry"):
                    release_inspect.inspect(app,"client-macos-app",root=root)

    def test_app_archive_rejects_extra_members_and_symlink_outer_input(self):
        with tempfile.TemporaryDirectory() as directory:
            base=pathlib.Path(directory); archive=base/"bad.zip"
            with zipfile.ZipFile(archive,"w") as output: output.writestr("Intro.wmv",b"synthetic")
            with self.assertRaisesRegex(ValueError,"owned bundle layout"):
                release_inspect.inspect(archive,"client-macos-app",root=base)
            alias=base/"alias.zip"; alias.symlink_to(archive)
            with self.assertRaisesRegex(ValueError,"symlink"):
                release_inspect.inspect(alias,"client-macos-app",root=base)

if __name__ == "__main__":
    unittest.main()
