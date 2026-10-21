"""Synthetic repository metadata and ABI reports; no downloads or native launch."""
import hashlib
import json
import lzma
import pathlib
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import linux_sysroot


class SysrootTests(unittest.TestCase):
    def test_signed_index_must_authenticate_exact_pinned_package(self):
        package = {"Package": "libc6", "Version": "2.35", "Architecture": "amd64",
                   "Filename": "pool/libc.deb", "Size": "10", "SHA256": "a" * 64}
        index = "\n".join(f"{k}: {v}" for k, v in package.items()) + "\n\n"
        compressed = lzma.compress(index.encode())
        lock = {"index": {"path": "main/Packages.xz", "bytes": len(compressed),
                           "sha256": hashlib.sha256(compressed).hexdigest()}, "packages": [package]}
        release = f"SHA256:\n {lock['index']['sha256']} {len(compressed)} main/Packages.xz\n".encode()
        linux_sysroot.validate_index(release, compressed, lock)
        lock["packages"] = [{**package, "SHA256": "b" * 64}]
        with self.assertRaisesRegex(ValueError, "differs from signed index"):
            linux_sysroot.validate_index(release, compressed, lock)
        with self.assertRaisesRegex(ValueError, "not authenticated"):
            linux_sysroot.validate_index(release.replace(b"main/Packages", b"other/Packages"), compressed, lock)

    def test_cached_downloads_need_exact_hash_and_size_and_reject_symlinks(self):
        with tempfile.TemporaryDirectory() as directory:
            path = pathlib.Path(directory) / "package.deb"; path.write_bytes(b"synthetic")
            sha = hashlib.sha256(b"synthetic").hexdigest()
            self.assertEqual(linux_sysroot.fetch("unused", path, 9, sha), path)
            path.write_bytes(b"modified!")
            with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
                linux_sysroot.fetch("unused", path, 9, sha)
            alias = path.with_name("alias"); alias.symlink_to(path)
            with self.assertRaisesRegex(ValueError, "Invalid"):
                linux_sysroot.fetch("unused", alias, 9, sha)

    def test_versioned_import_floor_is_a_gate_not_a_label(self):
        with mock.patch.object(subprocess, "check_output", return_value="Name: GLIBC_2.2.5 Flags: none\nName: GLIBC_2.34 Flags: none"):
            self.assertEqual(linux_sysroot.check_abi("owned", "2.35"), "2.34")
        with mock.patch.object(subprocess, "check_output", return_value="Name: GLIBC_2.39 Flags: none"):
            with self.assertRaisesRegex(ValueError, "above baseline"):
                linux_sysroot.check_abi("owned", "2.35")

    def test_receipt_binds_contents_and_wrapper_without_embedding_a_runtime_path(self):
        with tempfile.TemporaryDirectory() as directory:
            work = pathlib.Path(directory); root = work / "xroot"; root.mkdir()
            library = root / "libc.so.6"; library.write_bytes(b"synthetic")
            wrapper = work / "linker.sh"; wrapper.write_text(linux_sysroot.linker_script(root))
            receipt = {"lock_sha256": linux_sysroot.digest(linux_sysroot.LOCK), "max_glibc": "2.35",
                       "files": linux_sysroot.tree(root), "package_bytes": 9, "signature_fingerprint": "synthetic"}
            (work / "SYSROOT.json").write_text(json.dumps(receipt))
            self.assertEqual(linux_sysroot.verify(work)["linker"], str(wrapper))
            self.assertNotIn(",-rpath,", wrapper.read_text())
            library.write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "differs"):
                linux_sysroot.verify(work)


if __name__ == "__main__":
    unittest.main()
