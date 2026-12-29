//! ISO image generation.

use crate::config::{BootloaderConfig, ImageConfig, KernelConfig};
use crate::error::{RecoveryUsbError, RecoveryUsbResult};
use anyhow::{Context, anyhow};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use tempfile::{Builder, TempDir};
use tracing::{debug, info, warn};

/// Environment override for the pre-built live rootfs squashfs. The historical
/// default is kept for backward compatibility with existing scripts.
pub const LIVE_SQUASHFS_ENV: &str = "MARK_LIVE_SQUASHFS";
/// Environment override for the live kernel binary.
pub const LIVE_KERNEL_ENV: &str = "MARK_RECOVERY_KERNEL";
/// Environment override for the parent directory used for ISO staging.
pub const ISO_STAGING_ROOT_ENV: &str = "MARK_ISO_STAGING_ROOT";
/// Set to any value to preserve the staging directory after a successful build.
pub const KEEP_ISO_STAGING_ENV: &str = "MARK_KEEP_ISO_STAGING";

const DEFAULT_LIVE_SQUASHFS: &str = "/tmp/live-squashfs/airootfs.sfs";
const DEFAULT_LIVE_KERNEL: &str = "/tmp/mark-recovery-kernel";
/// Staging headroom for GRUB modules, initramfs, metadata and ISO build
/// scratch files that are not part of the raw partition/squashfs payload.
const STAGING_HEADROOM_BYTES: u64 = 256 * 1024 * 1024;
const COPY_BUFFER_BYTES: usize = 1024 * 1024;

static COPY_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Resolve a path from an optional environment override plus a default.
fn resolve_path(override_value: Option<OsString>, default: &str) -> PathBuf {
    match override_value {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => PathBuf::from(default),
    }
}

/// Path to the pre-built live rootfs squashfs consumed by ISO packaging.
pub fn live_squashfs_path() -> PathBuf {
    resolve_path(std::env::var_os(LIVE_SQUASHFS_ENV), DEFAULT_LIVE_SQUASHFS)
}

/// Path to the live kernel binary consumed by ISO packaging.
pub fn live_kernel_path() -> PathBuf {
    resolve_path(std::env::var_os(LIVE_KERNEL_ENV), DEFAULT_LIVE_KERNEL)
}

/// Disk-backed parent directory for transient ISO staging data.
///
/// `/tmp` is a small tmpfs on the build host, which cannot hold the recovery
/// partition image, the live squashfs and the staged ISO concurrently.
fn staging_root_path() -> PathBuf {
    if let Some(value) = std::env::var_os(ISO_STAGING_ROOT_ENV) {
        if !value.is_empty() {
            return PathBuf::from(value);
        }
    }
    let var_tmp = PathBuf::from("/var/tmp");
    if var_tmp.is_dir() {
        var_tmp
    } else {
        std::env::temp_dir()
    }
}

fn available_space(path: &Path) -> io::Result<u64> {
    let stats = nix::sys::statvfs::statvfs(path)
        .map_err(|errno| io::Error::from_raw_os_error(errno as i32))?;
    Ok(stats.blocks_available() as u64 * stats.fragment_size() as u64)
}

/// Compute the bytes required in the staging filesystem before the build
/// extracts the EFI partition, the recovery partition and copies the squashfs.
fn required_staging_bytes(
    efi_image_bytes: u64,
    recovery_image_bytes: u64,
    squashfs_bytes: u64,
    kernel_bytes: u64,
) -> u64 {
    efi_image_bytes
        .saturating_add(recovery_image_bytes)
        .saturating_add(squashfs_bytes)
        .saturating_add(kernel_bytes)
        .saturating_add(STAGING_HEADROOM_BYTES)
}

