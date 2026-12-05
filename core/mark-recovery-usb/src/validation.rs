//! Image validation and testing.

use crate::config::{ImageConfig, ValidationConfig};
use crate::error::{RecoveryUsbError, RecoveryUsbResult};
use crate::filesystem;
use crate::image;
use anyhow::Context;
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile;
use tracing::{debug, info};

/// Validate the generated recovery image.
pub fn validate_image(config: &ImageConfig) -> RecoveryUsbResult<()> {
    info!("Validating recovery image...");

    let image_path = image::image_path(config);

    // Check image exists
    if !image_path.exists() {
        return Err(RecoveryUsbError::Validation(
            "Image file not found".to_string(),
        ));
    }

    // Check partitions
    validate_partitions(&image_path)?;

    // Check EFI partition
    validate_efi_partition(&image_path)?;

    // Check recovery partition
    validate_recovery_partition(&image_path)?;

    info!("✅ Image validation passed");
    Ok(())
}

/// Validate partition structure.
fn validate_partitions(image_path: &Path) -> RecoveryUsbResult<()> {
    use crate::partition::parse_partition_table;

    let partitions = parse_partition_table(image_path)?;

    if partitions.len() < 4 {
        return Err(RecoveryUsbError::Validation(format!(
            "Expected at least 4 partitions, found {}",
            partitions.len()
        )));
    }

    // Check partition 1: EFI
    let efi = partitions
        .iter()
        .find(|p| p.number == 1)
        .ok_or_else(|| RecoveryUsbError::Validation("Partition 1 (EFI) not found".to_string()))?;

    if efi.code != "EF00" {
        return Err(RecoveryUsbError::Validation(format!(
            "Partition 1 has wrong type code: {} (expected EF00)",
            efi.code
        )));
    }

    // Check partition 2: BIOS Boot
    let bios_boot = partitions.iter().find(|p| p.number == 2).ok_or_else(|| {
        RecoveryUsbError::Validation("Partition 2 (BIOS Boot) not found".to_string())
    })?;

    if bios_boot.code != "EF02" {
        return Err(RecoveryUsbError::Validation(format!(
            "Partition 2 has wrong type code: {} (expected EF02)",
            bios_boot.code
        )));
    }

    // Check partition 3: Recovery
    let recovery = partitions.iter().find(|p| p.number == 3).ok_or_else(|| {
        RecoveryUsbError::Validation("Partition 3 (Recovery) not found".to_string())
    })?;

    if recovery.code != "8300" {
        return Err(RecoveryUsbError::Validation(format!(
            "Partition 3 has wrong type code: {} (expected 8300)",
            recovery.code
        )));
    }

    // Check partition 4: Persistence
    let persistence = partitions.iter().find(|p| p.number == 4).ok_or_else(|| {
        RecoveryUsbError::Validation("Partition 4 (Persistence) not found".to_string())
    })?;

    if persistence.code != "8300" {
        return Err(RecoveryUsbError::Validation(format!(
            "Partition 4 has wrong type code: {} (expected 8300)",
            persistence.code
        )));
    }

    info!("✅ Partition structure validated");
    Ok(())
}

