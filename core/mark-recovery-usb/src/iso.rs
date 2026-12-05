//! ISO image generation.

use crate::config::{BootloaderConfig, ImageConfig, KernelConfig};
use crate::error::{RecoveryUsbError, RecoveryUsbResult};
use crate::filesystem;
use anyhow::Context;
use nix::unistd;
use std::fs;
use std::mem;
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;
use tracing::{debug, info, warn};

/// Create ISO image from the recovery USB image.
/// This creates a proper hybrid ISO9660 filesystem that includes both
/// EFI bootloader and recovery partition contents, supporting both
/// UEFI and BIOS boot.
pub fn create_iso_image(config: &ImageConfig) -> RecoveryUsbResult<()> {
    info!("Creating ISO image...");

    let img_path = crate::image::image_path(config);
    let iso_path = config.build_dir.join(format!("{}.iso", config.name));

    // Get partition table using sfdisk -d to calculate mount offsets.
    // This avoids losetup -P which has timing issues in WSL2 where partition
    // device nodes exist but mounts show empty directories.
    let sfdisk_output = Command::new("sfdisk")
        .arg("-d")
        .arg(&img_path)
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

    // Create temporary workspace for ISO staging
    let temp_dir = tempdir().with_context(|| "Failed to create temp dir")?;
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

    // Install GRUB EFI bootloader on the mounted EFI partition
    install_grub_efi_on_mounted_partition(&efi_mount)?;

    // Copy the live kernel from /tmp/ (saved during image build), then generate
    // the live initramfs with the mkinitcpio shipped in airootfs.sfs. The
    // kernel version must match the modules present in that rootfs.
    info!("Copying live kernel from /tmp/...");
    let kernel_src = std::path::Path::new("/tmp/mark-recovery-kernel");
    let kernel_dst = staging_dir.join("marklinux/boot/x86_64/vmlinuz-linux");
    let initramfs_dst = staging_dir.join("marklinux/boot/x86_64/initramfs-linux.img");

    if !kernel_src.exists() {
        return Err(RecoveryUsbError::IsoCreation(
            "Kernel not found at /tmp/mark-recovery-kernel".to_string(),
        ));
    }
    if let Some(parent) = kernel_dst.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory {}", parent.display()))?;
    }
    fs::copy(kernel_src, &kernel_dst).with_context(|| {
        format!(
            "Failed to copy kernel from {} to {}",
            kernel_src.display(),
            kernel_dst.display()
        )
    })?;
    info!("✅ Kernel copied to staging from {}", kernel_src.display());

    let kernel_version = crate::kernel::extract_kernel_version(&kernel_dst)?;
    info!("Live ISO kernel version: {}", kernel_version);

    let squashfs_src = std::path::Path::new("/tmp/live-squashfs/airootfs.sfs");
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

    // Get recovery UUID for GRUB configuration
    let recovery_uuid =
        filesystem::get_filesystem_uuid(&efi_mount).unwrap_or_else(|_| "RECOVERY_UUID".to_string());

    // Copy Live rootfs squashfs from /tmp/ (saved during image build)
    let squashfs_src = std::path::Path::new("/tmp/live-squashfs/airootfs.sfs");
    let squashfs_dst = staging_dir.join("marklinux/x86_64/airootfs.sfs");
    if squashfs_src.exists() {
        if let Some(parent) = squashfs_dst.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create directory {}", parent.display()))?;
        }
        fs::copy(squashfs_src, &squashfs_dst).with_context(|| {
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
    } else {
        return Err(RecoveryUsbError::IsoCreation(
            "Live rootfs squashfs not found at /tmp/live-squashfs/airootfs.sfs".to_string(),
        ));
    }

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
    create_hybrid_iso_from_staging(&staging_dir, &iso_path, config)?;

    // Prevent temp dir cleanup so staging dir can be inspected for debugging
    std::mem::forget(temp_dir);

    info!(
        "✅ ISO image created: {} ({} MB)",
        iso_path.display(),
        fs::metadata(&iso_path)?.len() / 1_000_000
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
    let squashfs_src = Path::new("/tmp/live-squashfs/airootfs.sfs");
    if squashfs_src.exists() {
        fs::copy(squashfs_src, &squashfs_dst).with_context(|| {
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
            "Live rootfs squashfs not found at /tmp/live-squashfs/airootfs.sfs. The full Live Installer rootfs must be built before ISO packaging. Refusing to create a Recovery-only ISO as a silent substitute."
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
        .with_context(|| "Failed to execute grub-mkrescue")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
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
            fs::copy(&src_path, &dst_path).with_context(|| {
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
}