fn check_staging_capacity(
    root: &Path,
    required_bytes: u64,
    available_bytes: u64,
) -> Result<(), String> {
    if available_bytes < required_bytes {
        return Err(format!(
            "Insufficient staging space at {}: need {:.2} GiB, available {:.2} GiB. \
             Set {}= to a disk-backed directory with at least {:.2} GiB free.",
            root.display(),
            required_bytes as f64 / 1_073_741_824.0,
            available_bytes as f64 / 1_073_741_824.0,
            ISO_STAGING_ROOT_ENV,
            required_bytes as f64 / 1_073_741_824.0,
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sha256Digest([u8; 32]);

fn sha256_hex(digest: &Sha256Digest) -> String {
    hex::encode(digest.0)
}

/// Stream a file through SHA-256 without loading it into memory.
fn sha256_file(path: &Path) -> anyhow::Result<Sha256Digest> {
    let mut file = File::open(path).with_context(|| {
        format!(
            "Failed to open {} for checksum verification",
            path.display()
        )
    })?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; COPY_BUFFER_BYTES];
    loop {
        let read = file.read(&mut buffer).with_context(|| {
            format!(
                "Failed to read {} during checksum verification",
                path.display()
            )
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(Sha256Digest(hasher.finalize().into()))
}

/// Compare the hash of the bytes read from the source with the hash of the
/// bytes actually present in the temporary destination.
fn verify_digest(
    expected: &Sha256Digest,
    actual: &Sha256Digest,
    src: &Path,
    dst: &Path,
) -> anyhow::Result<()> {
    if expected != actual {
        return Err(anyhow!(
            "checksum mismatch after copy: source {} sha256={}, destination {} sha256={}; \
             refusing to publish a partial or corrupted file",
            src.display(),
            sha256_hex(expected),
            dst.display(),
            sha256_hex(actual),
        ));
    }
    Ok(())
}

/// Removes a partially written temporary file unless disarmed.
struct TempFileGuard {
    path: PathBuf,
    armed: bool,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.armed {
            match fs::remove_file(&self.path) {
                Ok(()) => {}
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => warn!(
                    "Failed to remove partial copy {}: {}",
                    self.path.display(),
                    err
                ),
            }
        }
    }
}

/// Unmount a loop filesystem when dropped unless explicitly disarmed.
///
/// The EFI partition image is mounted to install GRUB. Without an unmount the
/// mount survives the build, the staging directory cannot be removed, and a
/// loop device stays attached.
struct MountGuard {
    path: PathBuf,
    mounted: bool,
}

impl MountGuard {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            mounted: true,
        }
    }

    fn unmount(&mut self) -> RecoveryUsbResult<()> {
        if !self.mounted {
            return Ok(());
        }
        let output = Command::new("umount")
            .arg(&self.path)
            .output()
            .with_context(|| format!("Failed to execute umount for {}", self.path.display()))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(RecoveryUsbError::IsoCreation(format!(
                "Failed to unmount {}: {}",
                self.path.display(),
                stderr
            )));
        }
        self.mounted = false;
        Ok(())
    }
}

impl Drop for MountGuard {
    fn drop(&mut self) {
        if self.mounted {
            match Command::new("umount").arg(&self.path).output() {
                Ok(output) if output.status.success() => {}
                Ok(output) => warn!(
                    "Failed to unmount {} during cleanup: {}",
                    self.path.display(),
                    String::from_utf8_lossy(&output.stderr)
                ),
                Err(err) => warn!(
                    "Failed to execute umount for {} during cleanup: {}",
                    self.path.display(),
                    err
                ),
            }
        }
    }
}

/// Create ISO image from the recovery USB image.
/// This creates a proper hybrid ISO9660 filesystem that includes both
/// EFI bootloader and recovery partition contents, supporting both
/// UEFI and BIOS boot.
///
/// The copy is streamed in fixed-size chunks (no whole-file allocation),
/// fsynced, verified with SHA-256 against the bytes read from the source,
/// and published with an atomic rename after the source permissions are
/// applied. On any failure the temporary destination is removed so a
/// partial file can never be mistaken for a valid artifact.
pub fn robust_copy<P: AsRef<Path>, Q: AsRef<Path>>(src: P, dst: Q) -> anyhow::Result<u64> {
    let src_path = src.as_ref();
    let dst_path = dst.as_ref();

    let src_meta = fs::metadata(src_path)
        .with_context(|| format!("Failed to stat copy source {}", src_path.display()))?;
    if !src_meta.is_file() {
        return Err(anyhow!(
            "Copy source {} is not a regular file",
            src_path.display()
        ));
    }
    let expected_len = src_meta.len();

    let parent = dst_path.parent().ok_or_else(|| {
        anyhow!(
            "Copy destination {} has no parent directory",
            dst_path.display()
        )
    })?;
    fs::create_dir_all(parent).with_context(|| {
        format!(
            "Failed to create copy destination directory {}",
            parent.display()
        )
    })?;
    let file_name = dst_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| anyhow!("Copy destination {} has no file name", dst_path.display()))?;

    let sequence = COPY_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(
        ".{}.{}.{}.marktmp",
        file_name,
        std::process::id(),
        sequence
    ));
    let mut guard = TempFileGuard::new(tmp_path.clone());

    let mut src_file = File::open(src_path)
        .with_context(|| format!("Failed to open copy source {}", src_path.display()))?;
    let mut dst_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp_path)
        .with_context(|| {
            format!(
                "Failed to create temporary copy destination {}",
                tmp_path.display()
            )
        })?;

    let mut hasher = Sha256::new();
    let mut reader = BufReader::with_capacity(COPY_BUFFER_BYTES, &mut src_file);
    let mut writer = BufWriter::with_capacity(COPY_BUFFER_BYTES, &mut dst_file);
    let mut buffer = vec![0u8; COPY_BUFFER_BYTES];
    let mut written: u64 = 0;
    loop {
        let read = reader.read(&mut buffer).with_context(|| {
            format!(
                "Failed to read copy source {} after {} bytes",
                src_path.display(),
                written
            )
        })?;
        if read == 0 {
            break;
        }
        writer.write_all(&buffer[..read]).with_context(|| {
            format!(
                "Failed to write temporary copy destination {} after {} bytes",
                tmp_path.display(),
                written
            )
        })?;
        hasher.update(&buffer[..read]);
        written += read as u64;
    }

    writer.flush().with_context(|| {
        format!(
            "Failed to flush temporary copy destination {} after {} bytes",
            tmp_path.display(),
            written
        )
    })?;
    drop(writer);

    if written != expected_len {
        return Err(anyhow!(
            "Short copy from {}: expected {} bytes, copied {} bytes",
            src_path.display(),
            expected_len,
            written
        ));
    }

    dst_file
        .sync_all()
        .with_context(|| format!("Failed to fsync temporary copy {}", tmp_path.display()))?;
    drop(dst_file);

    fs::set_permissions(
        &tmp_path,
        fs::Permissions::from_mode(src_meta.permissions().mode() & 0o7777),
    )
    .with_context(|| {
        format!(
            "Failed to preserve source permissions on {}",
            tmp_path.display()
        )
    })?;

    let source_digest = Sha256Digest(hasher.finalize().into());
    let destination_digest = sha256_file(&tmp_path)?;
    verify_digest(&source_digest, &destination_digest, src_path, &tmp_path)?;

    fs::rename(&tmp_path, dst_path).with_context(|| {
        format!(
            "Failed to atomically rename {} to {}",
            tmp_path.display(),
            dst_path.display()
        )
    })?;
    guard.disarm();

    // Best-effort directory fsync so the rename itself is durable.
    if let Ok(directory) = File::open(parent) {
        let _ = directory.sync_all();
    }

    debug!(
        "Copied {} bytes from {} to {} (sha256 {})",
        written,
        src_path.display(),
        dst_path.display(),
        sha256_hex(&source_digest)
    );
    Ok(written)
}

