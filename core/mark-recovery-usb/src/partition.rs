//! GPT partition management.
//! Uses sfdisk (from util-linux) instead of sgdisk (gptfdisk) because
//! sgdisk from Arch Linux is not binary-compatible with Debian's glibc.

use crate::config::PartitionConfig;
use crate::error::{RecoveryUsbError, RecoveryUsbResult};
use anyhow::Context;
use serde::Deserialize;
use std::io::Write;
use std::process::Command;
use tracing::{debug, info};

/// Create GPT partition table on the image.
pub fn create_partition_table(
    image_path: &std::path::Path,
    config: &crate::config::PartitionConfig,
) -> RecoveryUsbResult<()> {
    info!("Creating GPT partition table on: {}", image_path.display());

    // Build sfdisk script for GPT partition layout
    // Partition type GUIDs:
    //   EFI System:     C12A7328-F81F-11D2-BA4B-00A0C93EC93B
    //   BIOS Boot:      21686148-6449-6E6F-744E-656564454649
    //   Linux filesystem: 0FC63DAF-8483-4772-8E79-3D69D8477DE4
    let mut script = String::from("label: gpt\nunit: sectors\n\n");

    // Partition 1: EFI System Partition
    script.push_str(&format!(
        "1: size=+{}M, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B, name=\"MARK-EFI\"\n",
        config.efi_size_mb
    ));

    // Partition 2: BIOS Boot Partition
    script.push_str(&format!(
        "2: size=+{}M, type=21686148-6449-6E6F-744E-656564454649, name=\"MARK-BIOS-BOOT\"\n",
        config.bios_boot_size_mb
    ));

    // Partition 3: Recovery Data
    script.push_str(&format!(
        "3: size=+{}G, type=0FC63DAF-8483-4772-8E79-3D69D8477DE4, name=\"MARK-RECOVERY\"\n",
        config.recovery_size_gb
    ));

    // Partition 4: Persistence (optional)
    if config.persistence_size_gb > 0 {
        script.push_str(&format!(
            "4: size=+{}G, type=0FC63DAF-8483-4772-8E79-3D69D8477DE4, name=\"MARK-PERSISTENCE\"\n",
            config.persistence_size_gb
        ));
    }

    let mut child = Command::new("sfdisk")
        .arg(image_path)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .with_context(|| "Failed to spawn sfdisk")?;

    // Write the partition script to sfdisk's stdin
    {
        let mut stdin = child.stdin.take().ok_or_else(|| {
            RecoveryUsbError::Partition("Failed to take sfdisk stdin".to_string())
        })?;
        stdin.write_all(script.as_bytes())?;
    }

    let output = child
        .wait_with_output()
        .with_context(|| "Failed to wait for sfdisk")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Partition(format!(
            "sfdisk failed: {}",
            stderr
        )));
    }

    // Tell the kernel to re-read the partition table
    let output = Command::new("partprobe")
        .arg(image_path)
        .output()
        .with_context(|| "Failed to execute partprobe")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Partition(format!(
            "partprobe failed: {}",
            stderr
        )));
    }

    debug!(
        "sfdisk output:\n{}",
        String::from_utf8_lossy(&output.stdout)
    );

    info!("✅ GPT partitions created");
    Ok(())
}

/// Get partition information from image.
#[derive(Debug, Clone)]
pub struct PartitionInfo {
    pub number: u32,
    pub start: u64,
    pub end: u64,
    pub size: u64,
    pub code: String,
    pub name: String,
}

/// Parse partition table from sfdisk JSON output.
pub fn parse_partition_table(
    image_path: &std::path::Path,
) -> RecoveryUsbResult<Vec<PartitionInfo>> {
    let output = Command::new("sfdisk")
        .arg("-J")
        .arg(image_path)
        .output()
        .with_context(|| "Failed to execute sfdisk -J")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Partition(format!(
            "sfdisk -J failed: {}",
            stderr
        )));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let data: SfdiskJson =
        serde_json::from_str(&stdout).with_context(|| "Failed to parse sfdisk -J JSON output")?;

    let mut partitions = Vec::new();
    for part in data.partition_table.partitions {
        partitions.push(PartitionInfo {
            number: part
                .node
                .split('p')
                .last()
                .unwrap_or("0")
                .parse::<u32>()
                .unwrap_or(0),
            start: part.start,
            end: part.end,
            size: part.size,
            code: part.type_,
            name: part.name,
        });
    }

    Ok(partitions)
}

