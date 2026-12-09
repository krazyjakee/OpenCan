"""Synthetic production trees exercise the data-only client policy."""

import os
import json
import pathlib
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import client_policy


class ClientPolicyTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = pathlib.Path(self.directory.name)
        members = ", ".join(f'"{path}"' for path in client_policy.MEMBERS)
        self.root_manifest = self.root / "Cargo.toml"
        self.root_manifest.write_text(f"[workspace]\nmembers = [{members}]\n")
        for relative, name in client_policy.MEMBERS.items():
            crate = self.root / relative
            (crate / "src").mkdir(parents=True)
            manifest = f'[package]\nname = "{name}"\nversion = "0.1.0"\n'
            dependencies = client_policy.DEPENDENCIES.get(name, {})
            if dependencies:
                manifest += "[dependencies]\n"
                def toml(value):
                    if isinstance(value, dict):
                        return "{ " + ", ".join(f"{key} = {toml(item)}" for key, item in value.items()) + " }"
                    return json.dumps(value)
                for dependency, identity in dependencies.items():
                    manifest += f"{dependency} = {toml(identity)}\n"
            if name == "w2-ui":
                manifest += "[target.'cfg(windows)'.dependencies]\naccesskit_windows = \"=0.32.1\"\n"
            (crate / "Cargo.toml").write_text(manifest)
            (crate / "src/lib.rs").write_text(
                ("#![no_std]\nextern crate alloc;\n" if name in client_policy.PURE else "") + "pub struct Owned;\n")
        self.crate = self.root / "crates/w2-client"
        self.manifest = self.crate / "Cargo.toml"
        self.source = self.crate / "src/lib.rs"

    def test_windows_uia_dependency_stays_pinned_and_target_local(self):
        manifest = self.root / "crates/w2-ui/Cargo.toml"
        original = manifest.read_text()
        for changed in (
            original.replace('=0.32.1', '=0.32.0'),
            original.replace("cfg(windows)", "cfg(unix)"),
            original.replace("[target.'cfg(windows)'.dependencies]", "[dev-dependencies]"),
        ):
            with self.subTest(manifest=changed):
                manifest.write_text(changed)
                with self.assertRaises(ValueError):
                    client_policy.check(self.root)
        manifest.write_text(original)
        self.assertEqual(client_policy.check(self.root), len(client_policy.MEMBERS))

    def test_installer_launch_allowance_is_one_updater_file(self):
        updater = self.root / "crates/w2-update/src"
        launch = 'use std::process::Command;\npub fn run() { let _ = Command::new("msiexec.exe"); }\n'
        (updater / "msi.rs").write_text(launch)
        self.assertEqual(client_policy.check(self.root), len(client_policy.MEMBERS) + 1)
        for path, source in (
            (updater / "lib.rs", launch),
            (self.source, launch),
            (updater / "msi.rs", "use std::process::Child;\n"),
            (updater / "msi.rs", "use std::process as host;\n"),
        ):
            with self.subTest(path=path, source=source):
                original = path.read_text()
                path.write_text(source)
                with self.assertRaises(ValueError):
                    client_policy.check(self.root)
                path.write_text(original)
        (updater / "msi.rs").write_text(launch)
        self.assertEqual(client_policy.check(self.root), len(client_policy.MEMBERS) + 1)

    def test_native_shader_allowance_stays_inside_owned_renderer(self):
        crate = self.root / "crates/w2-ui"
        main = crate / "src/gpu.rs"
        main.write_text('const SHADER: &str = include_str!("shader.wgsl");')
        (crate / "src/shader.wgsl").write_text('@vertex fn main() {}')
        self.assertEqual(client_policy.check(self.root), len(client_policy.MEMBERS) + 1)
        (crate / "src/gpu").mkdir()
        indexed = crate / "src/gpu/indexed.rs"
        indexed.write_text('const SHADER: &str = include_str!("indexed.wgsl");')
        shader = crate / "src/gpu/indexed.wgsl"
        shader.write_text('@compute @workgroup_size(1) fn main() {}')
        self.assertEqual(client_policy.check(self.root), len(client_policy.MEMBERS) + 2)
        for file, source in [
            (main, 'include_str!("../../external.wgsl")'),
            (main, 'include_str!("indexed.wgsl")'),
            (indexed, 'include_str!("../shader.wgsl")'),
            (self.source, 'include_str!("shader.wgsl")'),
            (self.source, 'include_str!("indexed.wgsl")'),
        ]:
            previous = file.read_text()
            file.write_text(source)
            with self.assertRaises(ValueError):
                client_policy.check(self.root)
            file.write_text(previous)
        shader.write_text("x" * (64 * 1024 + 1))
        with self.assertRaises(ValueError):
            client_policy.check(self.root)

    def test_bundled_font_allowance_stays_pinned_to_menu_fonts(self):
        crate = self.root / "crates/w2-ui"
        font_dir = crate / "src/font/bundled"
        font_dir.mkdir(parents=True)
        real_bundled = client_policy.REPO / "crates/w2-ui/src/font/bundled"
        for filename in ("LilitaOne-Regular.ttf", "Nunito-ExtraBold.ttf"):
            (font_dir / filename).write_bytes((real_bundled / filename).read_bytes())
        menu = crate / "src/font/menu.rs"
        menu.write_text(
            'const A: &[u8] = include_bytes!("bundled/LilitaOne-Regular.ttf");\n'
            'const B: &[u8] = include_bytes!("bundled/Nunito-ExtraBold.ttf");\n'
        )
        self.assertEqual(client_policy.check(self.root), len(client_policy.MEMBERS) + 1)
        for file, source in [
            (menu, 'const X: &[u8] = include_bytes!("bundled/Other.ttf");'),
            (self.source, 'const X: &[u8] = include_bytes!("bundled/LilitaOne-Regular.ttf");'),
        ]:
            previous = file.read_text()
            file.write_text(source)
            with self.assertRaises(ValueError):
                client_policy.check(self.root)
            file.write_text(previous)
        (font_dir / "LilitaOne-Regular.ttf").write_bytes(b"\x00\x01\x00\x00tampered")
        with self.assertRaises(ValueError):
            client_policy.check(self.root)

    def test_accepts_exact_owned_dependencies_and_normal_process_utilities(self):
        self.source.write_text("use std::process::{ExitCode, id as process_id};\nfn main() -> ExitCode { let _ = process_id(); std::process::exit(0) }\n")
        self.assertEqual(client_policy.check(self.root), len(client_policy.MEMBERS))

    def test_pure_crates_require_no_std_and_cannot_reintroduce_host_capabilities(self):
        for name in sorted(client_policy.PURE):
            source = self.root / "crates" / name / "src/lib.rs"
            original = source.read_text()
            for changed in (
                original.replace("#![no_std]\n", ""),
                original + "extern crate std;\n",
                original + "use std::fs::File;\n",
            ):
                with self.subTest(name=name, source=changed):
                    source.write_text(changed)
                    with self.assertRaisesRegex(ValueError, "no_std|pure source"):
                        client_policy.check(self.root)
            source.write_text(original)

    def test_session_protocol_and_simulation_only_have_reviewed_dependencies(self):
        for name in ("w2-net", "w2-sim"):
            with self.subTest(name=name):
                manifest = self.root / "crates" / name / "Cargo.toml"
                original = manifest.read_text()
                manifest.write_text(original + '[dependencies.unexpected_transport]\nversion = "1"\n')
                with self.assertRaisesRegex(ValueError, "unapproved dependency"):
                    client_policy.check(self.root)
                manifest.write_text(original)

    def test_rejects_unapproved_audio_codec_and_feature_identity(self):
        path = self.root / "crates/w2-platform/Cargo.toml"
        original = path.read_text()
        for changed in (
            original.replace('default-features = false', 'default-features = true'),
            original.replace('"vorbis"', '"vorbis", "noise"'),
            original.replace('"=0.22.2"', '"0.22"'),
        ):
            with self.subTest(manifest=changed):
                path.write_text(changed)
                with self.assertRaisesRegex(ValueError, "unapproved dependency"):
                    client_policy.check(self.root)
        path.write_text(original)

    def test_hash_provider_requires_exact_pin_and_automatic_backend_without_extra_features(self):
        for name in ("w2-client", "w2-formats", "w2-replay", "w2-net"):
            path = self.root / "crates" / name / "Cargo.toml"
            original = path.read_text()
            declaration = 'sha2 = { version = "=0.10.9", default-features = false }'
            self.assertIn(declaration, original)
            self.assertEqual(client_policy.check(self.root), len(client_policy.MEMBERS))
            for changed in (
                original.replace('"=0.10.9"', '"0.10"'),
                original.replace(declaration, declaration[:-2] + ', features = ["asm"] }'),
                original.replace(declaration, declaration[:-2] + ', features = ["force-soft"] }'),
                original.replace(declaration, declaration[:-2] + ', features = [] }'),
                original.replace(declaration, declaration.replace('false', 'true')),
            ):
                with self.subTest(crate=name, manifest=changed):
                    path.write_text(changed)
                    with self.assertRaisesRegex(ValueError, "unapproved dependency"):
                        client_policy.check(self.root)
                path.write_text(original)

    def test_mission_inflater_requires_portable_backend_and_exact_pin(self):
        path = self.root / "crates/w2-formats/Cargo.toml"
        original = path.read_text()
        for changed in (
            original.replace('"=1.1.10"', '"1.1"'),
            original.replace('features = ["rust_backend"]', 'features = ["zlib"]'),
            original.replace('flate2 = { version = "=1.1.10", default-features = false',
                             'flate2 = { version = "=1.1.10", default-features = true'),
        ):
            with self.subTest(manifest=changed):
                path.write_text(changed)
                with self.assertRaisesRegex(ValueError, "unapproved dependency"):
                    client_policy.check(self.root)
        path.write_text(original)

    def test_controller_provider_requires_exact_pin_and_native_feature_profile(self):
        path = self.root / "crates/w2-platform/Cargo.toml"
        original = path.read_text()
        for changed in (
            original.replace('"=0.11.2"', '"0.11"'),
            original.replace('features = ["wgi"]', 'features = ["wgi", "serde-serialize"]'),
            original.replace('gilrs = { version = "=0.11.2",', 'gilrs = { version = "=0.11.2", optional = true,'),
        ):
            with self.subTest(manifest=changed):
                path.write_text(changed)
                with self.assertRaisesRegex(ValueError, "unapproved dependency"):
                    client_policy.check(self.root)
        path.write_text(original)

    def test_rejects_direct_and_aliased_process_launch_namespaces(self):
        for source in (
            'fn launch() { std::process::Command::new("original.exe"); }',
            'use std::process::Command as Runner; fn launch() { Runner::new("original.exe"); }',
            'use std::process as host; fn launch() { host::Command::new("original.exe"); }',
            'use std::{process::{Command as Runner}};',
            'use std::{process as host};',
            'use std::process::{self as host, id};',
            'use std::process::*;',
            'use std as host; fn launch() { host::process::Command::new("original.exe"); }',
            'extern crate std as host;',
            'use std::os::windows::process::CommandExt;',
            'fn launch() { std::process::r#Command::new("original.exe"); }',
        ):
            with self.subTest(source=source):
                self.source.write_text(source)
                with self.assertRaisesRegex(ValueError, "process launch"):
                    client_policy.check(self.root)

    def test_allows_test_launch_fixtures_but_checks_other_production_items(self):
        self.source.write_text('#[cfg(test)] mod tests { use std::process::Command; fn probe() { Command::new("owned-fixture"); } }\npub struct Owned;')
        (self.crate / "tests").mkdir()
        (self.crate / "tests/fixture.rs").write_text('use std::process::Command; fn main() { Command::new("owned-fixture"); }')
        self.assertEqual(client_policy.check(self.root), len(client_policy.MEMBERS) + 1)
        self.source.write_text(self.source.read_text() + '\nuse std::process::Command;')
        with self.assertRaisesRegex(ValueError, "process launch"):
            client_policy.check(self.root)

    def test_rejects_foreign_process_launch_declarations(self):
        self.source.write_text('unsafe extern "system" { fn CreateProcessW(); }')
        with self.assertRaisesRegex(ValueError, "foreign ABI"):
            client_policy.check(self.root)

    def test_mixed_cfg_is_not_exempted_as_test_only(self):
        self.source.write_text('#[cfg(any(test, feature="desktop"))] fn launch() { std::process::Command::new("fixture"); }')
        with self.assertRaisesRegex(ValueError, "process launch"):
            client_policy.check(self.root)

    def test_comments_strings_nested_comments_and_lifetimes_are_not_launches(self):
        self.source.write_text('''// use std::process::Command;
/* outer /* std::process::Command */ comment */
fn borrow<'a>(value: &'a str) -> &'a str { value }
const HELP: &str = r###"std::process::Command::new(\"original.exe\")"###;
const QUOTE: char = '\\'';
''')
        self.assertEqual(client_policy.check(self.root), len(client_policy.MEMBERS))

    def test_rejects_external_source_attributes_inclusions_and_targets(self):
        for source in ('#[path="../../../outside.rs"] mod outside;', 'include!("outside.rs");', 'include_bytes!("../../../game/original.exe");', '#[cfg_attr(feature="desktop", path="outside.rs")] mod outside;'):
            with self.subTest(source=source):
                self.source.write_text(source)
                with self.assertRaisesRegex(ValueError, "source"):
                    client_policy.check(self.root)
        self.source.write_text("pub struct Owned;")
        self.manifest.write_text(self.manifest.read_text() + '\n[lib]\npath = "../../outside.rs"\n')
        with self.assertRaisesRegex(ValueError, "external source"):
            client_policy.check(self.root)

    def test_rejects_build_script_and_proc_macro_escape(self):
        original = self.manifest.read_text()
        self.manifest.write_text(original + '\n[lib]\nproc-macro = true\n')
        with self.assertRaisesRegex(ValueError, "proc macro"):
            client_policy.check(self.root)
        self.manifest.write_text(original.replace('version = "0.1.0"', 'version = "0.1.0"\nbuild = "../../external-build.rs"'))
        with self.assertRaisesRegex(ValueError, "build script"):
            client_policy.check(self.root)
        self.manifest.write_text(original)
        (self.crate / "build.rs").write_text("fn main() {}")
        with self.assertRaisesRegex(ValueError, "build script"):
            client_policy.check(self.root)

    def test_rejects_unknown_dependency_and_changed_approved_identity(self):
        original = self.manifest.read_text()
        for modified in (
            original.replace('[dependencies]', '[dependencies]\nhost = "1"'),
            original.replace('path = "../w2-app"', 'path = "../../../external"'),
            original.replace('path = "../w2-ui"', 'path = "../../../external-ui"'),
            original + '\n[dev-dependencies]\nprobe = "1"\n',
            original + '\n[build-dependencies]\nprobe = "1"\n',
        ):
            with self.subTest(manifest=modified):
                self.manifest.write_text(modified)
                with self.assertRaisesRegex(ValueError, "dependency"):
                    client_policy.check(self.root)

    def test_rejects_unknown_duplicate_member_and_package_alias(self):
        original = self.root_manifest.read_text()
        for replacement in ('"crates/unknown"', '"crates/w2-app"'):
            self.root_manifest.write_text(original.replace('"crates/w2-client"', replacement))
            with self.assertRaisesRegex(ValueError, "member"):
                client_policy.check(self.root)
        self.root_manifest.write_text(original)
        self.manifest.write_text(self.manifest.read_text().replace('name = "w2-client"', 'name = "launcher"'))
        with self.assertRaisesRegex(ValueError, "package identity"):
            client_policy.check(self.root)

    def test_rejects_symlinked_sources_and_local_cargo_overrides(self):
        outside = self.root / "outside.rs"
        outside.write_text("pub struct Outside;")
        link = self.crate / "src/escape.rs"
        link.symlink_to(outside)
        with self.assertRaisesRegex(ValueError, "symlink"):
            client_policy.check(self.root)
        link.unlink()
        (self.root / ".cargo").mkdir()
        (self.root / ".cargo/config.toml").write_text('[build]\nrustc-wrapper = "launcher"')
        with self.assertRaisesRegex(ValueError, "Cargo configuration"):
            client_policy.check(self.root)

    def test_rejects_workspace_dependency_override(self):
        self.root_manifest.write_text(self.root_manifest.read_text() + '\n[patch.crates-io]\neframe = { path = "external" }\n')
        with self.assertRaisesRegex(ValueError, "overrides"):
            client_policy.check(self.root)

    def test_rejects_implicit_root_package_and_unknown_default_member(self):
        original = self.root_manifest.read_text()
        self.root_manifest.write_text(original + '\n[package]\nname = "launcher"\nversion = "1.0.0"\n')
        with self.assertRaisesRegex(ValueError, "unapproved package"):
            client_policy.check(self.root)
        self.root_manifest.write_text(original + 'default-members = ["external"]\n')
        with self.assertRaisesRegex(ValueError, "member"):
            client_policy.check(self.root)

    def test_source_byte_limit_accepts_exact_boundary_and_rejects_one_extra_byte(self):
        with mock.patch.object(client_policy, "MAX_SOURCE_BYTES", 64):
            self.source.write_bytes(b" " * 64)
            self.assertEqual(client_policy.check(self.root), len(client_policy.MEMBERS))
            self.source.write_bytes(b" " * 65)
            with self.assertRaisesRegex(ValueError, "input exceeds policy bound"):
                client_policy.check(self.root)

    def test_bounded_read_rechecks_growth_after_stat_and_reads_only_limit_plus_one(self):
        path = mock.MagicMock()
        path.stat.return_value.st_size = 8
        stream = path.open.return_value.__enter__.return_value
        stream.read.return_value = b" " * 9
        with self.assertRaisesRegex(ValueError, "input exceeds policy bound"):
            client_policy._read(path, 8)
        stream.read.assert_called_once_with(9)

    def test_directory_scan_errors_fail_closed(self):
        with mock.patch.object(client_policy.os, "scandir", side_effect=PermissionError("denied")):
            with self.assertRaises(PermissionError):
                client_policy.check(self.root)

    def test_missing_default_source_is_rejected_after_streaming_other_roots(self):
        self.source.unlink()
        (self.crate / "tests").mkdir()
        (self.crate / "tests/fixture.rs").write_text("pub struct Fixture;\n")
        with self.assertRaisesRegex(ValueError, "missing default owned source"):
            client_policy.check(self.root)

    def test_symlinked_directory_is_rejected_without_following_it(self):
        (self.crate / "src/outside").symlink_to(self.root, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "symlink"):
            client_policy.check(self.root)

    def test_terrain_entrypoint_symlink_is_rejected_before_reading_it(self):
        terrain = self.root / "crates/w2-terrain/src/lib.rs"
        terrain.unlink()
        terrain.symlink_to(self.source)
        with self.assertRaisesRegex(ValueError, "symlink"):
            client_policy.check(self.root)

    @unittest.skipUnless(hasattr(os, "mkfifo"), "requires a named-pipe fixture")
    def test_non_regular_rust_source_is_rejected_without_reading_it(self):
        os.mkfifo(self.crate / "src/blocked.rs")
        with self.assertRaisesRegex(ValueError, "non-regular owned source"):
            client_policy.check(self.root)


if __name__ == "__main__":
    unittest.main()