/// Create an ISO using the recovery image and output path implied by `config`.
///
/// Prefer [`create_iso_image_with_paths`] when the caller has explicit paths;
/// this wrapper exists for backward compatibility.
pub fn create_iso_image(config: &ImageConfig) -> RecoveryUsbResult<()> {
    let img_path = crate::image::image_path(config);
    let iso_path = config.build_dir.join(format!("{}.iso", config.name));
    create_iso_image_with_paths(config, &img_path, &iso_path)
}

/// Create an ISO from an explicit recovery image and write it to an explicit
/// output path.
///
/// The `--image` and `--output` CLI options are routed here. Recomputing the
/// paths from `config` would silently ignore the operator's request and could
/// package a stale recovery image while logging the requested one.
pub fn create_iso_image_with_paths(
    config: &ImageConfig,
    img_path: &Path,
    iso_path: &Path,
) -> RecoveryUsbResult<()> {
    info!("Creating ISO image...");

    let img_meta = fs::metadata(img_path)
        .with_context(|| format!("Recovery image not found at {}", img_path.display()))?;
    if !img_meta.is_file() || img_meta.len() == 0 {
        return Err(RecoveryUsbError::IsoCreation(format!(
            "Recovery image at {} is not a non-empty regular file",
            img_path.display()
        )));
    }
    if let Some(parent) = iso_path.parent() {
        fs::create_dir_all(parent).with_context(|| {
            format!("Failed to create ISO output directory {}", parent.display())
        })?;
    }

    // Get partition table using sfdisk -d to calculate mount offsets.
    // This avoids losetup -P which has timing issues in WSL2 where partition
    // device nodes exist but mounts show empty directories.
    let sfdisk_output = Command::new("sfdisk")
        .arg("-d")
        .arg(img_path)
        .output()
        .with_context(|| "Failed to run sfdisk")?;

    if !sfdisk_output.status.success() {
        let stderr = String::from_utf8_lossy(&sfdisk_output.stderr);
        return Err(RecoveryUsbError::IsoCreation(format!(
            "sfdisk failed: {}",
            stderr
        )));
    }

    let sfdisk_text = String::from_utf8_lossy(&sfdisk_output.stdout);

    // Parse partition table for EFI (p1) and recovery (p3) start/size sectors.
    // Lines look like: /path/to/image.img1 : start=     2048, size=    409600, type=...
    let mut efi_start: Option<u64> = None;
    let mut efi_size: Option<u64> = None;
    let mut recovery_start: Option<u64> = None;
    let mut recovery_size: Option<u64> = None;

    for line in sfdisk_text.lines() {
        if line.contains("start=") && line.contains("size=") {
            let device_name = line
                .split(':')
                .next()
                .and_then(|s| s.split_whitespace().last())
                .unwrap_or("");

            let start = line
                .split("start=")
                .nth(1)
                .and_then(|s| s.split(',').next())
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);

            let size = line
                .split("size=")
                .nth(1)
                .and_then(|s| s.split(',').next())
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);

            // sfdisk -d output uses full image paths like /path/to/image.img1
            if device_name.ends_with("img1") {
                efi_start = Some(start);
                efi_size = Some(size);
            } else if device_name.ends_with("img3") {
                recovery_start = Some(start);
                recovery_size = Some(size);
            }
        }
    }

    let efi_start = efi_start.ok_or_else(|| {
        RecoveryUsbError::IsoCreation("EFI partition (p1) not found in partition table".to_string())
    })?;
    let efi_size = efi_size
        .ok_or_else(|| RecoveryUsbError::IsoCreation("EFI partition size not found".to_string()))?;
    let recovery_start = recovery_start.ok_or_else(|| {
        RecoveryUsbError::IsoCreation(
            "Recovery partition (p3) not found in partition table".to_string(),
        )
    })?;
    let recovery_size = recovery_size.ok_or_else(|| {
        RecoveryUsbError::IsoCreation("Recovery partition size not found".to_string())
    })?;

    info!("EFI partition: start={}, size={}", efi_start, efi_size);
    info!(
        "Recovery partition: start={}, size={}",
        recovery_start, recovery_size
    );

    // Resolve configurable payload inputs before doing any expensive extraction.
    let live_squashfs = live_squashfs_path();
    let live_kernel = live_kernel_path();
    let squashfs_meta = fs::metadata(&live_squashfs).with_context(|| {
        format!(
            "Live rootfs squashfs not found at {}. Set {}= or build the full Live \
             Installer rootfs before ISO packaging. Refusing to create a \
             Recovery-only ISO as a silent substitute.",
            live_squashfs.display(),
            LIVE_SQUASHFS_ENV
        )
    })?;
    if !squashfs_meta.is_file() || squashfs_meta.len() == 0 {
        return Err(RecoveryUsbError::IsoCreation(format!(
            "Live rootfs squashfs at {} is not a non-empty regular file",
            live_squashfs.display()
        )));
    }
    let kernel_meta = fs::metadata(&live_kernel).with_context(|| {
        format!(
            "Live kernel not found at {}. Set {}= to the kernel that matches the \
             modules inside the live squashfs.",
            live_kernel.display(),
            LIVE_KERNEL_ENV
        )
    })?;

    let efi_image_bytes = efi_size.saturating_mul(512);
    let recovery_image_bytes = recovery_size.saturating_mul(512);
    let required_bytes = required_staging_bytes(
        efi_image_bytes,
        recovery_image_bytes,
        squashfs_meta.len(),
        kernel_meta.len(),
    );

    let staging_root = staging_root_path();
    fs::create_dir_all(&staging_root)
        .with_context(|| format!("Failed to create staging root {}", staging_root.display()))?;
    let available_bytes = available_space(&staging_root).with_context(|| {
        format!(
            "Failed to query free space on staging root {}",
            staging_root.display()
        )
    })?;
    if let Err(message) = check_staging_capacity(&staging_root, required_bytes, available_bytes) {
        return Err(RecoveryUsbError::IsoCreation(message));
    }
    info!(
        "ISO staging preflight: {} requires {} bytes, {} bytes available",
        staging_root.display(),
        required_bytes,
        available_bytes
    );

    // Create temporary workspace for ISO staging on a disk-backed filesystem.
    // `/tmp` is often a small tmpfs and cannot hold the recovery partition
    // image, the live squashfs and the staged payload at the same time.
    let temp_dir: TempDir = Builder::new()
        .prefix("mark-iso-")
        .tempdir_in(&staging_root)
        .with_context(|| {
            format!(
                "Failed to create ISO staging directory under {}",
                staging_root.display()
            )
        })?;
    let staging_dir = temp_dir.path().join("iso_staging");
    let efi_mount = temp_dir.path().join("efi");
    let recovery_mount = temp_dir.path().join("recovery");

    fs::create_dir_all(&staging_dir).with_context(|| "Failed to create staging dir")?;
    fs::create_dir_all(&efi_mount).with_context(|| "Failed to create EFI mount dir")?;
    fs::create_dir_all(&recovery_mount).with_context(|| "Failed to create recovery mount dir")?;

    // Extract partition images using dd so we can mount them directly
    // with mount -o loop. This avoids WSL2 issues with mount offset+sizelimit
    // where the mount succeeds but shows empty directories.
    let efi_part_img = temp_dir.path().join("efi_partition.img");
    let recovery_part_img = temp_dir.path().join("recovery_partition.img");

    info!("Extracting EFI partition with dd...");
    let dd_efi = Command::new("dd")
        .arg(format!("if={}", img_path.to_str().unwrap()))
        .arg(format!("of={}", efi_part_img.to_str().unwrap()))
        .arg("bs=1M")
        .arg(format!("skip={}", efi_start / 2048))
        .arg(format!("count={}", efi_size / 2048))
        .arg("status=none")
        .output()
        .with_context(|| "Failed to run dd for EFI partition")?;
    if !dd_efi.status.success() {
        let stderr = String::from_utf8_lossy(&dd_efi.stderr);
        return Err(RecoveryUsbError::IsoCreation(format!(
            "dd EFI partition failed: {}",
            stderr
        )));
    }

    info!("Extracting recovery partition with dd...");
    let dd_recovery = Command::new("dd")
        .arg(format!("if={}", img_path.to_str().unwrap()))
        .arg(format!("of={}", recovery_part_img.to_str().unwrap()))
        .arg("bs=1M")
        .arg(format!("skip={}", recovery_start / 2048))
        .arg(format!("count={}", recovery_size / 2048))
        .arg("status=none")
        .output()
        .with_context(|| "Failed to run dd for recovery partition")?;
    if !dd_recovery.status.success() {
        let stderr = String::from_utf8_lossy(&dd_recovery.stderr);
        return Err(RecoveryUsbError::IsoCreation(format!(
            "dd recovery partition failed: {}",
            stderr
        )));
    }

    // Mount EFI partition using loop device (extracted partition image)
    let output = Command::new("mount")
        .arg("-o")
        .arg("loop")
        .arg(&efi_part_img)
        .arg(&efi_mount)
        .output()
        .with_context(|| "Failed to mount EFI partition")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::IsoCreation(format!(
            "Failed to mount EFI partition: {}",
            stderr
        )));
    }
    // Guarantee the mount is released on every exit path, including errors
    // that occur before the ISO is written.
    let mut efi_mount_guard = MountGuard::new(efi_mount.clone());

    // Install GRUB EFI bootloader on the mounted EFI partition
    install_grub_efi_on_mounted_partition(&efi_mount)?;
    efi_mount_guard.unmount()?;

    // Copy the live kernel resolved during preflight, then generate the live
    // initramfs with the mkinitcpio shipped in airootfs.sfs. The kernel
    // version must match the modules present in that rootfs.
    info!("Copying live kernel from {}...", live_kernel.display());
    let kernel_src = live_kernel.as_path();
    let kernel_dst = staging_dir.join("marklinux/boot/x86_64/vmlinuz-linux");
    let initramfs_dst = staging_dir.join("marklinux/boot/x86_64/initramfs-linux.img");

    if let Some(parent) = kernel_dst.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory {}", parent.display()))?;
    }
    robust_copy(kernel_src, &kernel_dst).with_context(|| {
        format!(
            "Failed to copy kernel from {} to {}",
            kernel_src.display(),
            kernel_dst.display()
        )
    })?;
    info!("✅ Kernel copied to staging from {}", kernel_src.display());

    let kernel_version = crate::kernel::extract_kernel_version(&kernel_dst)?;
    info!("Live ISO kernel version: {}", kernel_version);

    let squashfs_src = live_squashfs.as_path();
    crate::live_initramfs::generate_live_initramfs(squashfs_src, &kernel_version, &initramfs_dst)?;
    validate_live_initramfs(&initramfs_dst)?;

    // Copy GRUB files from host system (same files as on recovery partition)
    let grub_src = std::path::Path::new("/usr/lib/grub/x86_64-efi");
    let grub_dst = staging_dir.join("boot/grub");
    if grub_src.exists() {
        fs::create_dir_all(&grub_dst)?;
        copy_dir_recursive(grub_src, &grub_dst)?;
        info!(
            "✅ GRUB files copied to staging from {}",
            grub_src.display()
        );
    } else {
        return Err(RecoveryUsbError::IsoCreation(
            "GRUB modules not found at /usr/lib/grub/x86_64-efi".to_string(),
        ));
    }

    // Copy the Live rootfs squashfs resolved during preflight.
    let squashfs_src = live_squashfs.as_path();
    let squashfs_dst = staging_dir.join("marklinux/x86_64/airootfs.sfs");
    if let Some(parent) = squashfs_dst.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory {}", parent.display()))?;
    }
    robust_copy(squashfs_src, &squashfs_dst).with_context(|| {
        format!(
            "Failed to copy squashfs from {} to {}",
            squashfs_src.display(),
            squashfs_dst.display()
        )
    })?;
    info!(
        "✅ Live rootfs squashfs copied to staging from {}",
        squashfs_src.display()
    );

    // Create .disk/info file
    let disk_dir = staging_dir.join(".disk");
    fs::create_dir_all(&disk_dir)
        .with_context(|| format!("Failed to create directory {}", disk_dir.display()))?;
    fs::write(disk_dir.join("info"), format!("{}", config.name)).with_context(|| {
        format!(
            "Failed to write disk info to {}",
            disk_dir.join("info").display()
        )
    })?;

    // Generate GRUB configuration for ISO staging
    generate_iso_grub_config(&staging_dir)?;

    // Create hybrid ISO using grub-mkrescue
    create_hybrid_iso_from_staging(&staging_dir, iso_path, config)?;

    // Clean up transient staging by default so repeated builds do not exhaust
    // the disk. `MARK_KEEP_ISO_STAGING=1` preserves it for forensic inspection.
    if std::env::var_os(KEEP_ISO_STAGING_ENV).is_some() {
        let kept = temp_dir.keep();
        info!("Preserved ISO staging directory at {}", kept.display());
    } else {
        let staging_path = temp_dir.path().to_path_buf();
        drop(temp_dir);
        info!(
            "Removed transient ISO staging directory {}",
            staging_path.display()
        );
    }

    info!(
        "✅ ISO image created: {} ({} MB)",
        iso_path.display(),
        fs::metadata(iso_path)?.len() / 1_000_000
    );
    Ok(())
}

