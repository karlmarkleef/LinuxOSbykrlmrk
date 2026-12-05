//! Filesystem formatting and management.

use crate::config::FilesystemConfig;
use crate::error::{RecoveryUsbError, RecoveryUsbResult};
use anyhow::Context;
use std::io::Write;
use std::process::Command;
use tracing::{debug, info};

/// Format a partition with the specified filesystem.
pub fn format_partition(
    device: &std::path::Path,
    fs_type: &str,
    label: &str,
) -> RecoveryUsbResult<()> {
    info!(
        "Formatting {} as {} with label '{}'...",
        device.display(),
        fs_type,
        label
    );

    match fs_type {
        "fat32" | "vfat" | "fat" => format_fat32(device, label),
        "ext4" => format_ext4(device, label),
        "ext3" => format_ext3(device, label),
        "ext2" => format_ext2(device, label),
        "xfs" => format_xfs(device, label),
        "btrfs" => format_btrfs(device, label),
        _ => Err(RecoveryUsbError::Filesystem(format!(
            "Unsupported filesystem: {}",
            fs_type
        ))),
    }
}

/// Format as FAT32.
fn format_fat32(device: &std::path::Path, label: &str) -> RecoveryUsbResult<()> {
    let output = Command::new("mkfs.fat")
        .arg("-F32")
        .arg("-n")
        .arg(label)
        .arg(device)
        .output()
        .with_context(|| format!("Failed to execute mkfs.fat on {}", device.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Filesystem(format!(
            "mkfs.fat failed: {}",
            stderr
        )));
    }

    info!(
        "✅ Formatted {} as FAT32 with label '{}'",
        device.display(),
        label
    );
    Ok(())
}

/// Format as ext4.
fn format_ext4(device: &std::path::Path, label: &str) -> RecoveryUsbResult<()> {
    let output = Command::new("mkfs.ext4")
        .arg("-L")
        .arg(label)
        .arg("-F") // Force
        .arg(device)
        .output()
        .with_context(|| format!("Failed to execute mkfs.ext4 on {}", device.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Filesystem(format!(
            "mkfs.ext4 failed: {}",
            stderr
        )));
    }

    info!(
        "✅ Formatted {} as ext4 with label '{}'",
        device.display(),
        label
    );
    Ok(())
}

/// Format as ext3.
fn format_ext3(device: &std::path::Path, label: &str) -> RecoveryUsbResult<()> {
    let output = Command::new("mkfs.ext3")
        .arg("-L")
        .arg(label)
        .arg("-F")
        .arg(device)
        .output()
        .with_context(|| format!("Failed to execute mkfs.ext3 on {}", device.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Filesystem(format!(
            "mkfs.ext3 failed: {}",
            stderr
        )));
    }

    info!(
        "✅ Formatted {} as ext3 with label '{}'",
        device.display(),
        label
    );
    Ok(())
}

/// Format as ext2.
fn format_ext2(device: &std::path::Path, label: &str) -> RecoveryUsbResult<()> {
    let output = Command::new("mkfs.ext2")
        .arg("-L")
        .arg(label)
        .arg("-F")
        .arg(device)
        .output()
        .with_context(|| format!("Failed to execute mkfs.ext2 on {}", device.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Filesystem(format!(
            "mkfs.ext2 failed: {}",
            stderr
        )));
    }

    info!(
        "✅ Formatted {} as ext2 with label '{}'",
        device.display(),
        label
    );
    Ok(())
}

/// Format as XFS.
fn format_xfs(device: &std::path::Path, label: &str) -> RecoveryUsbResult<()> {
    let output = Command::new("mkfs.xfs")
        .arg("-L")
        .arg(label)
        .arg("-f") // Force
        .arg(device)
        .output()
        .with_context(|| format!("Failed to execute mkfs.xfs on {}", device.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Filesystem(format!(
            "mkfs.xfs failed: {}",
            stderr
        )));
    }

    info!(
        "✅ Formatted {} as XFS with label '{}'",
        device.display(),
        label
    );
    Ok(())
}