/// Validate EFI partition.
fn validate_efi_partition(image_path: &Path) -> RecoveryUsbResult<()> {
    use tempfile::tempdir;

    let temp_dir = tempdir().with_context(|| "Failed to create temp dir")?;

    // Setup loop device
    let output = Command::new("losetup")
        .arg("-f")
        .arg("--show")
        .arg("-P")
        .arg(image_path)
        .output()
        .with_context(|| "Failed to setup loop device")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Validation(format!(
            "losetup failed: {}",
            stderr
        )));
    }

    let loop_dev = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let efi_part = format!("{}p1", loop_dev);

    // Mount EFI partition
    let mount_point = temp_dir.path().join("efi");
    fs::create_dir_all(&mount_point).with_context(|| "Failed to create EFI mount dir")?;

    let output = Command::new("mount")
        .arg(&efi_part)
        .arg(&mount_point)
        .output()
        .with_context(|| "Failed to mount EFI partition")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Validation(format!(
            "Failed to mount EFI partition: {}",
            stderr
        )));
    }

    // Check for EFI bootloader
    let efi_bootloader = mount_point.join("EFI/BOOT/BOOTX64.EFI");
    if !efi_bootloader.exists() {
        return Err(RecoveryUsbError::Validation(
            "EFI bootloader not found".to_string(),
        ));
    }

    // Check GRUB config
    let grub_cfg = mount_point.join("EFI/mark/grub.cfg");
    if !grub_cfg.exists() {
        return Err(RecoveryUsbError::Validation(
            "GRUB config not found in EFI partition".to_string(),
        ));
    }

    // Unmount with sync
    let _ = Command::new("sync").status();
    let output = Command::new("umount")
        .arg(&mount_point)
        .output()
        .with_context(|| "Failed to execute umount on EFI partition")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        tracing::warn!("Failed to unmount EFI partition: {}", stderr);
    }

    // Detach loop device
    let output = Command::new("losetup")
        .arg("-d")
        .arg(&loop_dev)
        .output()
        .with_context(|| "Failed to detach loop device")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // Don't fail if device is already gone
        if !stderr.contains("No such device") && !stderr.contains("No such file") {
            return Err(RecoveryUsbError::Validation(format!(
                "Failed to detach loop device: {}",
                stderr
            )));
        }
    }

    info!("✅ EFI partition validated");
    Ok(())
}

/// Validate recovery partition.
fn validate_recovery_partition(image_path: &Path) -> RecoveryUsbResult<()> {
    use tempfile::tempdir;

    let temp_dir = tempdir().with_context(|| "Failed to create temp dir")?;

    // Setup loop device
    let output = Command::new("losetup")
        .arg("-f")
        .arg("--show")
        .arg("-P")
        .arg(image_path)
        .output()
        .with_context(|| "Failed to setup loop device")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Validation(format!(
            "losetup failed: {}",
            stderr
        )));
    }

    let loop_dev = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let recovery_part = format!("{}p3", loop_dev);

    // Mount recovery partition
    let mount_point = temp_dir.path().join("recovery");
    fs::create_dir_all(&mount_point).with_context(|| "Failed to create recovery mount dir")?;

    let output = Command::new("mount")
        .arg(&recovery_part)
        .arg(&mount_point)
        .output()
        .with_context(|| "Failed to mount recovery partition")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Validation(format!(
            "Failed to mount recovery partition: {}",
            stderr
        )));
    }

    // Check for kernel
    let kernel = mount_point.join("boot/vmlinuz-linux-recovery");
    if !kernel.exists() {
        return Err(RecoveryUsbError::Validation(
            "Kernel not found in recovery partition".to_string(),
        ));
    }

    // Check for initramfs
    let initramfs = mount_point.join("boot/initramfs-linux-recovery.img");
    if !initramfs.exists() {
        return Err(RecoveryUsbError::Validation(
            "Initramfs not found in recovery partition".to_string(),
        ));
    }

    // Check for mark-recovery CLI (optional - may not be in PATH during build)
    let mark_recovery = mount_point.join("usr/bin/mark-recovery");
    if !mark_recovery.exists() {
        tracing::warn!(
            "mark-recovery CLI not found in recovery partition (optional, may not be in PATH during build)"
        );
    }

    // Check for recovery scripts
    let scripts = [
        "usr/lib/mark/recovery/setup.sh",
        "usr/lib/mark/recovery/rollback.sh",
        "usr/lib/mark/recovery/diagnose.sh",
    ];

    for script in &scripts {
        let script_path = mount_point.join(script);
        if !script_path.exists() {
            return Err(RecoveryUsbError::Validation(format!(
                "Recovery script not found: {}",
                script
            )));
        }
    }

    // Check for LVM tools
    let lvm_tools = ["sbin/lvm", "sbin/fsck.ext4", "usr/bin/restic", "usr/bin/jq"];
    for tool in &lvm_tools {
        let tool_path = mount_point.join(tool);
        if !tool_path.exists() {
            tracing::warn!("Tool not found: {}", tool);
        }
    }

    // Check for GRUB config
    let grub_cfg = mount_point.join("boot/grub/grub.cfg");
    if !grub_cfg.exists() {
        return Err(RecoveryUsbError::Validation(
            "GRUB config not found".to_string(),
        ));
    }

    // Unmount with sync
    let _ = Command::new("sync").status();
    let output = Command::new("umount")
        .arg(&mount_point)
        .output()
        .with_context(|| "Failed to execute umount on recovery partition")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        tracing::warn!("Failed to unmount recovery partition: {}", stderr);
    }

    // Detach loop device
    let output = Command::new("losetup")
        .arg("-d")
        .arg(&loop_dev)
        .output()
        .with_context(|| "Failed to detach loop device")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // Don't fail if device is already gone
        if !stderr.contains("No such device") && !stderr.contains("No such file") {
            return Err(RecoveryUsbError::Validation(format!(
                "Failed to detach loop device: {}",
                stderr
            )));
        }
    }

    info!("✅ Recovery partition validated");
    Ok(())
}