/// Install GRUB EFI bootloader on an already-mounted EFI partition.
fn install_grub_efi_on_mounted_partition(efi_mount: &Path) -> RecoveryUsbResult<()> {
    info!("Installing GRUB2 EFI on mounted partition...");

    // Install GRUB2 EFI on the mounted partition
    let output = Command::new("grub-install")
        .arg("--target")
        .arg("x86_64-efi")
        .arg("--efi-directory")
        .arg(efi_mount)
        .arg("--bootloader-id")
        .arg("mark")
        .arg("--removable")
        .arg("--no-nvram")
        .output()
        .with_context(|| "Failed to execute grub-install (EFI)")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::IsoCreation(format!(
            "grub-install EFI failed: {}",
            stderr
        )));
    }

    // Sync multiple times to ensure EFI files are written to the underlying device
    let _ = Command::new("sync").status();
    let _ = nix::unistd::sync();
    let _ = Command::new("sync").status();
    let _ = nix::unistd::sync();

    // Verify EFI files were created
    let efi_boot = efi_mount.join("EFI/BOOT/BOOTX64.EFI");
    let efi_mark = efi_mount.join("EFI/mark/grub.cfg");
    let efi_boot_cfg = efi_mount.join("EFI/BOOT/grub.cfg");

    if !efi_boot.exists() {
        tracing::warn!(
            "EFI bootloader not found after grub-install: {}",
            efi_boot.display()
        );
    } else {
        tracing::info!("EFI bootloader verified: {}", efi_boot.display());
    }

    if !efi_mark.exists() {
        tracing::warn!("EFI mark grub.cfg not found: {}", efi_mark.display());
        // Manually create EFI/mark directory and grub.cfg
        let mark_dir = efi_mount.join("EFI/mark");
        fs::create_dir_all(&mark_dir)?;
        // Generate a basic GRUB config for the mark directory
        let grub_cfg = r#"set default=0
set timeout=10
set gfxmode=auto
set gfxpayload=keep

insmod gzio
insmod part_gpt
insmod fat
insmod ext2
insmod png
insmod gfxterm
insmod font

loadfont /boot/grub/fonts/unicode.pf2
set gfxmode=1024x768
terminal_output gfxterm

set menu_color_normal=white/black
set menu_color_highlight=black/light-gray

menuentry 'Mark Linux Recovery' --class mark --class gnu-linux --class gnu --class os {
    load_video
    set gfxpayload=keep
    insmod gzio
    insmod part_gpt
    insmod ext2
    insmod loopback
    insmod squash4

    # Mount recovery payload via loopback
    loopback loop /recovery/recovery.sfs
    set root=(loop)

    echo 'Loading Mark Linux Recovery...'
    linux /boot/vmlinuz-linux root=/dev/loop0 ro recovery=1 rootflags=defaults,noatime quiet loglevel=3
    initrd /boot/initramfs-linux.img
}

menuentry 'Mark Linux Recovery (Debug)' --class mark --class gnu-linux --class gnu --class os {
    load_video
    set gfxpayload=keep
    insmod gzio
    insmod part_gpt
    insmod ext2
    insmod loopback
    insmod squash4

    loopback loop /recovery/recovery.sfs
    set root=(loop)

    echo 'Loading Mark Linux Recovery (Debug)...'
    linux /boot/vmlinuz-linux root=/dev/loop0 ro recovery=1 rootflags=defaults,noatime quiet loglevel=7 debug
    initrd /boot/initramfs-linux.img
}

menuentry 'Mark Linux Recovery (Memtest86+)' --class mark --class gnu-linux --class gnu --class os {
    linux /boot/vmlinuz-linux-recovery root=/dev/loop0 ro recovery=1 rootflags=defaults,noatime quiet loglevel=3
    initrd /boot/initramfs-linux-recovery.img
}

menuentry 'Mark Linux Recovery (Debug Memtest)' --class mark --class gnu-linux --class gnu --class os {
    load_video
    set gfxpayload=keep
    insmod gzio
    insmod part_gpt
    insmod ext2
    insmod loopback
    insmod squash4

    loopback loop /recovery/recovery.sfs
    set root=(loop)

    echo 'Loading Mark Linux Recovery (Debug Memtest)...'
    linux /boot/vmlinuz-linux-recovery root=/dev/loop0 ro recovery=1 rootflags=defaults,noatime quiet loglevel=7 debug
    initrd /boot/initramfs-linux-recovery.img
}

# Set default entry
set default=0
# Set timeout
set timeout=10
"#;
        fs::write(mark_dir.join("grub.cfg"), grub_cfg)?;
        tracing::info!("Created EFI/mark/grub.cfg manually");
    } else {
        tracing::info!("EFI mark grub.cfg verified: {}", efi_mark.display());
    }

    if !efi_boot_cfg.exists() {
        tracing::warn!("EFI BOOT grub.cfg not found: {}", efi_boot_cfg.display());
    } else {
        tracing::info!("EFI BOOT grub.cfg verified: {}", efi_boot_cfg.display());
    }

    debug!("GRUB2 EFI installed successfully on mounted partition");
    Ok(())
}

