"""Pipeline units without Cargo; every fixture byte is synthetic."""
import os
import hashlib
import io
import tarfile
import pathlib
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import icon_gen
import release_inspect
import release_pipeline
from test_release_policy import pe


class LicenceTests(unittest.TestCase):
    def test_every_and_term_needs_a_permissive_choice(self):
        for expression in ("MIT", "MIT OR Apache-2.0", "Apache-2.0/MIT",
                           "Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT",
                           "(MIT OR Apache-2.0) AND Unicode-3.0",
                           "MIT OR Apache-2.0 OR LGPL-2.1-or-later", "BSL-1.0"):
            with self.subTest(expression=expression):
                self.assertTrue(release_pipeline.licence_permitted(expression))
        for expression in (None, "", "GPL-3.0-only", "LGPL-2.1-or-later",
                           "MIT AND GPL-2.0-only", "Proprietary"):
            with self.subTest(expression=expression):
                self.assertFalse(release_pipeline.licence_permitted(expression))

    def test_workspace_members_are_exempt_and_third_party_failures_are_named(self):
        metadata = {"workspace_members": ["own"], "packages": [
            {"id": "own", "name": "w2-client", "version": "0.1.0", "license": None},
            {"id": "dep", "name": "dep", "version": "1.0.0", "license": "MIT OR Apache-2.0"}]}
        self.assertEqual(release_pipeline.check_licences(metadata), {"MIT OR Apache-2.0": 1})
        metadata["packages"].append({"id": "bad", "name": "copyleft", "version": "2.0.0",
                                     "license": "GPL-3.0-only"})
        with self.assertRaisesRegex(ValueError, "copyleft 2.0.0"):
            release_pipeline.check_licences(metadata)