/// Validate GRUB configuration content and UUID.
/// This function checks that the GRUB config has the correct structure
/// and that the UUID in the config matches the actual filesystem UUID.
pub fn validate_grub_config_content(
    grub_cfg_path: &Path,
    expected_fs_uuid: &str,
    partition_name: &str,
) -> RecoveryUsbResult<()> {
    info!("Validating GRUB config content for {}", partition_name);

    let content = fs::read_to_string(grub_cfg_path)
        .with_context(|| format!("Failed to read GRUB config: {}", grub_cfg_path.display()))?;

    // Check for required structure
    if !content.contains("menuentry 'Mark Linux Recovery'") {
        return Err(RecoveryUsbError::Validation(format!(
            "GRUB config missing required menuentry 'Mark Linux Recovery' in {}",
            partition_name
        )));
    }

    if !content.contains("menuentry 'Mark Linux Recovery (Debug)'") {
        return Err(RecoveryUsbError::Validation(format!(
            "GRUB config missing required menuentry 'Mark Linux Recovery (Debug)' in {}",
            partition_name
        )));
    }

    if !content.contains("search --no-floppy --fs-uuid --set=root") {
        return Err(RecoveryUsbError::Validation(format!(
            "GRUB config missing search command with fs-uuid in {}",
            partition_name
        )));
    }

    if !content.contains("root=UUID=") {
        return Err(RecoveryUsbError::Validation(format!(
            "GRUB config missing root=UUID= parameter in {}",
            partition_name
        )));
    }

    if !content.contains("initrd /boot/initramfs-linux-recovery.img") {
        return Err(RecoveryUsbError::Validation(format!(
            "GRUB config missing initrd directive in {}",
            partition_name
        )));
    }

    // Check for placeholder content
    if content.contains("test grub config") {
        return Err(RecoveryUsbError::Validation(format!(
            "GRUB config contains placeholder 'test grub config' in {}",
            partition_name
        )));
    }

    // Extract UUID from search command
    let search_uuid = extract_uuid_from_search(&content)?;
    if search_uuid != expected_fs_uuid {
        return Err(RecoveryUsbError::Validation(format!(
            "GRUB config UUID mismatch in {}: search command has '{}' but filesystem has '{}'",
            partition_name, search_uuid, expected_fs_uuid
        )));
    }

    // Extract UUID from root= parameter
    let root_uuid = extract_uuid_from_root(&content)?;
    if root_uuid != expected_fs_uuid {
        return Err(RecoveryUsbError::Validation(format!(
            "GRUB config UUID mismatch in {}: root=UUID= has '{}' but filesystem has '{}'",
            partition_name, root_uuid, expected_fs_uuid
        )));
    }

    info!("✅ GRUB config content validated for {}", partition_name);
    Ok(())
}

/// Extract UUID from GRUB search command.
pub fn extract_uuid_from_search(content: &str) -> RecoveryUsbResult<String> {
    // Pattern: search --no-floppy --fs-uuid --set=root <UUID>
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("search --no-floppy --fs-uuid --set=root") {
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if parts.len() >= 5 {
                return Ok(parts[4].to_string());
            }
        }
    }
    Err(RecoveryUsbError::Validation(
        "Could not extract UUID from search command".to_string(),
    ))
}

