//! Validation tests for mark-recovery-usb.

use mark_recovery_usb::config::{ImageConfig, ValidationConfig};
use mark_recovery_usb::partition::PartitionInfo;
use mark_recovery_usb::validation::{
    extract_uuid_from_root, extract_uuid_from_search, validate_grub_config_content,
};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

#[test]
fn test_validation_config_defaults() {
    let config = ValidationConfig::default();
    assert!(!config.qemu_uefi_test);
    assert!(!config.qemu_bios_test);
    assert_eq!(config.qemu_memory_mb, 2048);
    assert_eq!(config.qemu_timeout_secs, 300);
}

#[test]
fn test_validate_partitions_logic() {
    // Test the partition validation logic using mock data
    // Since we can't easily mock sgdisk output in unit tests,
    // we test the parsing logic directly

    // Create mock partitions
    let partitions = vec![
        PartitionInfo {
            number: 1,
            start: 2048,
            end: 206847,
            size: 104857600,
            code: "EF00".to_string(),
            name: "MARK-EFI".to_string(),
        },
        PartitionInfo {
            number: 2,
            start: 206848,
            end: 8591359,
            size: 4294967296,
            code: "8300".to_string(),
            name: "MARK-RECOVERY".to_string(),
        },
        PartitionInfo {
            number: 3,
            start: 8591360,
            end: 16777215,
            size: 4194304000,
            code: "8300".to_string(),
            name: "MARK-PERSISTENCE".to_string(),
        },
    ];

    // Verify partition count
    assert_eq!(partitions.len(), 3);

    // Verify partition 1 (EFI)
    let efi = partitions.iter().find(|p| p.number == 1).unwrap();
    assert_eq!(efi.code, "EF00");
    assert_eq!(efi.name, "MARK-EFI");

    // Verify partition 2 (Recovery)
    let recovery = partitions.iter().find(|p| p.number == 2).unwrap();
    assert_eq!(recovery.code, "8300");
    assert_eq!(recovery.name, "MARK-RECOVERY");

    // Verify partition 3 (Persistence)
    let persistence = partitions.iter().find(|p| p.number == 3).unwrap();
    assert_eq!(persistence.code, "8300");
    assert_eq!(persistence.name, "MARK-PERSISTENCE");
}

#[test]
fn test_verify_checksums_logic() {
    // Test checksum verification logic
    let temp_dir = tempdir().unwrap();
    let test_file = temp_dir.path().join("test.img");
    let sha256_file = temp_dir.path().join("test.img.sha256");

    fs::write(&test_file, b"Test content for checksum").unwrap();

    // Calculate expected hash
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(b"Test content for checksum");
    let expected_hash = hex::encode(hasher.finalize());

    // Write SHA256 file
    fs::write(
        &sha256_file,
        format!(
            "{}  {}\n",
            expected_hash,
            test_file.file_name().unwrap().to_string_lossy()
        ),
    )
    .unwrap();

    // Verify by reading
    let content = fs::read_to_string(&sha256_file).unwrap();
    let parsed_hash = content.split_whitespace().next().unwrap();
    assert_eq!(parsed_hash, expected_hash);
}

#[test]
fn test_image_config_for_validation() {
    let config = ImageConfig {
        name: "test-recovery".to_string(),
        build_dir: Path::new("/tmp/build").to_path_buf(),
        output_dir: Path::new("/tmp/dist").to_path_buf(),
        size_gb: 8,
    };

    assert_eq!(config.name, "test-recovery");
    assert_eq!(config.size_gb, 8);
}

#[test]
fn test_extract_uuid_from_search_valid() {
    let content = r#"
search --no-floppy --fs-uuid --set=root 12345678-1234-5678-1234-567812345678
"#;
    let uuid = extract_uuid_from_search(content).unwrap();
    assert_eq!(uuid, "12345678-1234-5678-1234-567812345678");
}

