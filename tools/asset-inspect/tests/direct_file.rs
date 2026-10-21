//! Direct-path regressions use procedural bytes and temporary filesystem nodes.
//! Child deadlines ensure a FIFO regression fails without hanging the suite.

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const CHILD_DEADLINE: Duration = Duration::from_secs(5);

mod support;
use support::{Fixture, image};

fn inspect_direct(path: &Path) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_w2-asset-inspect"))
        .arg(path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + CHILD_DEADLINE;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return child.wait_with_output().unwrap(),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(None) => {
                // Reap even if it exits between the deadline and kill call.
                let _ = child.kill();
                child.wait().unwrap();
                panic!("Direct inspection exceeded its five-second deadline: {path:?}");
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                panic!("Could not poll direct inspection of {path:?}: {error}");
            }
        }
    }
}

fn assert_regular_file_error(path: &Path) {
    let output = inspect_direct(path);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "Non-file accepted: {path:?}");
    assert!(stderr.contains("must be a regular file"), "{stderr}");
    assert!(stderr.contains(&path.display().to_string()), "{stderr}");
}

#[test]
fn direct_directory_reports_regular_file_requirement_and_preserves_contents() {
    let fixture = Fixture::new();
    let file = fixture.path("synthetic.img");
    let bytes = image();
    fs::write(&file, &bytes).unwrap();
    let entries = fixture.entries();
    assert_regular_file_error(&fixture.0);
    assert!(fs::metadata(&fixture.0).unwrap().is_dir());
    assert_eq!(fixture.entries(), entries);
    assert_eq!(fs::read(file).unwrap(), bytes);
}

#[test]
fn direct_regular_img_retains_inspection_and_original_bytes() {
    let fixture = Fixture::new();
    let file = fixture.path("synthetic.img");
    let bytes = image();
    fs::write(&file, &bytes).unwrap();
    let entries = fixture.entries();
    let output = inspect_direct(&file);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("IMG structure: 8 × 2"));
    assert_eq!(fs::read(file).unwrap(), bytes);
    assert_eq!(fixture.entries(), entries);
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::fs::{FileTypeExt, MetadataExt, symlink};
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;

    // Identity, permissions, link count, size and write/change timestamps.
    // Access timestamps are irrelevant to whether inspection mutates a node.
    fn node_identity(path: &Path) -> (u64, u64, u32, u64, u64, i64, i64, i64, i64) {
        let metadata = fs::symlink_metadata(path).unwrap();
        (
            metadata.dev(),
            metadata.ino(),
            metadata.mode(),
            metadata.nlink(),
            metadata.len(),
            metadata.mtime(),
            metadata.mtime_nsec(),
            metadata.ctime(),
            metadata.ctime_nsec(),
        )
    }

    fn fifo(path: &Path) {
        let status = Command::new("mkfifo").arg(path).status().unwrap();
        assert!(
            status.success(),
            "Could not create synthetic FIFO: {path:?}"
        );
        assert!(fs::symlink_metadata(path).unwrap().file_type().is_fifo());
    }

    #[test]
    fn direct_symlink_to_regular_img_remains_supported_and_preserved() {
        let fixture = Fixture::new();
        let file = fixture.path("synthetic.img");
        let link = fixture.path("alias.img");
        let bytes = image();
        fs::write(&file, &bytes).unwrap();
        symlink("synthetic.img", &link).unwrap();
        let identity = node_identity(&link);
        let entries = fixture.entries();
        let output = inspect_direct(&link);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("IMG structure: 8 × 2"));
        assert_eq!(node_identity(&link), identity);
        assert_eq!(
            fs::read_link(&link).unwrap(),
            PathBuf::from("synthetic.img")
        );
        assert_eq!(fs::read(file).unwrap(), bytes);
        assert_eq!(fixture.entries(), entries);
    }

    #[test]
    fn direct_fifo_is_rejected_before_open_without_a_writer_or_mutation() {
        let fixture = Fixture::new();
        let pipe = fixture.path("synthetic.spr");
        fifo(&pipe);
        let identity = node_identity(&pipe);
        let entries = fixture.entries();
        // No writer is created; an attempted read-open must hit the deadline.
        assert_regular_file_error(&pipe);
        assert!(fs::symlink_metadata(&pipe).unwrap().file_type().is_fifo());
        assert_eq!(node_identity(&pipe), identity);
        assert_eq!(fixture.entries(), entries);
    }

    #[test]
    fn direct_symlink_to_fifo_is_rejected_without_a_writer_or_node_mutation() {
        let fixture = Fixture::new();
        let pipe = fixture.path("synthetic.spr");
        let link = fixture.path("alias.spr");
        fifo(&pipe);
        symlink("synthetic.spr", &link).unwrap();
        let pipe_identity = node_identity(&pipe);
        let link_identity = node_identity(&link);
        let entries = fixture.entries();
        assert_regular_file_error(&link);
        assert_eq!(node_identity(&pipe), pipe_identity);
        assert_eq!(node_identity(&link), link_identity);
        assert_eq!(
            fs::read_link(&link).unwrap(),
            PathBuf::from("synthetic.spr")
        );
        assert_eq!(fixture.entries(), entries);
    }

    #[test]
    fn direct_unix_socket_is_rejected_and_preserves_the_bound_node() {
        let fixture = Fixture::new();
        let socket = fixture.path("synthetic.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let identity = node_identity(&socket);
        let entries = fixture.entries();
        assert_regular_file_error(&socket);
        assert!(
            fs::symlink_metadata(&socket)
                .unwrap()
                .file_type()
                .is_socket()
        );
        assert_eq!(node_identity(&socket), identity);
        assert_eq!(fixture.entries(), entries);
        drop(listener);
    }
}
