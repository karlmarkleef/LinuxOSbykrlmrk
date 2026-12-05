//! Initramfs tests for mark-recovery-usb.
//! Regression tests for M4.13.2.12 forensic audit fixes.

use mark_recovery_usb::kernel;
use std::path::Path;
use tempfile::tempdir;

/// Test that generate_recovery_initramfs produces a valid initramfs with /init.
#[test]
fn test_generate_recovery_initramfs() {
    let temp_dir = tempdir().unwrap();
    let output_path = temp_dir.path().join("initramfs-recovery.img");

    let result = kernel::generate_recovery_initramfs(&output_path, "7.3.4-arch1-1");
    assert!(
        result.is_ok(),
        "generate_recovery_initramfs failed: {:?}",
        result.err()
    );

    assert!(output_path.exists(), "Initramfs output file should exist");

    let size = std::fs::metadata(&output_path).unwrap().len();
    assert!(
        size > 1_000,
        "Initramfs should be larger than 1000 bytes, got {}",
        size
    );
}

/// Test that validate_initramfs_contents passes for a valid initramfs.
#[test]
fn test_validate_initramfs_contents() {
    let temp_dir = tempdir().unwrap();
    let output_path = temp_dir.path().join("initramfs-recovery.img");

    kernel::generate_recovery_initramfs(&output_path, "7.3.4-arch1-1").unwrap();

    let result = kernel::validate_initramfs_contents(&output_path);
    assert!(
        result.is_ok(),
        "validate_initramfs_contents failed: {:?}",
        result.err()
    );
}

/// Test that validate_initramfs_contents fails for nonexistent file.
#[test]
fn test_validate_initramfs_contents_missing() {
    let result = kernel::validate_initramfs_contents(Path::new("/nonexistent/initramfs.img"));
    assert!(result.is_err(), "Should fail for nonexistent initramfs");
}

/// Test that validate_kernel_initramfs passes for valid files.
#[test]
fn test_validate_kernel_initramfs() {
    let temp_dir = tempdir().unwrap();
    let initramfs_path = temp_dir.path().join("initramfs.img");

    kernel::generate_recovery_initramfs(&initramfs_path, "7.3.4-arch1-1").unwrap();

    // Use the host kernel as a valid kernel file
    let kernel_path = Path::new("/boot/vmlinuz-linux");
    assert!(
        kernel_path.exists(),
        "Host kernel /boot/vmlinuz-linux should exist for this test"
    );

    let result = kernel::validate_kernel_initramfs(kernel_path, &initramfs_path);
    assert!(
        result.is_ok(),
        "validate_kernel_initramfs failed: {:?}",
        result.err()
    );
}

/// Test that extract_kernel_version parses version correctly.
#[test]
fn test_extract_kernel_version() {
    let kernel_path = Path::new("/boot/vmlinuz-linux");
    if kernel_path.exists() {
        let version = kernel::extract_kernel_version(kernel_path);
        assert!(
            version.is_ok(),
            "extract_kernel_version failed: {:?}",
            version.err()
        );
        let v = version.unwrap();
        assert!(!v.is_empty(), "Version should not be empty");
        assert!(v.contains('.'), "Version should contain dots: {}", v);
    }
}

/// Test that generate_recovery_initramfs fails gracefully on invalid kernel version string.
/// (This test just verifies the function doesn't panic; version string is not actually used
/// in the manual cpio implementation.)
#[test]
fn test_generate_recovery_initramfs_invalid_version() {
    let temp_dir = tempdir().unwrap();
    let output_path = temp_dir.path().join("initramfs.img");

    // The manual cpio implementation doesn't use kernel_version for module lookup,
    // so it should succeed regardless of version string
    let result = kernel::generate_recovery_initramfs(&output_path, "invalid-version");
    assert!(
        result.is_ok(),
        "Should succeed with any version string (manual cpio)"
    );
}