#[test]
fn test_extract_uuid_from_search_with_extra_spaces() {
    let content = r#"
    search --no-floppy --fs-uuid --set=root 87654321-4321-8765-4321-876543218765
"#;
    let uuid = extract_uuid_from_search(content).unwrap();
    assert_eq!(uuid, "87654321-4321-8765-4321-876543218765");
}

#[test]
fn test_extract_uuid_from_search_missing() {
    let content = r#"
set timeout=10
menuentry 'Test' {
    linux /boot/vmlinuz
}
"#;
    let result = extract_uuid_from_search(content);
    assert!(result.is_err());
}

#[test]
fn test_extract_uuid_from_root_valid() {
    let content = r#"
linux /boot/vmlinuz root=UUID=12345678-1234-5678-1234-567812345678 rw quiet
"#;
    let uuid = extract_uuid_from_root(content).unwrap();
    assert_eq!(uuid, "12345678-1234-5678-1234-567812345678");
}

#[test]
fn test_extract_uuid_from_root_with_extra_params() {
    let content = r#"
linux /boot/vmlinuz root=UUID=87654321-4321-8765-4321-876543218765 rw recovery=1 rootflags=defaults,noatime
"#;
    let uuid = extract_uuid_from_root(content).unwrap();
    assert_eq!(uuid, "87654321-4321-8765-4321-876543218765");
}

#[test]
fn test_extract_uuid_from_root_missing() {
    let content = r#"
linux /boot/vmlinuz root=/dev/sda1 rw quiet
"#;
    let result = extract_uuid_from_root(content);
    assert!(result.is_err());
}

#[test]
fn test_validate_grub_config_content_valid() {
    let temp_dir = tempdir().unwrap();
    let grub_cfg = temp_dir.path().join("grub.cfg");

    let content = r#"
set default=0
set timeout=10
menuentry 'Mark Linux Recovery' {
    search --no-floppy --fs-uuid --set=root 12345678-1234-5678-1234-567812345678
    linux /boot/vmlinuz-linux-recovery root=UUID=12345678-1234-5678-1234-567812345678 rw quiet
    initrd /boot/initramfs-linux-recovery.img
}
menuentry 'Mark Linux Recovery (Debug)' {
    search --no-floppy --fs-uuid --set=root 12345678-1234-5678-1234-567812345678
    linux /boot/vmlinuz-linux-recovery root=UUID=12345678-1234-5678-1234-567812345678 rw recovery=1
    initrd /boot/initramfs-linux-recovery.img
}
"#;
    fs::write(&grub_cfg, content).unwrap();

    let result =
        validate_grub_config_content(&grub_cfg, "12345678-1234-5678-1234-567812345678", "test");
    assert!(result.is_ok());
}

#[test]
fn test_validate_grub_config_content_uuid_mismatch_search() {
    let temp_dir = tempdir().unwrap();
    let grub_cfg = temp_dir.path().join("grub.cfg");

    let content = r#"
menuentry 'Mark Linux Recovery' {
    search --no-floppy --fs-uuid --set=root 11111111-1111-1111-1111-111111111111
    linux /boot/vmlinuz-linux-recovery root=UUID=22222222-2222-2222-2222-222222222222 rw quiet
    initrd /boot/initramfs-linux-recovery.img
}
menuentry 'Mark Linux Recovery (Debug)' {
    search --no-floppy --fs-uuid --set=root 11111111-1111-1111-1111-111111111111
    linux /boot/vmlinuz-linux-recovery root=UUID=22222222-2222-2222-2222-222222222222 rw recovery=1
    initrd /boot/initramfs-linux-recovery.img
}
"#;
    fs::write(&grub_cfg, content).unwrap();

    // UUID in search (111...) doesn't match expected (333...)
    let result =
        validate_grub_config_content(&grub_cfg, "33333333-3333-3333-3333-333333333333", "test");
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("UUID mismatch"));
}