class MplPolicyTests(unittest.TestCase):
    def test_weak_copyleft_requires_exact_reviewed_unmodified_version_and_full_notice(self):
        package = {"id": "mpl", "name": "symphonia", "version": "0.5.5", "license": "MPL-2.0",
                   "source": "registry+synthetic"}
        metadata = {"workspace_members": [], "packages": [package]}
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            text = "Synthetic licence text.\n"
            notice = "| symphonia | 0.5.5 | MPL-2.0 | https://crates.io/api/v1/crates/symphonia/0.5.5/download |\n<!-- MPL-2.0 license text -->\n" + text
            path = root / "THIRD_PARTY_NOTICES.md"; path.write_text(notice)
            with mock.patch.object(release_pipeline, "MPL_LICENSE_SHA256", hashlib.sha256(text.encode()).hexdigest()), \
                    mock.patch.object(release_pipeline, "verify_unmodified_registry") as verified:
                self.assertFalse(release_pipeline.licence_permitted("MPL-2.0"))
                self.assertEqual(release_pipeline.check_licences(metadata, root), {"MPL-2.0": 1})
                verified.assert_called_once_with(package, root)
                path.write_text(notice.replace("/0.5.5/download", "/latest/download"))
                with self.assertRaisesRegex(ValueError, "exact-version source notice"):
                    release_pipeline.check_licences(metadata, root)
                for expression in ["GPL-3.0-only", "AGPL-3.0-only", "Unknown"]:
                    package["license"] = expression
                    with self.assertRaisesRegex(ValueError, "not permitted"):
                        release_pipeline.check_licences(metadata, root)

    def test_registry_source_must_match_locked_archive_including_no_additional_files(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = pathlib.Path(directory)
            source = repo / "registry/src/index/symphonia-0.5.5"; source.mkdir(parents=True)
            cache = repo / "registry/cache/index/symphonia-0.5.5.crate"; cache.parent.mkdir(parents=True)
            original = b"pub fn decoded() {}\n"
            with tarfile.open(cache, "w:gz") as archive:
                entry = tarfile.TarInfo("symphonia-0.5.5/src/lib.rs"); entry.size = len(original)
                archive.addfile(entry, io.BytesIO(original))
            (source / "src").mkdir(); code = source / "src/lib.rs"; code.write_bytes(original)
            (source / ".cargo-ok").write_text("marker")
            digest = hashlib.sha256(cache.read_bytes()).hexdigest()
            (repo / "Cargo.lock").write_text('[[package]]\nname="symphonia"\nversion="0.5.5"\nsource="registry+synthetic"\nchecksum="'+digest+'"\n')
            package = {"name": "symphonia", "version": "0.5.5", "source": "registry+synthetic", "manifest_path": str(source / "Cargo.toml")}
            release_pipeline.verify_unmodified_registry(package, repo)
            code.write_bytes(original.replace(b"decoded", b"changed"))
            with self.assertRaisesRegex(ValueError, "modified"):
                release_pipeline.verify_unmodified_registry(package, repo)
            code.write_bytes(original); (source / "extra.rs").write_text("extra")
            with self.assertRaisesRegex(ValueError, "additional"):
                release_pipeline.verify_unmodified_registry(package, repo)


class PackagingTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.base = pathlib.Path(self.temp.name)
        self.root = self.base / "owned"
        self.root.mkdir()
        self.readme = b"Owned Windows client. Supply your own game data.\n"
        (self.root / "README.md").write_bytes(self.readme)
        (self.root / "THIRD_PARTY_NOTICES.md").write_text("Synthetic notices.\n")
        self.stage = self.base / "stage"
        self.stage.mkdir()
        (self.stage / "w2-client.exe").write_bytes(pe())
        (self.stage / "README.md").write_bytes(self.readme)
        (self.stage / "THIRD_PARTY_NOTICES.md").write_bytes((self.root / "THIRD_PARTY_NOTICES.md").read_bytes())

    def test_zip_is_deterministic_and_passes_artifact_inspection(self):
        first, second = self.base / "a.zip", self.base / "b.zip"
        release_pipeline.package_zip(self.stage, first, "windows", self.root)
        release_pipeline.package_zip(self.stage, second, "windows", self.root)
        self.assertEqual(first.read_bytes(), second.read_bytes())
        result = release_inspect.inspect(first, "client-windows", root=self.root)
        self.assertEqual([row["path"] for row in result["files"]], ["w2-client.exe", "README.md", "THIRD_PARTY_NOTICES.md"])

    def test_zip_refuses_an_unchecked_stage_and_keeps_existing_output(self):
        (self.stage / "Gfx.dir").write_bytes(b"synthetic")
        with self.assertRaisesRegex(ValueError, "Unexpected release entry"):
            release_pipeline.package_zip(self.stage, self.base / "c.zip", "windows", self.root)
        self.assertFalse((self.base / "c.zip").exists())
        (self.stage / "Gfx.dir").unlink()
        existing = self.base / "d.zip"
        existing.write_bytes(b"keep")
        with self.assertRaisesRegex(ValueError, "new .zip"):
            release_pipeline.package_zip(self.stage, existing, "windows", self.root)
        self.assertEqual(existing.read_bytes(), b"keep")


class ArchiveTests(unittest.TestCase):
    def test_archive_takes_only_allowlisted_top_level_trees_without_history(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = pathlib.Path(directory) / "repo"
            for name, data in {"README.md": "readme\n", "Cargo.toml": "[workspace]\n",
                               "crates/a/src/lib.rs": "\n", "game/WORMS2.EXE": "MZ",
                               "research/local/capture.md": "private\n",
                               ".local-tools/x.json": "{}",
                               "notes.txt": "private\n"}.items():
                path = repo / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(data)
            env = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@example.invalid",
                       GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@example.invalid")
            for command in (["init", "-q"], ["add", "-A"], ["commit", "-q", "-m", "fixture"]):
                subprocess.run(["git", "-C", str(repo), *command], check=True, env=env)
            commit = subprocess.run(["git", "-C", str(repo), "rev-parse", "HEAD"], check=True,
                                    capture_output=True, text=True).stdout.strip()
            target = pathlib.Path(directory) / "archive"
            # A tool run from a subdirectory still archives the repository root.
            release_pipeline.archive_commit(repo / "crates", commit, target)
            names = sorted(p.relative_to(target).as_posix() for p in target.rglob("*") if p.is_file())
            self.assertEqual(names, ["Cargo.toml", "README.md", "crates/a/src/lib.rs"])
            self.assertFalse((target / ".git").exists())
            exported = pathlib.Path(directory) / "export"
            release_pipeline.export_source.export(exported, target)
            release_inspect.inspect(exported, "source")


class DependencyPrewarmTests(unittest.TestCase):
    def test_selects_only_registry_roots_without_unsupported_registry_feature_flags(self):
        metadata = {"workspace_members": ["own"], "packages": [
            {"id": "own", "name": "w2-client", "version": "0.1.0", "source": None},
            {"id": "wgpu", "name": "wgpu", "version": "30.0.0", "source": "registry+synthetic"},
            {"id": "path", "name": "local", "version": "0.1.0", "source": None}],
            "resolve": {"nodes": [{"id": "own", "deps": [{"pkg": "wgpu"}, {"pkg": "path"}]},
                                   {"id": "wgpu", "features": ["vulkan", "dx12"]}]}}
        command = release_pipeline.dependency_build_command(metadata, "x86_64-pc-windows-gnu")
        self.assertEqual(command, ["cargo", "build", "--release", "--offline", "--locked", "-p",
                                   "wgpu@30.0.0", "--target", "x86_64-pc-windows-gnu"])
        metadata["resolve"]["nodes"][0]["deps"] = [{"pkg": "path"}]
        with self.assertRaisesRegex(ValueError, "No registry"):
            release_pipeline.dependency_build_command(metadata)


class SharedCheckoutTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.repo = pathlib.Path(self.temp.name) / "repo"
        source = self.repo / "crates/a/src/lib.rs"
        source.parent.mkdir(parents=True)
        source.write_text("pub struct Owned;\n")
        (self.repo / "Cargo.toml").write_text('[workspace]\nmembers = []\n')
        (self.repo / "Cargo.lock").write_text("# synthetic lock\n")
        (self.repo / "README.md").write_text("Owned client. Supply external data.\n")
        (self.repo / "THIRD_PARTY_NOTICES.md").write_text("Synthetic notices.\n")
        self.env = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@example.invalid",
                        GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@example.invalid")
        for command in (["init", "-q"], ["add", "Cargo.toml", "Cargo.lock", "README.md", "THIRD_PARTY_NOTICES.md", "crates"],
                        ["commit", "-q", "-m", "synthetic inputs"]):
            subprocess.run(["git", "-C", str(self.repo), *command], check=True, env=self.env)
        self.commit = subprocess.check_output(["git", "-C", str(self.repo), "rev-parse", "HEAD"], text=True).strip()

    def test_manifest_binds_only_committed_build_inputs_without_copying_source(self):
        first = release_pipeline.source_manifest(self.repo, self.commit)
        self.assertFalse(first["source_copy_created"])
        self.assertEqual(first["repo"], str(self.repo))
        self.assertEqual(len(first["compiler_inputs"]), 5)
        (self.repo / "docs").mkdir()
        (self.repo / "docs/work.md").write_text("Concurrent documentation.\n")
        second = release_pipeline.source_manifest(self.repo, self.commit)
        self.assertEqual(first["compiler_inputs_sha256"], second["compiler_inputs_sha256"])
        self.assertEqual(sorted(p.name for p in self.repo.iterdir()),
                         [".git", "Cargo.lock", "Cargo.toml", "README.md", "THIRD_PARTY_NOTICES.md", "crates", "docs"])
        for path in [self.repo / "crates/a/src/lib.rs", self.repo / "README.md"]:
            old = path.read_text(); path.write_text(old + "changed\n")
            with self.assertRaisesRegex(ValueError, "Publish compiler/release inputs"):
                release_pipeline.source_manifest(self.repo, self.commit)
            path.write_text(old)
        deleted = self.repo / "crates/a/src/lib.rs"
        old = deleted.read_bytes(); deleted.unlink()
        with self.assertRaisesRegex(ValueError, "Publish compiler/release inputs"):
            release_pipeline.source_manifest(self.repo, self.commit)
        deleted.write_bytes(old)
        (self.repo / "crates/a/src/new.rs").write_text("pub struct Unpublished;\n")
        with self.assertRaisesRegex(ValueError, "Publish compiler/release inputs"):
            release_pipeline.source_manifest(self.repo, self.commit)

    def test_in_place_build_uses_held_target_and_refuses_source_drift(self):
        target = pathlib.Path(self.temp.name) / "warm-target"
        logs = pathlib.Path(self.temp.name) / "logs"; logs.mkdir()
        original_run = subprocess.run
        def command(args, **kwargs):
            if args[:2] == ["cargo", "metadata"]:
                self.assertNotIn("--features", args)
                self.assertEqual(args[args.index("--filter-platform") + 1], "x86_64-unknown-linux-gnu")
                return subprocess.CompletedProcess(args, 0, '{"workspace_members":[],"packages":[]}')
            return original_run(args, **kwargs)
        def build(args, cwd, env, log):
            self.assertEqual(cwd, self.repo)
            self.assertEqual(env["CARGO_TARGET_DIR"], str(target))
            self.assertIn("--locked", args)
            client = target / "release/w2-client"; client.parent.mkdir(parents=True, exist_ok=True)
            client.write_bytes(b"synthetic owned output")
        env = {"CARGO_BUILD_JOBS": "1", "CARGO_TARGET_DIR": str(target)}
        with mock.patch.dict(os.environ, env), mock.patch.object(release_pipeline.subprocess, "run", side_effect=command), \
                mock.patch.object(release_pipeline, "_run", side_effect=build), \
                mock.patch.object(release_pipeline, "archive_commit", side_effect=AssertionError("private source copy")):
            result = release_pipeline.build_once(self.repo, self.commit, pathlib.Path(self.temp.name)/"unused", "linux", frozenset(), logs, False)
        self.assertEqual(result["client"], target / "release/w2-client")
        self.assertFalse((pathlib.Path(self.temp.name)/"unused").exists())
        import linux_sysroot
        baseline = {"linker": "/verified/linker.sh", "max_glibc": "2.35"}
        with mock.patch.dict(os.environ, env), mock.patch.object(release_pipeline.subprocess, "run", side_effect=command), \
                mock.patch.object(release_pipeline, "_run", side_effect=build), \
                mock.patch.object(linux_sysroot, "verify", return_value=baseline), \
                mock.patch.object(linux_sysroot, "check_abi", return_value="2.34"):
            linked = release_pipeline.build_once(self.repo, self.commit, self.repo/"unused", "linux", frozenset(), logs, False, linux_sysroot="/verified")
        self.assertEqual(linked["build_command"][1], "rustc")
        self.assertEqual(linked["build_command"][-3:], ["--", "-C", "linker=/verified/linker.sh"])
        self.assertEqual(linked["linux_sysroot"]["observed_glibc_floor"], "2.34")
        def drift(*args): (self.repo / "crates/a/src/lib.rs").write_text("pub struct Changed;\n")
        with mock.patch.dict(os.environ, env), mock.patch.object(release_pipeline.subprocess, "run", side_effect=command), \
                mock.patch.object(release_pipeline, "_run", side_effect=drift):
            with self.assertRaisesRegex(ValueError, "Publish compiler/release inputs"):
                release_pipeline.build_once(self.repo, self.commit, pathlib.Path(self.temp.name)/"unused", "linux", frozenset(), logs, False)

    def test_darwin_build_requires_available_licensed_sdk_and_target_is_explicit(self):
        self.assertEqual(release_pipeline.selected_target("macos", "aarch64-apple-darwin"), "aarch64-apple-darwin")
        with self.assertRaisesRegex(ValueError, "Unsupported macos target"):
            release_pipeline.selected_target("macos", "x86_64-pc-windows-gnu")
        with mock.patch.dict(os.environ, {"CARGO_TARGET_DIR": str(self.repo/"target"), "SDKROOT": ""}), \
                mock.patch.object(release_pipeline.sys, "platform", "linux"):
            with self.assertRaisesRegex(ValueError, "licensed SDK"):
                release_pipeline.build_once(self.repo, self.commit, self.repo/"unused", "macos", frozenset(), self.repo, False)


class VerificationTests(unittest.TestCase):
    def test_reports_counts_and_failing_names_from_both_suites(self):
        cargo_log = ("   |\n    warning text\n"
                     "test result: ok. 39 passed; 0 failed; 0 ignored\n"
                     "failures:\n    engine::tests::first\n    engine::tests::second\n"
                     "test result: FAILED. 10 passed; 2 failed; 1 ignored\n")

        def fake(command, cwd, env, stdout, stderr):
            stdout.write("Ran 7 tests in 0.1s\n\nOK\n" if "unittest" in command else cargo_log)
            return subprocess.CompletedProcess(command, 0 if "unittest" in command else 101)

        with tempfile.TemporaryDirectory() as directory, \
                mock.patch.object(release_pipeline.subprocess, "run", side_effect=fake):
            report = release_pipeline.verify_export(pathlib.Path(directory), {},
                                                    pathlib.Path(directory))
        self.assertEqual(report["python"]["passed"], 7)
        self.assertEqual(report["python"]["exit"], 0)
        self.assertEqual(report["cargo"]["passed"], 49)
        self.assertEqual(report["cargo"]["exit"], 101)
        self.assertEqual(report["cargo"]["failed"], ["engine::tests::first", "engine::tests::second"])


class EnvironmentTests(unittest.TestCase):
    def test_cargo_environment_requires_one_job_and_remaps_paths(self):
        with mock.patch.dict(os.environ, {"CARGO_BUILD_JOBS": "4"}):
            # CI runs this suite on an Actions runner, which is exempt from the slot rule.
            os.environ.pop("GITHUB_ACTIONS", None)
            with self.assertRaisesRegex(ValueError, "CARGO_BUILD_JOBS=1"):
                release_pipeline._cargo_env(pathlib.Path("/src"), pathlib.Path("/t"))
        with mock.patch.dict(os.environ, {"CARGO_BUILD_JOBS": "4", "GITHUB_ACTIONS": "true"}):
            release_pipeline._cargo_env(pathlib.Path("/src"), pathlib.Path("/t"))
        with mock.patch.dict(os.environ, {"CARGO_BUILD_JOBS": "1", "CARGO_HOME": "/cargo-home"}):
            env = release_pipeline._cargo_env(pathlib.Path("/src"), pathlib.Path("/t"))
        self.assertEqual(env["CARGO_TARGET_DIR"], "/t")
        self.assertEqual(env["RUST_TEST_THREADS"], "4")
        self.assertIn("--remap-path-prefix=/src=/w2", env["RUSTFLAGS"])
        self.assertIn("=/cargo", env["RUSTFLAGS"])
        self.assertIn("strip=symbols", env["RUSTFLAGS"])
        self.assertNotIn("no-insert-timestamp", env["RUSTFLAGS"])
        with mock.patch.dict(os.environ, {"CARGO_BUILD_JOBS": "1"}):
            windows = release_pipeline._cargo_env(pathlib.Path("/src"), pathlib.Path("/t"), "windows")
            macos = release_pipeline._cargo_env(pathlib.Path("/src"), pathlib.Path("/t"), "macos")
        self.assertIn("-Wl,--no-insert-timestamp", windows["RUSTFLAGS"])
        self.assertIn("strip=symbols", windows["RUSTFLAGS"])
        self.assertIn("-Wl,-S", macos["RUSTFLAGS"])
        self.assertNotIn("-no_uuid", macos["RUSTFLAGS"])
        self.assertIn("strip=symbols", macos["RUSTFLAGS"])

    def test_windows_resources_embed_icon_version_and_zero_coff_timestamp(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            source = root / "source"
            build = root / "build"
            source.mkdir()
            (source / "Cargo.toml").write_text('[workspace.package]\nversion = "0.2.1"\n')
            with mock.patch.object(release_pipeline.shutil, "which", return_value=None):
                self.assertIsNone(release_pipeline.compile_windows_resources(source, build, root / "w.log"))
                self.assertFalse(build.exists())

            def fake_run(command, cwd, env, log):
                self.assertEqual(command[:4], ["/usr/bin/x86_64-w64-mingw32-windres", "-O", "coff", "-i"])
                self.assertEqual((cwd / "OpenCan.ico").read_bytes(), icon_gen.ico_bytes())
                rc = (cwd / "opencan.rc").read_text()
                self.assertIn('1 ICON "OpenCan.ico"', rc)
                self.assertIn('VALUE "ProductName", "OpenCan"', rc)
                self.assertIn('VALUE "FileDescription", "OpenCan"', rc)
                self.assertIn('VALUE "FileVersion", "0.2.1"', rc)
                # Synthetic COFF header with a non-zero TimeDateStamp at bytes 4..8.
                coff = bytearray(24)
                coff[0:2] = b"\x64\x86"
                coff[4:8] = b"\x12\x34\x56\x78"
                (cwd / command[-1]).write_bytes(coff)

            with mock.patch.object(release_pipeline.shutil, "which", return_value="/usr/bin/x86_64-w64-mingw32-windres"), \
                    mock.patch.object(release_pipeline, "_run", side_effect=fake_run):
                obj = release_pipeline.compile_windows_resources(source, build, root / "w.log")
            self.assertIsNotNone(obj)
            data = obj.read_bytes()
            self.assertEqual(data[0:2], b"\x64\x86")
            self.assertEqual(data[4:8], b"\x00\x00\x00\x00")

    def test_actions_runners_may_use_parallel_jobs(self):
        # Hosted and self-hosted runners both run on dedicated CI machines.
        for environment in ("github-hosted", "self-hosted"):
            runner = {"CARGO_BUILD_JOBS": "4", "GITHUB_ACTIONS": "true", "RUNNER_ENVIRONMENT": environment}
            with mock.patch.dict(os.environ, runner):
                self.assertEqual(release_pipeline._cargo_env(pathlib.Path("/src"), pathlib.Path("/t"))["CARGO_BUILD_JOBS"], "4")
        with mock.patch.dict(os.environ, {"CARGO_BUILD_JOBS": "4", "RUNNER_ENVIRONMENT": "self-hosted"}):
            os.environ.pop("GITHUB_ACTIONS", None)
            with self.assertRaisesRegex(ValueError, "CARGO_BUILD_JOBS=1"):
                release_pipeline._cargo_env(pathlib.Path("/src"), pathlib.Path("/t"))

    def test_release_versions_extend_the_workspace_version_and_name_artifacts(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            (root / "Cargo.toml").write_text('[workspace.package]\nversion = "1.2.3"\n')
            for version in ("1.2.3", "1.2.3-rc.1"):
                self.assertEqual(release_pipeline.check_release_version(version, root), version)
            for version in ("1.2.4", "1.2.3.4", "v1.2.3", "1.2.3-"):
                with self.assertRaisesRegex(ValueError, "Release version must be 1.2.3"):
                    release_pipeline.check_release_version(version, root)
        self.assertEqual(release_pipeline.artifact_name("b" * 40, "macos", "aarch64-apple-darwin", "1.2.3"),
                         "opencan-1.2.3-macos-aarch64")
        self.assertEqual(release_pipeline.artifact_name("b" * 40, "windows", "x86_64-pc-windows-gnu"),
                         "w2-client-bbbbbbbbbbbb-windows-x86_64")

    def test_rejects_short_commits_and_unsupported_platforms(self):
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaisesRegex(ValueError, "full lowercase"):
                release_pipeline.run(".", "abc", directory, "linux")
            with self.assertRaisesRegex(ValueError, "platform"):
                release_pipeline.run(".", "a" * 40, directory, "plan9")


if __name__ == "__main__":
    unittest.main()