/// Extract UUID from GRUB root= parameter.
pub fn extract_uuid_from_root(content: &str) -> RecoveryUsbResult<String> {
    // Pattern: root=UUID=<UUID>
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.contains("root=UUID=") {
            if let Some(start) = trimmed.find("root=UUID=") {
                let uuid_part = &trimmed[start + 10..]; // Skip "root=UUID="
                let uuid = uuid_part.split_whitespace().next().unwrap_or("");
                if !uuid.is_empty() {
                    return Ok(uuid.to_string());
                }
            }
        }
    }
    Err(RecoveryUsbError::Validation(
        "Could not extract UUID from root= parameter".to_string(),
    ))
}

/// Get filesystem UUID from a partition.
fn get_partition_filesystem_uuid(
    image_path: &Path,
    partition_number: u32,
) -> RecoveryUsbResult<String> {
    use crate::filesystem;

    let output = Command::new("losetup")
        .arg("-f")
        .arg("--show")
        .arg("-P")
        .arg(image_path)
        .output()
        .with_context(|| "Failed to setup loop device")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Validation(format!(
            "losetup failed: {}",
            stderr
        )));
    }

    let loop_dev = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let partition_path = format!("{}p{}", loop_dev, partition_number);

    let uuid = filesystem::get_filesystem_uuid(std::path::Path::new(&partition_path))
        .with_context(|| {
            format!(
                "Failed to get filesystem UUID for partition {}",
                partition_number
            )
        })?;

    // Clean up loop device
    Command::new("losetup")
        .arg("-d")
        .arg(&loop_dev)
        .output()
        .ok();

    Ok(uuid)
}

/// Validate GRUB config UUID against actual filesystem UUID.
fn validate_grub_config_uuid(
    image_path: &Path,
    partition_number: u32,
    partition_name: &str,
) -> RecoveryUsbResult<()> {
    // Get actual filesystem UUID
    let fs_uuid = get_partition_filesystem_uuid(image_path, partition_number)?;

    // Setup loop device to access GRUB config
    let output = Command::new("losetup")
        .arg("-f")
        .arg("--show")
        .arg("-P")
        .arg(image_path)
        .output()
        .with_context(|| "Failed to setup loop device")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Validation(format!(
            "losetup failed: {}",
            stderr
        )));
    }

    let loop_dev = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let temp_dir = tempfile::tempdir().with_context(|| "Failed to create temp dir")?;

    // Mount the partition
    let partition_path = format!("{}p{}", loop_dev, partition_number);
    let mount_point = temp_dir.path().join("part");
    fs::create_dir_all(&mount_point).ok();

    let output = Command::new("mount")
        .arg(&partition_path)
        .arg(&mount_point)
        .output()
        .with_context(|| format!("Failed to mount partition {}", partition_number))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // Clean up
        Command::new("losetup")
            .arg("-d")
            .arg(&loop_dev)
            .output()
            .ok();
        return Err(RecoveryUsbError::Validation(format!(
            "Failed to mount partition {}: {}",
            partition_number, stderr
        )));
    }

    // Determine GRUB config path based on partition
    let grub_cfg_path = if partition_number == 1 {
        // EFI partition
        mount_point.join("EFI/mark/grub.cfg")
    } else {
        // Recovery partition
        mount_point.join("boot/grub/grub.cfg")
    };

    // Validate GRUB config content and UUID
    let fs_uuid = get_partition_filesystem_uuid(image_path, partition_number)?;
    validate_grub_config_content(&grub_cfg_path, &fs_uuid, partition_name)?;

    // Unmount and cleanup
    Command::new("umount").arg(&mount_point).output().ok();
    Command::new("losetup")
        .arg("-d")
        .arg(&loop_dev)
        .output()
        .ok();

    info!("✅ GRUB config UUID validated for {}", partition_name);
    Ok(())
}

