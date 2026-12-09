import os
import pathlib
import stat
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
from export_source import export, source_files


class ExportTests(unittest.TestCase):
    def test_exports_only_the_owned_launcher_and_preserves_executable_mode(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory) / "source"
            scripts = root / "scripts"
            scripts.mkdir(parents=True)
            launcher = scripts / "play.sh"
            launcher.write_text("#!/bin/sh\nexit 0\n")
            launcher.chmod(0o755)
            (scripts / "private.sh").write_text("not allowlisted")
            (scripts / "private.json").write_text("{}")
            selected = [p.relative_to(root).as_posix() for p in source_files(root)]
            self.assertEqual(selected, ["scripts/play.sh"])
            target = pathlib.Path(directory) / "export"
            self.assertEqual(export(target, root), 1)
            self.assertEqual((target / "scripts/play.sh").read_bytes(), launcher.read_bytes())
            if os.name == "posix":
                self.assertEqual(stat.S_IMODE((target / "scripts/play.sh").stat().st_mode), 0o755)
            self.assertEqual([p.name for p in (target / "scripts").iterdir()], ["play.sh"])

    def test_rejects_a_symlinked_launcher_or_scripts_directory(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory) / "source"
            scripts = root / "scripts"
            scripts.mkdir(parents=True)
            outside = pathlib.Path(directory) / "outside"
            outside.mkdir()
            launcher = outside / "play.sh"
            launcher.write_text("#!/bin/sh\nexit 0\n")
            (scripts / "play.sh").symlink_to(launcher)
            with self.assertRaisesRegex(ValueError, "Symlink"):
                source_files(root)
            (scripts / "play.sh").unlink()
            scripts.rmdir()
            scripts.symlink_to(outside, target_is_directory=True)
            with self.assertRaisesRegex(ValueError, "Symlink"):
                source_files(root)

    def test_excludes_originals_local_analysis_and_derived_assets(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory) / "source"
            paths = ["Cargo.toml", "crates/x/src/lib.rs", "game/worms2.exe", "game/assets.wav",
                     "research/local/raw.json", "research/analysis/data.db", "cache/image.png",
                     "tools/reference/__pycache__/test.pyc", "docs/original.bmp"]
            for relative in paths:
                path = root / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"synthetic")
            selected = [p.relative_to(root).as_posix() for p in source_files(root)]
            self.assertEqual(selected, ["Cargo.toml", "crates/x/src/lib.rs"])
            target = pathlib.Path(directory) / "export"
            self.assertEqual(export(target, root), 2)
            self.assertFalse((target / "game").exists())

    def test_refuses_existing_or_in_repository_destination(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory) / "source"
            root.mkdir()
            with self.assertRaises(ValueError):
                export(root / "export", root)
            with self.assertRaises(ValueError):
                export(directory, root)

    def test_rejects_source_symlinks(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            (root / "docs").mkdir()
            (root / "docs/secret.md").symlink_to("/outside")
            with self.assertRaisesRegex(ValueError, "Symlink"):
                source_files(root)

    def test_rejects_a_symlinked_source_tree_root(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory) / "repo"
            root.mkdir()
            outside = pathlib.Path(directory) / "originals"
            outside.mkdir()
            (outside / "private.json").write_bytes(b"synthetic excluded data")
            (root / "docs").symlink_to(outside, target_is_directory=True)
            with self.assertRaisesRegex(ValueError, "Symlink"):
                source_files(root)

    def test_rejects_symlinked_root_configuration(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            (root / "Cargo.toml").symlink_to("outside.toml")
            with self.assertRaisesRegex(ValueError, "Symlink"):
                source_files(root)

    def test_exports_the_wgsl_shaders_the_ui_crate_compiles_in(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory) / "source"
            shader = root / "crates/w2-ui/src/shader.wgsl"
            shader.parent.mkdir(parents=True)
            shader.write_text("// synthetic shader\n")
            (shader.parent / "frame.png").write_bytes(b"\x89PNG")
            selected = [p.relative_to(root).as_posix() for p in source_files(root)]
            self.assertEqual(selected, ["crates/w2-ui/src/shader.wgsl"])

    def test_exports_only_pinned_bundled_fonts_not_arbitrary_ttf(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory) / "source"
            bundled = root / "crates/w2-ui/src/font/bundled"
            bundled.mkdir(parents=True)
            (bundled / "LilitaOne-Regular.ttf").write_bytes(b"\x00\x01\x00\x00")
            (bundled / "Other.ttf").write_bytes(b"\x00\x01\x00\x00")
            selected = [p.relative_to(root).as_posix() for p in source_files(root)]
            self.assertEqual(
                selected,
                ["crates/w2-ui/src/font/bundled/LilitaOne-Regular.ttf"],
            )


if __name__ == "__main__":
    unittest.main()