/// Format as Btrfs.
fn format_btrfs(device: &std::path::Path, label: &str) -> RecoveryUsbResult<()> {
    let output = Command::new("mkfs.btrfs")
        .arg("-L")
        .arg(label)
        .arg("-f") // Force
        .arg(device)
        .output()
        .with_context(|| format!("Failed to execute mkfs.btrfs on {}", device.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Filesystem(format!(
            "mkfs.btrfs failed: {}",
            stderr
        )));
    }

    info!(
        "✅ Formatted {} as Btrfs with label '{}'",
        device.display(),
        label
    );
    Ok(())
}

/// Format all partitions according to config.
pub fn format_all_partitions(
    loop_dev: &std::path::Path,
    config: &crate::config::FilesystemConfig,
) -> RecoveryUsbResult<()> {
    let efi_part = format_partition_path(loop_dev, 1);
    let recovery_part = format_partition_path(loop_dev, 3);
    let persistence_part = format_partition_path(loop_dev, 4);

    // Format EFI partition (partition 1)
    format_partition(&efi_part, &config.efi_fs, &config.efi_label)?;

    // Format Recovery partition (partition 3)
    format_partition(&recovery_part, &config.recovery_fs, &config.recovery_label)?;

    // Format Persistence partition (partition 4) - only if it exists
    if let Err(e) = format_partition(
        &persistence_part,
        &config.persistence_fs,
        &config.persistence_label,
    ) {
        tracing::warn!("Failed to format persistence partition: {}", e);
    }

    info!("✅ All partitions formatted");
    Ok(())
}

/// Get partition device path for a loop device (public for testing).
pub fn format_partition_path(loop_dev: &std::path::Path, partition: u32) -> std::path::PathBuf {
    let loop_str = loop_dev.to_string_lossy();
    if loop_str.contains("loop") {
        format!("{}p{}", loop_str, partition).into()
    } else {
        format!("{}{}", loop_str, partition).into()
    }
}

/// Get filesystem UUID.
pub fn get_filesystem_uuid(device: &std::path::Path) -> RecoveryUsbResult<String> {
    use std::process::Command;

    let output = Command::new("blkid")
        .arg("-s")
        .arg("UUID")
        .arg("-o")
        .arg("value")
        .arg(device)
        .output()
        .with_context(|| format!("Failed to execute blkid on {}", device.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Filesystem(format!(
            "blkid failed: {}",
            stderr
        )));
    }

    let uuid = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if uuid.is_empty() {
        return Err(RecoveryUsbError::Filesystem("UUID not found".to_string()));
    }

    Ok(uuid)
}

/// Get filesystem label.
pub fn get_filesystem_label(device: &std::path::Path) -> RecoveryUsbResult<String> {
    use std::process::Command;

    let output = Command::new("blkid")
        .arg("-s")
        .arg("LABEL")
        .arg("-o")
        .arg("value")
        .arg(device)
        .output()
        .with_context(|| format!("Failed to execute blkid on {}", device.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Filesystem(format!(
            "blkid failed: {}",
            stderr
        )));
    }

    let label = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(label)
}

/// Get filesystem type.
pub fn get_filesystem_type(device: &std::path::Path) -> RecoveryUsbResult<String> {
    use std::process::Command;

    let output = Command::new("blkid")
        .arg("-s")
        .arg("TYPE")
        .arg("-o")
        .arg("value")
        .arg(device)
        .output()
        .with_context(|| format!("Failed to execute blkid on {}", device.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Filesystem(format!(
            "blkid failed: {}",
            stderr
        )));
    }

    let fs_type = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(fs_type)
}

/// Check if filesystem is clean.
pub fn check_filesystem_clean(device: &std::path::Path) -> RecoveryUsbResult<bool> {
    use std::process::Command;

    let output = Command::new("fsck.ext4")
        .arg("-n")
        .arg(device)
        .output()
        .with_context(|| format!("Failed to execute fsck.ext4 on {}", device.display()))?;

    // Exit code 0 = clean, 1 = errors corrected, 2 = errors not corrected, 4 = interrupted, 8 = error
    Ok(output.status.success())
}

