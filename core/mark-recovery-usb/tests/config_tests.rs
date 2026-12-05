//! Configuration tests for mark-recovery-usb.

use mark_recovery_usb::config::*;

#[test]
fn test_image_config_defaults() {
    let config = ImageConfig::default();
    assert_eq!(config.size_gb, 8);
    assert_eq!(config.name, "mark-recovery");
    assert_eq!(
        config.build_dir,
        std::path::PathBuf::from("build/recovery-usb")
    );
    assert_eq!(config.output_dir, std::path::PathBuf::from("dist"));
}

#[test]
fn test_partition_config_defaults() {
    let config = PartitionConfig::default();
    assert_eq!(config.efi_size_mb, 100);
    assert_eq!(config.recovery_size_gb, 4);
    assert_eq!(config.persistence_size_gb, 0);
}

#[test]
fn test_filesystem_config_defaults() {
    let config = FilesystemConfig::default();
    assert_eq!(config.efi_fs, "fat32");
    assert_eq!(config.recovery_fs, "ext4");
    assert_eq!(config.persistence_fs, "ext4");
    assert_eq!(config.efi_label, "MARK-EFI");
    assert_eq!(config.recovery_label, "MARK-RECOVERY");
    assert_eq!(config.persistence_label, "MARK-PERSISTENCE");
}

#[test]
fn test_bootloader_config_defaults() {
    let config = BootloaderConfig::default();
    assert_eq!(config.grub_efi_target, "x86_64-efi");
    assert_eq!(config.grub_bios_target, "i386-pc");
    assert_eq!(config.timeout, 10);
    assert_eq!(config.default_entry, 0);
    assert!(config.grub_efi_modules.contains(&"part_gpt".to_string()));
    assert!(config.grub_efi_modules.contains(&"fat".to_string()));
    assert!(config.grub_efi_modules.contains(&"ext2".to_string()));
}

#[test]
fn test_kernel_config_defaults() {
    let config = KernelConfig::default();
    assert_eq!(
        config.kernel_path,
        std::path::PathBuf::from("/boot/vmlinuz-linux-recovery")
    );
    assert_eq!(
        config.initramfs_path,
        std::path::PathBuf::from("/boot/initramfs-linux-recovery.img")
    );
    assert!(config.cmdline.contains("recovery=1"));
    assert!(config.debug_cmdline.contains("loglevel=7"));
}

#[test]
fn test_population_config_defaults() {
    let config = PopulationConfig::default();
    assert!(config.binaries.contains(&"lvm".to_string()));
    assert!(config.binaries.contains(&"restic".to_string()));
    assert!(config.libraries.contains(&"libc.so.6".to_string()));
    assert!(config.scripts.contains(&"setup.sh".to_string()));
    assert!(config.scripts.contains(&"rollback.sh".to_string()));
}

#[test]
fn test_validation_config_defaults() {
    let config = ValidationConfig::default();
    assert!(!config.qemu_uefi_test);
    assert!(!config.qemu_bios_test);
    assert_eq!(config.qemu_memory_mb, 2048);
    assert_eq!(config.qemu_timeout_secs, 300);
}

#[test]
fn test_output_config_defaults() {
    let config = OutputConfig::default();
    assert!(config.sha256);
    assert!(config.xz_compress);
    assert_eq!(config.xz_level, 9);
    assert_eq!(config.xz_threads, 0);
    assert!(!config.gpg_sign);
    assert!(config.gpg_key_id.is_none());
}

#[test]
fn test_full_config_serialization() {
    let config = RecoveryUsbConfig::default();
    let toml = toml::to_string_pretty(&config).unwrap();
    assert!(toml.contains("size_gb = 8"));
    assert!(toml.contains("efi_size_mb = 100"));
    assert!(toml.contains("recovery_size_gb = 4"));
}

#[test]
fn test_config_roundtrip() {
    let config = RecoveryUsbConfig::default();
    let toml = toml::to_string_pretty(&config).unwrap();
    let parsed: RecoveryUsbConfig = toml::from_str(&toml).unwrap();
    assert_eq!(config.image.size_gb, parsed.image.size_gb);
    assert_eq!(config.partition.efi_size_mb, parsed.partition.efi_size_mb);
    assert_eq!(config.filesystem.efi_fs, parsed.filesystem.efi_fs);
}