/// Validate that the staged live initramfs uses the mkinitcpio/archiso layout
/// required by the live ISO (init, hook, storage tools, kernel modules).
///
/// The former checks expected a hand-rolled `/bin/sh` plus libc image and are
/// obsolete: that image could not execute `mount`/`losetup` and never found
/// the ISO medium.
fn validate_live_initramfs(initramfs_path: &Path) -> RecoveryUsbResult<()> {
    crate::live_initramfs::validate_live_initramfs_layout(initramfs_path)
}

/// Copy GRUB files to staging.
fn copy_grub_files(
    recovery_mount: &Path,
    staging_dir: &Path,
    _recovery_uuid: &str,
) -> RecoveryUsbResult<()> {
    // Copy GRUB modules and fonts
    let grub_src = recovery_mount.join("boot/grub");
    let grub_dst = staging_dir.join("boot/grub");

    if grub_src.exists() {
        fs::create_dir_all(&grub_dst)?;
        copy_dir_recursive(&grub_src, &grub_dst)?;
    }

    Ok(())
}

/// GRUB configuration shared by `/boot/grub/grub.cfg` and
/// `/EFI/BOOT/grub.cfg` on the live ISO.
///
/// Console output is enabled on both VGA and serial so initramfs diagnostics
/// remain visible in VMware and on serial consoles. `tty0` is the last
/// `console=` argument on the kernel command line, so `/dev/console` writes
/// from the initramfs are shown on the graphical console.
const ISO_GRUB_CFG: &str = r#"set default=0
set timeout=10