/// Parse size string (public for testing).
pub fn parse_size_string(size_str: &str) -> u64 {
    // Parse strings like "100.0 MiB", "4.0 GiB", etc.
    let parts: Vec<&str> = size_str.split_whitespace().collect();
    if parts.len() != 2 {
        return 0;
    }

    let value: f64 = parts[0].parse().unwrap_or(0.0);
    let unit = parts[1];

    let multiplier = match unit {
        "KiB" => 1024u64,
        "MiB" => 1024u64 * 1024,
        "GiB" => 1024u64 * 1024 * 1024,
        "TiB" => 1024u64 * 1024 * 1024 * 1024,
        _ => 1u64,
    };

    (value * multiplier as f64) as u64
}

/// Get partition UUID.
pub fn get_partition_uuid(
    image_path: &std::path::Path,
    partition_number: u32,
) -> RecoveryUsbResult<String> {
    let output = Command::new("sfdisk")
        .arg("-d")
        .arg(image_path)
        .output()
        .with_context(|| "Failed to execute sfdisk -d")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Partition(format!(
            "sfdisk -d failed: {}",
            stderr
        )));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);

    // sfdisk -d output format:
    // label: gpt
    // label-id: ...
    // unit: sectors
    //
    // 1: start=2048, size=+..., type=C12A7328-..., uuid=..., name="MARK-EFI"
    for line in stdout.lines() {
        if line.starts_with(&format!("{}:", partition_number)) {
            // Find uuid= field
            for part in line.split(',') {
                let part = part.trim();
                if part.starts_with("uuid=") {
                    return Ok(part[5..].to_string());
                }
            }
        }
    }

    Err(RecoveryUsbError::Partition(
        "UUID not found in sfdisk -d output".to_string(),
    ))
}

/// Get partition label.
pub fn get_partition_label(
    image_path: &std::path::Path,
    partition_number: u32,
) -> RecoveryUsbResult<String> {
    let output = Command::new("sfdisk")
        .arg("-d")
        .arg(image_path)
        .output()
        .with_context(|| "Failed to execute sfdisk -d")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Partition(format!(
            "sfdisk -d failed: {}",
            stderr
        )));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);

    // sfdisk -d output format:
    // 1: start=2048, size=+..., type=..., name="MARK-EFI"
    for line in stdout.lines() {
        if line.starts_with(&format!("{}:", partition_number)) {
            // Find name= field
            for part in line.split(',') {
                let part = part.trim();
                if part.starts_with("name=") {
                    let name = &part[5..];
                    // Remove surrounding quotes
                    let name = name.trim_matches('"');
                    return Ok(name.to_string());
                }
            }
        }
    }

    Ok(String::new())
}

/// Verify partition table integrity.
pub fn verify_partition_table(image_path: &std::path::Path) -> RecoveryUsbResult<()> {
    let output = Command::new("sfdisk")
        .arg("-V")
        .arg(image_path)
        .output()
        .with_context(|| "Failed to execute sfdisk -V")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Partition(format!(
            "sfdisk -V failed: {}",
            stderr
        )));
    }

    info!("✅ Partition table verification passed");
    Ok(())
}

/// Get partition size in bytes.
pub fn get_partition_size(
    image_path: &std::path::Path,
    partition_number: u32,
) -> RecoveryUsbResult<u64> {
    let partitions = parse_partition_table(image_path)?;
    for p in partitions {
        if p.number == partition_number {
            return Ok(p.size);
        }
    }
    Err(RecoveryUsbError::Partition(format!(
        "Partition {} not found",
        partition_number
    )))
}

/// JSON structures for sfdisk -J output.
#[derive(Debug, Deserialize)]
struct SfdiskJson {
    partition_table: SfdiskTable,
}

#[derive(Debug, Deserialize)]
struct SfdiskTable {
    label: String,
    id: String,
    #[serde(rename = "firstlba")]
    first_sector: u64,
    #[serde(rename = "lastlba")]
    last_sector: u64,
    sectors: u64,
    partitions: Vec<SfdiskPartition>,
}

#[derive(Debug, Deserialize)]
struct SfdiskPartition {
    node: String,
    start: u64,
    #[serde(default)]
    end: u64,
    size: u64,
    #[serde(rename = "type")]
    type_: String,
    #[serde(default)]
    uuid: Option<String>,
    name: String,
}