/// Run fsck on a filesystem.
pub fn fsck_filesystem(
    device: &std::path::Path,
    fs_type: &str,
    repair: bool,
) -> RecoveryUsbResult<()> {
    let (cmd, args) = match fs_type {
        "ext4" | "ext3" | "ext2" => {
            let mut args = vec!["-f"]; // Force check
            if repair {
                args.push("-y"); // Auto-repair
            } else {
                args.push("-n"); // No modify
            }
            ("fsck.ext4", args)
        }
        "fat32" | "vfat" | "fat" => {
            let mut args = vec![];
            if repair {
                args.push("-a"); // Auto-repair
            } else {
                args.push("-n"); // No modify
            }
            ("fsck.fat", args)
        }
        _ => {
            return Err(RecoveryUsbError::Filesystem(format!(
                "Unsupported fsck for {}",
                fs_type
            )));
        }
    };

    let output = Command::new(cmd)
        .args(&args)
        .output()
        .with_context(|| format!("Failed to execute fsck on {:?}", fs_type))?;

    if !output.status.success() && !repair {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Filesystem(format!(
            "fsck failed: {}",
            stderr
        )));
    }

    Ok(())
}

/// Resize filesystem.
pub fn resize_filesystem(device: &std::path::Path, fs_type: &str) -> RecoveryUsbResult<()> {
    let (cmd, args) = match fs_type {
        "ext4" | "ext3" | "ext2" => ("resize2fs", vec![device.to_string_lossy().to_string()]),
        "xfs" => ("xfs_growfs", vec![device.to_string_lossy().to_string()]),
        "btrfs" => (
            "btrfs",
            vec![
                "filesystem".to_string(),
                "resize".to_string(),
                "max".to_string(),
                "/mnt".to_string(),
            ],
        ),
        _ => {
            return Err(RecoveryUsbError::Filesystem(format!(
                "Unsupported resize for {}",
                fs_type
            )));
        }
    };

    let output = Command::new(cmd)
        .args(&args)
        .output()
        .with_context(|| format!("Failed to execute resize on {:?}", fs_type))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Filesystem(format!(
            "resize failed: {}",
            stderr
        )));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::MetadataExt;
    use tempfile::tempdir;

    /// Test that get_filesystem_uuid returns valid UUID for ext4 filesystem
    #[test]
    fn test_get_filesystem_uuid_valid() {
        let temp_dir = tempdir().unwrap();
        let test_file = temp_dir.path().join("test.img");

        // Create a 100MB sparse file
        let output = std::process::Command::new("dd")
            .arg("if=/dev/zero")
            .arg(&format!("of={}", test_file.display()))
            .arg("bs=1M")
            .arg("count=100")
            .output()
            .expect("dd failed");
        assert!(output.status.success());

        // Create loop device
        let output = std::process::Command::new("losetup")
            .arg("-f")
            .arg("--show")
            .arg(&test_file)
            .output()
            .expect("losetup failed");
        assert!(output.status.success());
        let loop_dev = String::from_utf8_lossy(&output.stdout).trim().to_string();

        // Format as ext4
        let output = std::process::Command::new("mkfs.ext4")
            .arg("-L")
            .arg("TEST")
            .arg("-F")
            .arg(&loop_dev)
            .output()
            .expect("mkfs.ext4 failed");
        assert!(output.status.success());

        // Get filesystem UUID
        let uuid = get_filesystem_uuid(std::path::Path::new(&loop_dev));
        assert!(uuid.is_ok(), "get_filesystem_uuid failed: {:?}", uuid.err());
        let uuid_str = uuid.unwrap();
        assert!(!uuid_str.is_empty(), "UUID should not be empty");
        assert_eq!(
            uuid_str.len(),
            36,
            "UUID should be 36 characters (standard UUID format)"
        );
        assert!(uuid_str.contains('-'), "UUID should contain hyphens");

        // Cleanup
        std::process::Command::new("losetup")
            .arg("-d")
            .arg(&loop_dev)
            .output()
            .ok();
    }

    /// Test that get_filesystem_uuid fails for non-existent device
    #[test]
    fn test_get_filesystem_uuid_missing() {
        let result = get_filesystem_uuid(std::path::Path::new("/dev/nonexistent_device_12345"));
        assert!(result.is_err(), "Should fail for non-existent device");
    }

    /// Test that get_filesystem_uuid fails for unformatted device
    #[test]
    fn test_get_filesystem_uuid_unformatted() {
        let temp_dir = tempdir().unwrap();
        let test_file = temp_dir.path().join("unformatted.img");

        // Create a 10MB sparse file
        let output = std::process::Command::new("dd")
            .arg("if=/dev/zero")
            .arg(&format!("of={}", test_file.display()))
            .arg("bs=1M")
            .arg("count=10")
            .output()
            .expect("dd failed");
        assert!(output.status.success());

        // Create loop device (no formatting)
        let output = std::process::Command::new("losetup")
            .arg("-f")
            .arg("--show")
            .arg(&test_file)
            .output()
            .expect("losetup failed");
        assert!(output.status.success());
        let loop_dev = String::from_utf8_lossy(&output.stdout).trim().to_string();

        // Get filesystem UUID should fail for unformatted device
        let result = get_filesystem_uuid(std::path::Path::new(&loop_dev));
        assert!(result.is_err(), "Should fail for unformatted device");

        // Cleanup
        std::process::Command::new("losetup")
            .arg("-d")
            .arg(&loop_dev)
            .output()
            .ok();
    }

    /// Test that filesystem UUID differs from partition UUID
    #[test]
    fn test_filesystem_uuid_vs_partition_uuid() {
        let temp_dir = tempdir().unwrap();
        let test_file = temp_dir.path().join("test2.img");

        // Create a 100MB sparse file
        let output = std::process::Command::new("dd")
            .arg("if=/dev/zero")
            .arg(&format!("of={}", test_file.display()))
            .arg("bs=1M")
            .arg("count=100")
            .output()
            .expect("dd failed");
        assert!(output.status.success());

        // Create GPT partition table with sfdisk
        let mut output = std::process::Command::new("sfdisk")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .arg(&test_file)
            .spawn()
            .expect("Failed to spawn sfdisk");

        let script = "label: gpt\nunit: sectors\n1: size=+100M, type=0FC63DAF-8483-4772-8E79-3D69D8477DE4, name=\"TEST\"\n";
        {
            let mut stdin = output.stdin.take().expect("Failed to take sfdisk stdin");
            std::io::Write::write_all(&mut stdin, script.as_bytes())
                .expect("Failed to write sfdisk script");
        }
        let output = output
            .wait_with_output()
            .expect("Failed to wait for sfdisk");
        assert!(
            output.status.success(),
            "sfdisk failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        // Tell kernel to re-read partition table
        let _ = std::process::Command::new("partprobe")
            .arg(&test_file)
            .output();

        // Create loop device with partition scanning
        let output = std::process::Command::new("losetup")
            .arg("-f")
            .arg("--show")
            .arg("-P")
            .arg(&test_file)
            .output()
            .expect("losetup -P failed");
        assert!(output.status.success());
        let loop_dev = String::from_utf8_lossy(&output.stdout).trim().to_string();

        let partition_path = format!("{}p1", loop_dev);

        // Format partition as ext4
        let output = std::process::Command::new("mkfs.ext4")
            .arg("-L")
            .arg("TEST")
            .arg("-F")
            .arg(&partition_path)
            .output()
            .expect("mkfs.ext4 failed");
        assert!(output.status.success());

        // Get filesystem UUID
        let fs_uuid = get_filesystem_uuid(std::path::Path::new(&partition_path));
        assert!(fs_uuid.is_ok());
        let fs_uuid_str = fs_uuid.unwrap();

        // Get partition UUID (GPT GUID) from sfdisk -d output
        let part_uuid_output = std::process::Command::new("sfdisk")
            .arg("-d")
            .arg(&test_file)
            .output()
            .expect("sfdisk -d failed");
        assert!(part_uuid_output.status.success());
        let part_stdout = String::from_utf8_lossy(&part_uuid_output.stdout);
        let mut part_uuid = String::new();
        for line in part_stdout.lines() {
            for part in line.split(',') {
                let part = part.trim();
                if part.starts_with("uuid=") {
                    part_uuid = part[5..].to_string();
                    break;
                }
            }
            if !part_uuid.is_empty() {
                break;
            }
        }

        // They should be different
        assert_ne!(
            fs_uuid_str, part_uuid,
            "Filesystem UUID should differ from partition GUID"
        );
        assert!(!fs_uuid_str.is_empty());
        assert!(!part_uuid.is_empty());

        // Cleanup
        std::process::Command::new("losetup")
            .arg("-d")
            .arg(&loop_dev)
            .output()
            .ok();
    }
}