insmod gzio
insmod part_gpt
insmod fat
insmod ext2
insmod iso9660
insmod loopback
insmod squash4
insmod linux
insmod initrd
insmod all_video
insmod serial

terminal_input console
terminal_output console
if serial --unit=0 --speed=115200; then
    terminal_input --append serial
    terminal_output --append serial
fi

# Dynamically locate the kernel file on any device.
# Using search --file instead of set root=(cd0) ensures compatibility
# across different firmware implementations (VMware, QEMU/OVMF, physical
# hardware) that may name the CD-ROM device differently (cd0, bd0, hd0).
menuentry 'Mark Linux Installer' --class mark --class installer --class gnu-linux --class gnu --class os {
    search --file /marklinux/boot/x86_64/vmlinuz-linux --set root

    echo 'Loading Mark Linux Installer...'
    linux /marklinux/boot/x86_64/vmlinuz-linux archisobasedir=/marklinux arch=x86_64 archisosearchfilename=/marklinux/x86_64/airootfs.sfs init=/sbin/init live-installer rootflags=defaults,noatime loglevel=7 cow_spacesize=512M console=ttyS0,115200 console=tty0
    initrd /marklinux/boot/x86_64/initramfs-linux.img
}

menuentry 'Mark Linux Recovery' --class mark --class recovery --class gnu-linux --class gnu --class os {
    search --file /marklinux/boot/x86_64/vmlinuz-linux --set root

    echo 'Loading Mark Linux Recovery...'
    linux /marklinux/boot/x86_64/vmlinuz-linux archisobasedir=/marklinux arch=x86_64 archisosearchfilename=/marklinux/x86_64/airootfs.sfs init=/sbin/init recovery=1 rootflags=defaults,noatime loglevel=7 cow_spacesize=512M console=ttyS0,115200 console=tty0
    initrd /marklinux/boot/x86_64/initramfs-linux.img
}

menuentry 'Mark Linux Recovery (Debug)' --class mark --class recovery --class gnu-linux --class gnu --class os {
    search --file /marklinux/boot/x86_64/vmlinuz-linux --set root

    echo 'Loading Mark Linux Recovery (Debug)...'
    linux /marklinux/boot/x86_64/vmlinuz-linux archisobasedir=/marklinux arch=x86_64 archisosearchfilename=/marklinux/x86_64/airootfs.sfs init=/sbin/init recovery=1 rootflags=defaults,noatime loglevel=7 debug cow_spacesize=512M console=ttyS0,115200 console=tty0
    initrd /marklinux/boot/x86_64/initramfs-linux.img
}"#;

/// Generate ISO-specific GRUB configuration files.
/// Creates entries for Mark Linux Installer (default) and Recovery.
fn generate_iso_grub_config(staging_dir: &Path) -> RecoveryUsbResult<()> {
    // Generate boot/grub/grub.cfg
    let grub_cfg_dir = staging_dir.join("boot/grub");
    fs::create_dir_all(&grub_cfg_dir)?;
    fs::write(grub_cfg_dir.join("grub.cfg"), ISO_GRUB_CFG)?;

    // EFI/BOOT/grub.cfg - keep for grub-mkrescue to use when building EFI boot image
    let efi_boot_cfg_dir = staging_dir.join("EFI/BOOT");
    fs::create_dir_all(&efi_boot_cfg_dir)?;
    fs::write(efi_boot_cfg_dir.join("grub.cfg"), ISO_GRUB_CFG)?;

    info!("✅ GRUB configs generated");
    Ok(())
}