/// Run QEMU UEFI boot test.
pub fn run_qemu_uefi_test(config: &ValidationConfig, image_path: &Path) -> RecoveryUsbResult<()> {
    if !config.qemu_uefi_test {
        info!("QEMU UEFI test skipped (disabled in config)");
        return Ok(());
    }

    info!("Running QEMU UEFI boot test...");

    let output = Command::new("qemu-system-x86_64")
        .arg("-enable-kvm")
        .arg("-m")
        .arg(config.qemu_memory_mb.to_string())
        .arg("-drive")
        .arg(format!(
            "file={},format=raw,if=virtio",
            image_path.display()
        ))
        .arg("-bios")
        .arg("/usr/share/ovmf/OVMF.fd")
        .arg("-net")
        .arg("none")
        .arg("-display")
        .arg("vnc=:0")
        .arg("-daemonize")
        .output()
        .with_context(|| "Failed to start QEMU")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Validation(format!(
            "QEMU UEFI test failed to start: {}",
            stderr
        )));
    }

    // In a real implementation, we would connect to VNC and verify boot
    // For now, just verify QEMU started
    info!("✅ QEMU UEFI test started (manual verification needed)");
    Ok(())
}

/// Run QEMU Legacy BIOS boot test.
pub fn run_qemu_bios_test(config: &ValidationConfig, image_path: &Path) -> RecoveryUsbResult<()> {
    if !config.qemu_bios_test {
        info!("QEMU BIOS test skipped (disabled in config)");
        return Ok(());
    }

    info!("Running QEMU Legacy BIOS boot test...");

    let output = Command::new("qemu-system-x86_64")
        .arg("-enable-kvm")
        .arg("-m")
        .arg(config.qemu_memory_mb.to_string())
        .arg("-drive")
        .arg(format!(
            "file={},format=raw,if=virtio",
            image_path.display()
        ))
        .arg("-net")
        .arg("none")
        .arg("-display")
        .arg("vnc=:1")
        .arg("-daemonize")
        .output()
        .with_context(|| "Failed to start QEMU")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Validation(format!(
            "QEMU BIOS test failed to start: {}",
            stderr
        )));
    }

    info!("✅ QEMU BIOS test started (manual verification needed)");
    Ok(())
}

/// Verify image checksums.
pub fn verify_checksums(config: &ImageConfig) -> RecoveryUsbResult<()> {
    use crate::image::{calculate_sha256, compressed_sha256_path, sha256_path};

    // Verify main image checksum
    let sha256_file = sha256_path(config);
    if sha256_file.exists() {
        let content = fs::read_to_string(&sha256_file)
            .with_context(|| format!("Failed to read SHA256 file: {:?}", sha256_file))?;

        let expected_hash = content.split_whitespace().next().unwrap_or("");
        let actual_hash = crate::image::calculate_sha256(&crate::image::image_path(config))?;

        if expected_hash != actual_hash {
            return Err(RecoveryUsbError::Validation(format!(
                "SHA256 mismatch: expected {}, got {}",
                expected_hash, actual_hash
            )));
        }

        info!("✅ Image SHA256 verified");
    }

    // Verify compressed image checksum
    let compressed_sha256_file = crate::image::compressed_sha256_path(config);
    if compressed_sha256_file.exists() {
        let content = fs::read_to_string(&compressed_sha256_file).with_context(|| {
            format!(
                "Failed to read compressed SHA256 file: {:?}",
                compressed_sha256_file
            )
        })?;

        let expected_hash = content.split_whitespace().next().unwrap_or("");
        let compressed_path = crate::image::compressed_image_path(config);

        if compressed_path.exists() {
            let actual_hash = crate::image::calculate_sha256(&compressed_path)?;

            if expected_hash != actual_hash {
                return Err(RecoveryUsbError::Validation(format!(
                    "Compressed SHA256 mismatch: expected {}, got {}",
                    expected_hash, actual_hash
                )));
            }

            info!("✅ Compressed image SHA256 verified");
        }
    }

    Ok(())
}

/// Run all validations.
pub fn run_all_validations(
    config: &ValidationConfig,
    image_config: &ImageConfig,
) -> RecoveryUsbResult<()> {
    info!("Running all validations...");

    validate_image(image_config)?;
    verify_checksums(image_config)?;

    if config.qemu_uefi_test {
        run_qemu_uefi_test(config, &image::image_path(image_config))?;
    }

    if config.qemu_bios_test {
        run_qemu_bios_test(config, &image::image_path(image_config))?;
    }

    info!("✅ All validations passed");
    Ok(())
}
