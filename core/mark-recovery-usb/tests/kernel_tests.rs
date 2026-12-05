//! Kernel tests for mark-recovery-usb.

use mark_recovery_usb::kernel::{
    KernelArtifacts, extract_kernel_version, validate_kernel_initramfs,
};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

#[test]
fn test_kernel_artifacts_structure() {
    let artifacts = KernelArtifacts {
        kernel: Path::new("/boot/vmlinuz").to_path_buf(),
        initramfs: Some(Path::new("/boot/initramfs.img").to_path_buf()),
        memtest: Some(Path::new("/boot/memtest86+").to_path_buf()),
    };

    assert_eq!(artifacts.kernel, Path::new("/boot/vmlinuz"));
    assert_eq!(
        artifacts.initramfs.as_deref(),
        Some(Path::new("/boot/initramfs.img"))
    );
    assert!(artifacts.memtest.is_some());
}

#[test]
fn test_validate_kernel_initramfs_size_check() {
    let temp_dir = tempdir().unwrap();
    let kernel_path = temp_dir.path().join("vmlinuz");
    let initramfs_path = temp_dir.path().join("initramfs.img");

    // Create files that are too small
    fs::write(&kernel_path, b"small").unwrap();
    fs::write(&initramfs_path, b"small").unwrap();

    let result = validate_kernel_initramfs(&kernel_path, &initramfs_path);
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("too small"));
}

#[test]
fn test_validate_kernel_initramfs_missing_files() {
    let temp_dir = tempdir().unwrap();
    let kernel_path = temp_dir.path().join("vmlinuz");
    let initramfs_path = temp_dir.path().join("initramfs.img");

    let result = validate_kernel_initramfs(&kernel_path, &initramfs_path);
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("not found"));
}

#[test]
fn test_extract_kernel_version_invalid_file() {
    let temp_dir = tempdir().unwrap();
    let kernel_path = temp_dir.path().join("vmlinuz");
    fs::write(&kernel_path, b"not a kernel").unwrap();

    let result = extract_kernel_version(&kernel_path);
    // On Windows, the `file` command may not be available, causing an execution error
    // This tests that an error is returned
    assert!(result.is_err());
    let err_msg = result.unwrap_err().to_string();
    eprintln!("Error message: {}", err_msg);
    // Error could be about kernel version, file command, or command execution
    assert!(
        err_msg.contains("kernel version")
            || err_msg.contains("file command")
            || err_msg.contains("execute file")
    );
}
