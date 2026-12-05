//! Bootloader tests for mark-recovery-usb.

use mark_recovery_usb::bootloader::generate_grub_config;
use mark_recovery_usb::config::{BootloaderConfig, KernelConfig};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

#[test]
fn test_generate_grub_config() {
    let temp_dir = tempdir().unwrap();
    let output_path = temp_dir.path().join("grub.cfg");

    let kernel_config = KernelConfig::default();
    let recovery_uuid = "test-uuid-1234-5678";

    generate_grub_config(&output_path, recovery_uuid, &kernel_config).unwrap();

    assert!(output_path.exists());

    let content = fs::read_to_string(&output_path).unwrap();
    assert!(content.contains("Mark Linux Recovery"));
    assert!(content.contains("Mark Linux Recovery (Debug)"));
    assert!(content.contains("Mark Linux Recovery (Memtest86+)"));
    assert!(content.contains("UEFI Firmware Settings"));
    assert!(content.contains("test-uuid-1234-5678"));
    assert!(content.contains("vmlinuz-linux-recovery"));
    assert!(content.contains("initramfs-linux-recovery.img"));
    assert!(content.contains("memtest86+"));
    assert!(content.contains("fwsetup"));
}

#[test]
fn test_grub_config_contains_required_modules() {
    let temp_dir = tempdir().unwrap();
    let output_path = temp_dir.path().join("grub.cfg");

    let kernel_config = KernelConfig::default();
    let recovery_uuid = "test-uuid";

    generate_grub_config(&output_path, recovery_uuid, &kernel_config).unwrap();

    let content = fs::read_to_string(&output_path).unwrap();
    assert!(content.contains("insmod gzio"));
    assert!(content.contains("insmod part_gpt"));
    assert!(content.contains("insmod fat"));
    assert!(content.contains("insmod ext2"));
    assert!(content.contains("insmod png"));
    assert!(content.contains("insmod gfxterm"));
    assert!(content.contains("insmod font"));
    assert!(content.contains("loadfont /boot/grub/fonts/unicode.pf2"));
    assert!(content.contains("terminal_output gfxterm"));
}

#[test]
fn test_grub_config_timeout_and_default() {
    let temp_dir = tempdir().unwrap();
    let output_path = temp_dir.path().join("grub.cfg");

    let kernel_config = KernelConfig::default();
    let recovery_uuid = "test-uuid";

    generate_grub_config(&output_path, recovery_uuid, &kernel_config).unwrap();

    let content = fs::read_to_string(&output_path).unwrap();
    assert!(content.contains("set default=0"));
    assert!(content.contains("set timeout=10"));
}

#[test]
fn test_bootloader_config_defaults() {
    let config = BootloaderConfig::default();
    assert_eq!(config.grub_efi_target, "x86_64-efi");
    assert_eq!(config.grub_bios_target, "i386-pc");
    assert_eq!(config.timeout, 10);
    assert_eq!(config.default_entry, 0);
    assert!(!config.grub_efi_modules.is_empty());
    assert!(!config.grub_bios_modules.is_empty());
}

#[test]
fn test_kernel_config_defaults() {
    let config = KernelConfig::default();
    assert!(config.cmdline.contains("recovery=1"));
    assert!(config.cmdline.contains("root=UUID=RECOVERY_UUID"));
    assert!(config.debug_cmdline.contains("loglevel=7"));
    assert!(config.debug_cmdline.contains("debug"));
}