/// Create recovery filesystem payload (squashfs image).
/// Copies the pre-built Live rootfs squashfs to staging.
/// NEVER silently substitutes Recovery squashfs for the Live Installer rootfs.
fn create_recovery_payload(recovery_mount: &Path, staging_dir: &Path) -> RecoveryUsbResult<()> {
    let payload_dir = staging_dir.join("marklinux/x86_64");
    fs::create_dir_all(&payload_dir)?;

    let squashfs_dst = payload_dir.join("airootfs.sfs");

    // Copy pre-built Live rootfs squashfs.
    // The full Live Installer rootfs must be pre-built at this path.
    // We do NOT fall back to creating a squashfs from the recovery partition,
    // as that would produce an incomplete Recovery-only payload instead of
    // the complete Live Installer rootfs.
    let squashfs_src = live_squashfs_path();
    if squashfs_src.exists() {
        robust_copy(&squashfs_src, &squashfs_dst).with_context(|| {
            format!(
                "Failed to copy squashfs from {} to {}",
                squashfs_src.display(),
                squashfs_dst.display()
            )
        })?;
        info!(
            "✅ Live rootfs (squashfs) copied from {}",
            squashfs_src.display()
        );
    } else {
        return Err(RecoveryUsbError::IsoCreation(format!(
            "Live rootfs squashfs not found at {}. Set {}= or build the full Live \
             Installer rootfs before ISO packaging. Refusing to create a \
             Recovery-only ISO as a silent substitute.",
            squashfs_src.display(),
            LIVE_SQUASHFS_ENV
        )));
    }

    Ok(())
}

/// Create .disk/info file.
fn create_disk_info(staging_dir: &Path, config: &ImageConfig) -> RecoveryUsbResult<()> {
    let disk_dir = staging_dir.join(".disk");
    fs::create_dir_all(&disk_dir)?;
    fs::write(disk_dir.join("info"), format!("{}", config.name))?;
    Ok(())
}

/// Create hybrid ISO using grub-mkrescue.
/// grub-mkrescue creates its own EFI boot image via grub-mkstandalone internally.
/// The key insight: when BOOTX64.EFI is present in staging, grub-mkrescue uses it
/// directly and produces an El Torito entry with Ldsiz=20480 that QEMU/OVMF
/// cannot boot from. When BOOTX64.EFI is removed from staging, grub-mkrescue
/// creates its own EFI boot image with Ldsiz=5760 which QEMU/OVMF boots fine.
fn create_hybrid_iso_from_staging(
    staging_dir: &Path,
    iso_path: &Path,
    config: &ImageConfig,
) -> RecoveryUsbResult<()> {
    info!("Creating hybrid ISO using grub-mkrescue...");

    // Remove BOOTX64.EFI from EFI/BOOT/ - grub-mkrescue creates its own EFI
    // boot image via grub-mkstandalone. Having our custom BOOTX64.EFI in
    // staging causes grub-mkrescue to use it directly, producing an El Torito
    // entry with Ldsiz=20480 that QEMU/OVMF cannot boot from (vs Ldsiz=5760
    // when grub-mkrescue creates its own).
    let efi_boot_bin = staging_dir.join("EFI/BOOT/BOOTX64.EFI");
    let _ = std::fs::remove_file(&efi_boot_bin);

    // Remove any pre-existing efiboot.img from staging.
    let efi_boot_img_path = staging_dir.join("EFI/BOOT/efiboot.img");
    let _ = std::fs::remove_file(&efi_boot_img_path);

    // Remove EFI/mark/ directory - not needed for boot.
    let efi_mark_dir = staging_dir.join("EFI/mark");
    let _ = std::fs::remove_dir_all(&efi_mark_dir);

    // Remove .disk/ directory - not needed for boot.
    let disk_dir = staging_dir.join(".disk");
    let _ = std::fs::remove_dir_all(&disk_dir);

    // Debug: Print staging directory contents before grub-mkrescue
    info!("Staging directory contents before grub-mkrescue:");
    for entry in walkdir::WalkDir::new(staging_dir) {
        if let Ok(entry) = entry {
            let path = entry.path();
            if path.is_file() {
                if let Ok(rel) = path.strip_prefix(staging_dir) {
                    info!("  STAGING: {}", rel.display());
                }
            }
        }
    }

    // Save staging dir path for debugging
    info!("STAGING_DIR_PATH={}", staging_dir.display());

    // grub-mkrescue creates a bootable ISO with both UEFI and BIOS support.
    // It handles EFI boot image creation internally using grub-mkstandalone,
    // producing an El Torito entry with Ldsiz=5760 when BOOTX64.EFI is not
    // present in staging, which QEMU's OVMF and VMware's EFI can boot.
    let output = Command::new("grub-mkrescue")
        .arg("-v")
        .arg("-o")
        .arg(iso_path)
        .arg(staging_dir)
        .output()
        .with_context(|| {
            let _ = fs::remove_file(iso_path);
            "Failed to execute grub-mkrescue"
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // Never leave a partially written ISO behind: downstream scripts must
        // not be able to mistake it for a complete build artifact.
        let _ = fs::remove_file(iso_path);
        return Err(RecoveryUsbError::IsoCreation(format!(
            "grub-mkrescue failed: {}",
            stderr
        )));
    }

    // Verify ISO was created
    if !iso_path.exists() {
        return Err(RecoveryUsbError::IsoCreation(
            "ISO file not created".to_string(),
        ));
    }

    let iso_size = fs::metadata(iso_path)?.len();
    if iso_size < 10_000_000 {
        let _ = fs::remove_file(iso_path);
        return Err(RecoveryUsbError::IsoCreation(format!(
            "ISO too small ({} bytes), expected at least 10 MB",
            iso_size
        )));
    }

    info!(
        "✅ Hybrid ISO created: {} ({} MB)",
        iso_path.display(),
        iso_size / 1_000_000
    );
    Ok(())
}

/// Recursively copy directory contents.
fn copy_dir_recursive(src: &Path, dst: &Path) -> RecoveryUsbResult<()> {
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());

        if src_path.is_dir() {
            fs::create_dir_all(&dst_path)?;
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            robust_copy(&src_path, &dst_path).with_context(|| {
                format!(
                    "Failed to copy {} to {}",
                    src_path.display(),
                    dst_path.display()
                )
            })?;
        }
    }
    Ok(())
}

