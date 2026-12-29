//! Regression tests for the hardened ISO payload copy used by
//! `mark-recovery-usb` (M4.17.1-HOTFIX.2).
//!
//! These tests exercise the public `robust_copy` contract: streamed copy of
//! files larger than 2 GiB, SHA-256 verification, atomic replacement of an
//! existing destination, source permission preservation, temp-file cleanup on
//! failure, and error messages that identify the failing path.

use mark_recovery_usb::iso::robust_copy;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use tempfile::{Builder, TempDir};

fn temp_dir() -> TempDir {
    tempfile::tempdir().expect("create test temp dir")
}

/// Prefer disk-backed `/var/tmp` for the >2 GiB test; fall back to the
/// default temporary directory when it is unavailable.
fn scratch_dir() -> TempDir {
    let var_tmp = Path::new("/var/tmp");
    if var_tmp.is_dir() {
        Builder::new()
            .prefix("mark-copy-test-")
            .tempdir_in(var_tmp)
            .expect("create disk-backed scratch dir")
    } else {
        temp_dir()
    }
}

fn assert_no_partial_copies(dir: &Path) {
    let leftovers: Vec<String> = fs::read_dir(dir)
        .expect("read test directory")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".marktmp"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "partial copy temp files left behind: {leftovers:?}"
    );
}

#[test]
fn copies_content_and_preserves_permissions() {
    let dir = temp_dir();
    let src = dir.path().join("source.bin");
    let dst = dir.path().join("nested/destination.bin");
    let data: Vec<u8> = (0..2 * 1024 * 1024).map(|i| (i % 251) as u8).collect();

    fs::write(&src, &data).expect("write source");
    fs::set_permissions(&src, fs::Permissions::from_mode(0o640)).expect("chmod source");

    let copied = robust_copy(&src, &dst).expect("copy succeeds");

    assert_eq!(copied, data.len() as u64);
    assert_eq!(fs::read(&dst).expect("read destination"), data);
    let mode = fs::metadata(&dst)
        .expect("stat destination")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o640, "source permissions must be preserved");
    assert_no_partial_copies(dst.parent().expect("destination parent"));
}

#[test]
fn replaces_existing_destination_atomically() {
    let dir = temp_dir();
    let src = dir.path().join("source.bin");
    let dst = dir.path().join("destination.bin");
    let data = vec![0xAB_u8; 4096];

    fs::write(&src, &data).expect("write source");
    fs::write(&dst, b"stale destination contents").expect("write stale destination");

    let copied = robust_copy(&src, &dst).expect("copy over existing destination");

    assert_eq!(copied, data.len() as u64);
    assert_eq!(fs::read(&dst).expect("read destination"), data);
    assert_no_partial_copies(dir.path());
}

#[test]
fn missing_source_reports_the_path() {
    let dir = temp_dir();
    let missing = dir.path().join("does-not-exist.sfs");
    let dst = dir.path().join("destination.sfs");

    let err = robust_copy(&missing, &dst).expect_err("missing source must fail");
    let chain = format!("{err:#}");

    assert!(chain.contains("Failed to stat copy source"), "{chain}");
    assert!(chain.contains("does-not-exist.sfs"), "{chain}");
    assert!(!dst.exists(), "destination must not be created");
    assert_no_partial_copies(dir.path());
}

#[test]
fn unwritable_destination_reports_the_path() {
    // /proc is virtual and rejects file creation even for root, which makes
    // this deterministic without relying on permission checks that root
    // bypasses.
    let dir = temp_dir();
    let src = dir.path().join("source.bin");
    fs::write(&src, b"payload").expect("write source");
    let dst = Path::new("/proc/marklinux-copy-test.bin");

    let err = robust_copy(&src, dst).expect_err("unwritable destination must fail");
    let chain = format!("{err:#}");

    assert!(
        chain.contains("Failed to create temporary copy destination")
            || chain.contains("Failed to create copy destination directory"),
        "{chain}"
    );
    assert!(chain.contains("marklinux-copy-test.bin"), "{chain}");
    assert!(!dst.exists());
    assert_no_partial_copies(dir.path());
}

#[test]
fn interrupted_read_cleans_partial_destination() {
    // Reading /proc/self/mem at offset 0 fails with EIO after the temporary
    // destination has been created, exercising the cleanup guard.
    let dir = temp_dir();
    let src = Path::new("/proc/self/mem");
    let dst = dir.path().join("interrupted.bin");

    let err = robust_copy(src, &dst).expect_err("interrupted read must fail");
    let chain = format!("{err:#}");

    assert!(chain.contains("Failed to read copy source"), "{chain}");
    assert!(!dst.exists(), "destination must not be published");
    assert_no_partial_copies(dir.path());
}

#[test]
fn copies_more_than_two_gib() {
    let dir = scratch_dir();
    let src = dir.path().join("large-source.bin");
    let dst = dir.path().join("large-destination.bin");
    let len: u64 = 3 * 1024 * 1024 * 1024;

    let file = fs::File::create(&src).expect("create sparse source");
    file.set_len(len).expect("size sparse source");
    drop(file);

    let copied = robust_copy(&src, &dst).expect("copy >2 GiB file");

    assert_eq!(copied, len);
    assert_eq!(
        fs::metadata(&dst).expect("stat destination").len(),
        len,
        "destination length must match the source"
    );
    assert_no_partial_copies(dir.path());
}