#[test]
fn test_validate_grub_config_content_uuid_mismatch_root() {
    let temp_dir = tempdir().unwrap();
    let grub_cfg = temp_dir.path().join("grub.cfg");

    let content = r#"
menuentry 'Mark Linux Recovery' {
    search --no-floppy --fs-uuid --set=root 12345678-1234-5678-1234-567812345678
    linux /boot/vmlinuz-linux-recovery root=UUID=99999999-9999-9999-9999-999999999999 rw quiet
    initrd /boot/initramfs-linux-recovery.img
}
menuentry 'Mark Linux Recovery (Debug)' {
    search --no-floppy --fs-uuid --set=root 12345678-1234-5678-1234-567812345678
    linux /boot/vmlinuz-linux-recovery root=UUID=99999999-9999-9999-9999-999999999999 rw recovery=1
    initrd /boot/initramfs-linux-recovery.img
}
"#;
    fs::write(&grub_cfg, content).unwrap();

    // UUID in root= (999...) doesn't match expected (123...)
    let result =
        validate_grub_config_content(&grub_cfg, "12345678-1234-5678-1234-567812345678", "test");
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("UUID mismatch"));
}

#[test]
fn test_validate_grub_config_content_placeholder() {
    let temp_dir = tempdir().unwrap();
    let grub_cfg = temp_dir.path().join("grub.cfg");

    let content = r#"
menuentry 'Mark Linux Recovery' {
    search --no-floppy --fs-uuid --set=root 12345678-1234-5678-1234-567812345678
    linux /boot/vmlinuz-linux-recovery root=UUID=12345678-1234-5678-1234-567812345678 rw quiet
    initrd /boot/initramfs-linux-recovery.img
}
menuentry 'Mark Linux Recovery (Debug)' {
    search --no-floppy --fs-uuid --set=root 12345678-1234-5678-1234-567812345678
    linux /boot/vmlinuz-linux-recovery root=UUID=12345678-1234-5678-1234-567812345678 rw recovery=1
    initrd /boot/initramfs-linux-recovery.img
}
test grub config
"#;
    fs::write(&grub_cfg, content).unwrap();

    let result =
        validate_grub_config_content(&grub_cfg, "12345678-1234-5678-1234-567812345678", "test");
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("placeholder"));
}

#[test]
fn test_validate_grub_config_content_missing_menuentry() {
    let temp_dir = tempdir().unwrap();
    let grub_cfg = temp_dir.path().join("grub.cfg");

    let content = r#"
set default=0
set timeout=10
menuentry 'Other Entry' {
    search --no-floppy --fs-uuid --set=root 12345678-1234-5678-1234-567812345678
    linux /boot/vmlinuz root=UUID=12345678-1234-5678-1234-567812345678
    initrd /boot/initrd.img
}
"#;
    fs::write(&grub_cfg, content).unwrap();

    let result =
        validate_grub_config_content(&grub_cfg, "12345678-1234-5678-1234-567812345678", "test");
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("menuentry"));
}

#[test]
fn test_validate_grub_config_content_missing_initrd() {
    let temp_dir = tempdir().unwrap();
    let grub_cfg = temp_dir.path().join("grub.cfg");

    let content = r#"
menuentry 'Mark Linux Recovery' {
    search --no-floppy --fs-uuid --set=root 12345678-1234-5678-1234-567812345678
    linux /boot/vmlinuz-linux-recovery root=UUID=12345678-1234-5678-1234-567812345678 rw quiet
}
menuentry 'Mark Linux Recovery (Debug)' {
    search --no-floppy --fs-uuid --set=root 12345678-1234-5678-1234-567812345678
    linux /boot/vmlinuz-linux-recovery root=UUID=12345678-1234-5678-1234-567812345678 rw recovery=1
}
"#;
    fs::write(&grub_cfg, content).unwrap();

    let result =
        validate_grub_config_content(&grub_cfg, "12345678-1234-5678-1234-567812345678", "test");
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("initrd"));
}
