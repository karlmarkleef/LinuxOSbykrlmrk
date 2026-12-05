//! Recovery filesystem tests for mark-recovery-usb.
//! Regression tests for M4.13.2.12 forensic audit fixes.

use mark_recovery_usb::config::{BootloaderConfig, FilesystemConfig, PopulationConfig};
use mark_recovery_usb::kernel;
use mark_recovery_usb::populate;
use std::path::Path;
use tempfile::tempdir;

/// Test that a recovery partition has the kernel file.
fn verify_recovery_partition_has_kernel(recovery_mount: &Path) -> Result<(), String> {
    let kernel = recovery_mount.join("boot/vmlinuz-linux");
    if !kernel.exists() {
        // Try fallback name
        let kernel_alt = recovery_mount.join("boot/vmlinuz-linux-recovery");
        if !kernel_alt.exists() {
            return Err("Kernel not found in recovery partition".to_string());
        }
    }
    Ok(())
}

/// Test that a recovery partition has the initramfs file.
fn verify_recovery_partition_has_initramfs(recovery_mount: &Path) -> Result<(), String> {
    let initramfs = recovery_mount.join("boot/initramfs-linux.img");
    if !initramfs.exists() {
        let initramfs_alt = recovery_mount.join("boot/initramfs-linux-recovery.img");
        if !initramfs_alt.exists() {
            return Err("Initramfs not found in recovery partition".to_string());
        }
    }
    Ok(())
}

/// Test that a recovery partition has GRUB config.
fn verify_recovery_partition_has_grub(recovery_mount: &Path) -> Result<(), String> {
    let grub = recovery_mount.join("boot/grub/grub.cfg");
    if !grub.exists() {
        return Err("GRUB config not found in recovery partition".to_string());
    }
    Ok(())
}

/// Test recovery partition has kernel.
#[test]
fn test_recovery_partition_has_kernel() {
    let recovery_mount = Path::new("/mnt/mark-recovery");
    // Check if mount is active (has content beyond just . and ..)
    let has_content = std::fs::read_dir(recovery_mount)
        .map(|entries| entries.count() > 2)
        .unwrap_or(false);
    if !has_content {
        eprintln!("Recovery mount not active or empty, skipping kernel check");
        return;
    }
    let result = verify_recovery_partition_has_kernel(recovery_mount);
    assert!(
        result.is_ok(),
        "Recovery kernel check failed: {}",
        result.err().unwrap()
    );
}

/// Test recovery partition has initramfs.
#[test]
fn test_recovery_partition_has_initramfs() {
    let recovery_mount = Path::new("/mnt/mark-recovery");
    let has_content = std::fs::read_dir(recovery_mount)
        .map(|entries| entries.count() > 2)
        .unwrap_or(false);
    if !has_content {
        eprintln!("Recovery mount not active or empty, skipping initramfs check");
        return;
    }
    let result = verify_recovery_partition_has_initramfs(recovery_mount);
    assert!(
        result.is_ok(),
        "Recovery initramfs check failed: {}",
        result.err().unwrap()
    );
}

/// Test recovery partition has GRUB config.
#[test]
fn test_recovery_partition_has_grub() {
    let recovery_mount = Path::new("/mnt/mark-recovery");
    let has_content = std::fs::read_dir(recovery_mount)
        .map(|entries| entries.count() > 2)
        .unwrap_or(false);
    if !has_content {
        eprintln!("Recovery mount not active or empty, skipping GRUB check");
        return;
    }
    let result = verify_recovery_partition_has_grub(recovery_mount);
    assert!(
        result.is_ok(),
        "Recovery GRUB check failed: {}",
        result.err().unwrap()
    );
}

/// Test that squashfs contains airootfs.sfs at archiso path.
#[test]
fn test_squashfs_has_airootfs() {
    let iso_path = Path::new("/tmp/Mark-Linux-0.0.3_dev-021226_11911-M4.13.2.12.iso");
    if iso_path.exists() {
        let output = std::process::Command::new("xorriso")
            .arg("-indev")
            .arg(iso_path)
            .arg("-ls")
            .arg("/marklinux/x86_64")
            .output()
            .expect("xorriso failed");

        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("airootfs.sfs"),
            "Squashfs payload airootfs.sfs not found in ISO"
        );
    } else {
        eprintln!("ISO not found, skipping squashfs check");
    }
}

/// Negative test: verify_recovery_partition_has_kernel fails for empty directory.
#[test]
fn test_recovery_partition_missing_kernel_fails() {
    let temp_dir = tempdir().unwrap();
    let result = verify_recovery_partition_has_kernel(temp_dir.path());
    assert!(result.is_err(), "Should fail for directory without kernel");
}

/// Negative test: verify_recovery_partition_has_initramfs fails for empty directory.
#[test]
fn test_recovery_partition_missing_initramfs_fails() {
    let temp_dir = tempdir().unwrap();
    let result = verify_recovery_partition_has_initramfs(temp_dir.path());
    assert!(
        result.is_err(),
        "Should fail for directory without initramfs"
    );
}

/// Negative test: verify_recovery_partition_has_grub fails for empty directory.
#[test]
fn test_recovery_partition_missing_grub_fails() {
    let temp_dir = tempdir().unwrap();
    let result = verify_recovery_partition_has_grub(temp_dir.path());
    assert!(
        result.is_err(),
        "Should fail for directory without GRUB config"
    );
}

/// Test that generate_recovery_initramfs is called during build (integration check).
/// This test verifies the function exists and is callable.
#[test]
fn test_initramfs_generation_callable() {
    let temp_dir = tempdir().unwrap();
    let output_path = temp_dir.path().join("initramfs.img");

    let result = kernel::generate_recovery_initramfs(&output_path, "7.3.4-arch1-1");
    assert!(
        result.is_ok(),
        "Initramfs generation should be callable and succeed: {:?}",
        result.err()
    );
}

/// Test that population config has essential binaries listed.
#[test]
fn test_population_config_has_essential_binaries() {
    let config = PopulationConfig::default();
    let essential = ["lvm", "fsck.ext4", "restic", "bash", "mount", "umount"];
    for bin in &essential {
        assert!(
            config.binaries.contains(&bin.to_string()),
            "Population config should include essential binary: {}",
            bin
        );
    }
}

/// Test that filesystem config has correct defaults.
#[test]
fn test_filesystem_config_defaults() {
    let config = FilesystemConfig::default();
    assert_eq!(config.recovery_fs, "ext4");
    assert_eq!(config.efi_fs, "fat32");
    assert_eq!(config.recovery_label, "MARK-RECOVERY");
    assert_eq!(config.efi_label, "MARK-EFI");
}

/// Test that bootloader config has correct targets.
#[test]
fn test_bootloader_config_defaults() {
    let config = BootloaderConfig::default();
    assert_eq!(config.grub_efi_target, "x86_64-efi");
    assert_eq!(config.grub_bios_target, "i386-pc");
    assert!(!config.grub_efi_modules.is_empty());
    assert!(!config.grub_bios_modules.is_empty());
}