/// Create ISO image (hybrid mode wrapper).
pub fn create_hybrid_iso(config: &ImageConfig) -> RecoveryUsbResult<()> {
    create_iso_image(config)
}

/// Create a hybrid (UEFI + BIOS) ISO using explicit recovery image and output
/// paths. See [`create_iso_image_with_paths`].
pub fn create_hybrid_iso_with_paths(
    config: &ImageConfig,
    img_path: &Path,
    iso_path: &Path,
) -> RecoveryUsbResult<()> {
    create_iso_image_with_paths(config, img_path, iso_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grub_config_uses_dual_vga_and_serial_console() {
        assert!(ISO_GRUB_CFG.contains("terminal_output console"));
        assert!(ISO_GRUB_CFG.contains("terminal_output --append serial"));
        assert!(ISO_GRUB_CFG.contains("terminal_input --append serial"));
        assert!(!ISO_GRUB_CFG.contains("terminal_output serial\n"));
        assert!(!ISO_GRUB_CFG.contains("terminal_input serial\n"));
    }

    #[test]
    fn grub_config_passes_search_filename_for_iso_discovery() {
        let expected = "archisosearchfilename=/marklinux/x86_64/airootfs.sfs";
        assert_eq!(ISO_GRUB_CFG.matches(expected).count(), 3);
    }

    #[test]
    fn grub_config_handoff_is_explicit_for_every_entry() {
        assert_eq!(ISO_GRUB_CFG.matches("init=/sbin/init").count(), 3);
        assert_eq!(
            ISO_GRUB_CFG
                .matches("console=ttyS0,115200 console=tty0")
                .count(),
            3
        );
    }

    #[test]
    fn grub_config_keeps_installer_and_recovery_entries() {
        assert!(ISO_GRUB_CFG.contains("live-installer"));
        assert_eq!(ISO_GRUB_CFG.matches("recovery=1").count(), 2);
        assert_eq!(
            ISO_GRUB_CFG
                .matches("initrd /marklinux/boot/x86_64/initramfs-linux.img")
                .count(),
            3
        );
    }

    #[test]
    fn grub_config_files_are_identical_in_boot_and_efi() {
        let temp = tempfile::tempdir().unwrap();
        generate_iso_grub_config(temp.path()).unwrap();

        let boot = std::fs::read_to_string(temp.path().join("boot/grub/grub.cfg")).unwrap();
        let efi = std::fs::read_to_string(temp.path().join("EFI/BOOT/grub.cfg")).unwrap();
        assert_eq!(boot, efi);
        assert_eq!(boot, ISO_GRUB_CFG);
    }

    #[test]
    fn digest_verification_rejects_mismatch_and_reports_both_hashes() {
        let expected = Sha256Digest([0x11; 32]);
        let actual = Sha256Digest([0x22; 32]);
        let err = verify_digest(
            &expected,
            &actual,
            Path::new("/src/airootfs.sfs"),
            Path::new("/dst/.airootfs.sfs.tmp"),
        )
        .expect_err("mismatched digests must be rejected");
        let message = format!("{:#}", err);
        assert!(message.contains("checksum mismatch"), "{message}");
        assert!(message.contains(&sha256_hex(&expected)), "{message}");
        assert!(message.contains(&sha256_hex(&actual)), "{message}");
        assert!(message.contains("/src/airootfs.sfs"), "{message}");
    }

    #[test]
    fn digest_verification_accepts_equal_hashes() {
        let digest = Sha256Digest([0x33; 32]);
        verify_digest(&digest, &digest, Path::new("src"), Path::new("dst"))
            .expect("equal digests must be accepted");
    }

    #[test]
    fn staging_preflight_rejects_insufficient_space_with_actionable_message() {
        let err = check_staging_capacity(Path::new("/tmp"), 10 * 1024 * 1024 * 1024, 1024)
            .expect_err("insufficient space must be rejected");
        assert!(err.contains("Insufficient staging space"), "{err}");
        assert!(err.contains(ISO_STAGING_ROOT_ENV), "{err}");
        assert!(err.contains("/tmp"), "{err}");
    }

    #[test]
    fn staging_preflight_accepts_sufficient_space() {
        check_staging_capacity(Path::new("/var/tmp"), 1024, 1024)
            .expect("equal capacity must be accepted");
        check_staging_capacity(Path::new("/var/tmp"), 1024, 4096)
            .expect("excess capacity must be accepted");
    }

    #[test]
    fn staging_requirement_includes_all_payloads_and_headroom() {
        let required = required_staging_bytes(100, 200, 300, 400);
        assert_eq!(required, 1000 + STAGING_HEADROOM_BYTES);
    }

    #[test]
    fn resolve_path_prefers_non_empty_override() {
        assert_eq!(
            resolve_path(Some(OsString::from("/var/tmp/live.sfs")), "/tmp/live.sfs"),
            PathBuf::from("/var/tmp/live.sfs")
        );
        assert_eq!(
            resolve_path(Some(OsString::new()), "/tmp/live.sfs"),
            PathBuf::from("/tmp/live.sfs")
        );
        assert_eq!(
            resolve_path(None, "/tmp/live.sfs"),
            PathBuf::from("/tmp/live.sfs")
        );
    }

    #[test]
    fn explicit_iso_paths_are_honored() {
        let config = crate::config::RecoveryUsbConfig::default().image;
        let err = create_iso_image_with_paths(
            &config,
            Path::new("/nonexistent/m4171-probe.img"),
            Path::new("/nonexistent/m4171-probe.iso"),
        )
        .expect_err("missing recovery image must fail");
        let message = err.to_string();
        assert!(
            message.contains("/nonexistent/m4171-probe.img"),
            "explicit image path must be reported: {message}"
        );
        assert!(
            !message.contains("build/recovery-usb"),
            "the config default path must not be substituted: {message}"
        );
    }
}
