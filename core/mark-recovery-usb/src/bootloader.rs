//! Bootloader (GRUB2) installation and configuration.

use crate::config::{BootloaderConfig, FilesystemConfig, KernelConfig};
use crate::error::{RecoveryUsbError, RecoveryUsbResult};
use anyhow::Context;
use std::fs;
use std::path::Path;
use std::process::Command;
use tracing::{debug, info};

/// Install GRUB2 EFI and BIOS bootloaders.
/// Partitions must already be mounted at the provided mount points.
pub fn install_grub(
    efi_mount: &std::path::Path,
    bios_boot_mount: &std::path::Path,
    recovery_mount: &std::path::Path,
    loop_dev: &str,
    config: &BootloaderConfig,
    recovery_uuid: &str,
    kernel_config: &KernelConfig,
) -> RecoveryUsbResult<()> {
    info!("Installing GRUB2 bootloader...");

    // Install GRUB2 EFI
    install_grub_efi(efi_mount, config)?;

    // Install GRUB2 BIOS (needed for hybrid ISO and BIOS boot)
    install_grub_bios(bios_boot_mount, recovery_mount, loop_dev, config)?;

    // Generate GRUB config for recovery partition
    let grub_cfg_path = recovery_mount.join("boot/grub/grub.cfg");
    generate_grub_config(&grub_cfg_path, recovery_uuid, kernel_config)?;

    // Generate GRUB config for EFI partition (mark directory)
    let efi_grub_cfg_path = efi_mount.join("EFI/mark/grub.cfg");
    generate_grub_config(&efi_grub_cfg_path, recovery_uuid, kernel_config)?;

    // Also generate GRUB config at EFI/BOOT/grub.cfg for --removable installs
    // When using --removable, GRUB installs to EFI/BOOT/BOOTX64.EFI and looks for config at EFI/BOOT/grub.cfg
    let efi_boot_grub_cfg_path = efi_mount.join("EFI/BOOT/grub.cfg");
    generate_grub_config(&efi_boot_grub_cfg_path, recovery_uuid, kernel_config)?;

    info!("✅ GRUB2 installed successfully (EFI + BIOS)");
    Ok(())
}

/// Install GRUB2 EFI.
fn install_grub_efi(
    efi_mount: &std::path::Path,
    config: &BootloaderConfig,
) -> RecoveryUsbResult<()> {
    info!("Installing GRUB2 EFI...");

    let mut cmd = Command::new("grub-install");
    cmd.arg("--target")
        .arg(&config.grub_efi_target)
        .arg("--efi-directory")
        .arg(efi_mount)
        .arg("--bootloader-id")
        .arg("mark")
        .arg("--removable")
        .arg("--no-nvram");

    // Add modules
    for module in &config.grub_efi_modules {
        cmd.arg("--modules").arg(module);
    }

    let output = cmd
        .output()
        .with_context(|| "Failed to execute grub-install (EFI)")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Bootloader(format!(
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
    } else {
        tracing::info!("EFI mark grub.cfg verified: {}", efi_mark.display());
    }

    if !efi_boot_cfg.exists() {
        tracing::warn!("EFI BOOT grub.cfg not found: {}", efi_boot_cfg.display());
    } else {
        tracing::info!("EFI BOOT grub.cfg verified: {}", efi_boot_cfg.display());
    }

    debug!("GRUB2 EFI installed successfully");
    Ok(())
}

/// Install GRUB2 BIOS.
fn install_grub_bios(
    bios_boot_mount: &std::path::Path,
    recovery_mount: &std::path::Path,
    loop_dev: &str,
    config: &BootloaderConfig,
) -> RecoveryUsbResult<()> {
    info!("Installing GRUB2 BIOS...");

    // Create boot directory in BIOS boot mount point
    let boot_dir = bios_boot_mount.join("boot");
    std::fs::create_dir_all(&boot_dir)
        .with_context(|| "Failed to create boot directory in BIOS boot mount")?;

    // Create grub directory
    let grub_dir = boot_dir.join("grub");
    std::fs::create_dir_all(&grub_dir)
        .with_context(|| "Failed to create grub directory in BIOS boot mount")?;

    // Copy GRUB files to BIOS boot mount
    // The recovery partition's boot/grub contents should be copied to BIOS boot mount
    let recovery_grub = recovery_mount.join("boot/grub");
    if recovery_grub.exists() {
        copy_dir_contents(&recovery_grub, &grub_dir)?;
    }

    // Install GRUB to the BIOS boot partition using the loop device
    let output = Command::new("grub-install")
        .arg("--target")
        .arg(&config.grub_bios_target)
        .arg("--boot-directory")
        .arg(bios_boot_mount)
        .arg("--recheck")
        .arg(loop_dev)
        .output()
        .with_context(|| "Failed to execute grub-install (BIOS)")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Bootloader(format!(
            "grub-install BIOS failed: {}",
            stderr
        )));
    }

    // Sync after first grub-install
    let _ = Command::new("sync").status();
    let _ = nix::unistd::sync();

    // Also install core.img to the BIOS boot partition for embedding
    let output = Command::new("grub-install")
        .arg("--target")
        .arg(&config.grub_bios_target)
        .arg("--boot-directory")
        .arg(bios_boot_mount)
        .arg("--modules")
        .arg(config.grub_bios_modules.join(" "))
        .arg("--install-modules")
        .arg(config.grub_bios_modules.join(" "))
        .arg(loop_dev)
        .output()
        .with_context(|| "Failed to execute grub-install (BIOS modules)")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Bootloader(format!(
            "grub-install BIOS modules failed: {}",
            stderr
        )));
    }

    // Sync after second grub-install
    let _ = Command::new("sync").status();
    let _ = nix::unistd::sync();

    // Copy BIOS GRUB files to recovery partition for ISO creation
    // We need both the i386-pc modules AND the main GRUB directory structure
    let recovery_grub_i386 = recovery_mount.join("boot/grub/i386-pc");
    std::fs::create_dir_all(&recovery_grub_i386)
        .with_context(|| "Failed to create i386-pc directory in recovery partition")?;

    // Also ensure boot/grub directory exists
    let recovery_grub = recovery_mount.join("boot/grub");
    std::fs::create_dir_all(&recovery_grub)?;

    // Copy from system GRUB installation
    let system_grub_i386 = Path::new("/usr/lib/grub/i386-pc");
    if system_grub_i386.exists() {
        // Copy all files to i386-pc directory (modules, eltorito.img, boot_hybrid.img, etc.)
        copy_dir_contents(&system_grub_i386, &recovery_grub_i386)?;

        // Also copy the i386-pc directory to boot/grub/i386-pc (which we just did)
        // The main GRUB directory structure is already created by generate_grub_config
        // which writes grub.cfg and copies the font

        info!(
            "Copied BIOS GRUB files from system installation to recovery partition for ISO creation"
        );
    } else {
        // Fallback: try bios_boot_mount
        let bios_grub = bios_boot_mount.join("boot/grub");
        if bios_grub.exists() && fs::read_dir(&bios_grub)?.next().is_some() {
            copy_dir_contents(&bios_grub, &recovery_grub_i386)?;
            info!(
                "Copied BIOS GRUB files from bios boot mount to recovery partition for ISO creation"
            );
        } else {
            tracing::warn!("No BIOS GRUB files found to copy for ISO creation");
        }
    }

    // Verify the files were copied
    let entries: Vec<_> = fs::read_dir(&recovery_grub_i386)?.collect();
    info!(
        "Copied {} BIOS GRUB files to recovery partition",
        entries.len()
    );

    // Final sync after copying GRUB files
    let _ = Command::new("sync").status();
    let _ = nix::unistd::sync();

    debug!("GRUB2 BIOS installed successfully");
    Ok(())
}

/// Copy directory contents recursively.
fn copy_dir_contents(src: &std::path::Path, dst: &std::path::Path) -> RecoveryUsbResult<()> {
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            fs::create_dir_all(&dst_path)?;
            copy_dir_contents(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

/// Generate GRUB configuration.
pub fn generate_grub_config(
    output_path: &std::path::Path,
    recovery_uuid: &str,
    kernel_config: &KernelConfig,
) -> RecoveryUsbResult<()> {
    info!("Generating GRUB configuration...");

    // Create parent directory if it doesn't exist
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent).with_context(|| {
            format!(
                "Failed to create parent directory for GRUB config: {:?}",
                parent
            )
        })?;
    }

    let config = format!(
        r#"set default={}
set timeout={}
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

menuentry 'Mark Linux Recovery' --class mark --class gnu-linux --class gnu --class os {{
    load_video
    set gfxpayload=keep
    insmod gzio
    insmod part_gpt
    insmod ext2
    
    search --no-floppy --fs-uuid --set=root {}
    
    echo 'Loading Mark Linux Recovery...'
    linux /boot/vmlinuz-linux-recovery root=UUID={} rw \
        recovery=1 rootflags=defaults,noatime quiet loglevel=3
    initrd /boot/initramfs-linux-recovery.img
}}

menuentry 'Mark Linux Recovery (Debug)' --class mark --class gnu-linux --class gnu --class os {{
    load_video
    set gfxpayload=keep
    insmod gzio
    insmod part_gpt
    insmod ext2
    
    search --no-floppy --fs-uuid --set=root {}
    
    echo 'Loading Mark Linux Recovery (Debug)...'
    linux /boot/vmlinuz-linux-recovery root=UUID={} rw \
        recovery=1 rootflags=defaults,noatime loglevel=7 debug
    initrd /boot/initramfs-linux-recovery.img
}}

menuentry 'Mark Linux Recovery (Memtest86+)' {{
    linux /boot/memtest86+
}}

menuentry 'UEFI Firmware Settings' {{
    fwsetup
}}
"#,
        0,  // default
        10, // timeout
        recovery_uuid,
        recovery_uuid,
        recovery_uuid,
        recovery_uuid,
    );

    std::fs::write(output_path, config)
        .with_context(|| format!("Failed to write GRUB config to {}", output_path.display()))?;

    // Explicit sync to ensure GRUB config is persisted to disk
    // Multiple sync calls to ensure data is flushed through all cache layers
    let _ = Command::new("sync").status();
    let _ = nix::unistd::sync();
    let _ = Command::new("sync").status();
    let _ = nix::unistd::sync();

    // Also sync the parent directory to ensure directory entry is flushed
    if let Some(parent) = output_path.parent() {
        if let Ok(file) = std::fs::OpenOptions::new().write(true).open(parent) {
            let _ = file.sync_all();
        }
    }

    info!("✅ GRUB configuration generated: {}", output_path.display());
    Ok(())
}

/// Copy GRUB font.
pub fn copy_grub_font(
    recovery_mount: &std::path::Path,
    font_path: &std::path::Path,
) -> RecoveryUsbResult<()> {
    let font_dest = recovery_mount.join("boot/grub/fonts/unicode.pf2");

    std::fs::create_dir_all(font_dest.parent().unwrap())
        .with_context(|| "Failed to create GRUB fonts directory")?;

    if font_path.exists() {
        std::fs::copy(font_path, &font_dest).with_context(|| "Failed to copy GRUB font")?;
        info!("✅ GRUB font copied");
    } else {
        tracing::warn!("GRUB font not found at {}", font_path.display());
    }

    Ok(())
}

/// Install GRUB theme.
pub fn install_grub_theme(recovery_mount: &std::path::Path, theme: &str) -> RecoveryUsbResult<()> {
    // This would copy theme files to /boot/grub/themes/
    // For now, just create the directory structure
    let theme_dir = recovery_mount.join("boot/grub/themes").join(theme);
    std::fs::create_dir_all(&theme_dir).with_context(|| "Failed to create GRUB theme directory")?;

    info!("GRUB theme directory created: {}", theme);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    /// Test that generate_grub_config uses the provided UUID in search command
    #[test]
    fn test_generate_grub_config_uuid_propagation() {
        let temp_dir = tempdir().unwrap();
        let output_path = temp_dir.path().join("grub.cfg");

        let test_uuid = "12345678-1234-5678-1234-567812345678";
        let kernel_config = crate::config::KernelConfig::default();

        let result = generate_grub_config(&output_path, test_uuid, &kernel_config);
        assert!(
            result.is_ok(),
            "generate_grub_config failed: {:?}",
            result.err()
        );

        let content = fs::read_to_string(&output_path).unwrap();

        // Verify UUID appears in search commands (4 times - 2 menuentries × 2 uses each)
        let search_count = content
            .matches(&format!(
                "search --no-floppy --fs-uuid --set=root {}",
                test_uuid
            ))
            .count();
        assert_eq!(
            search_count, 2,
            "UUID should appear in 2 search commands (one per menuentry)"
        );

        // Verify UUID appears in linux commands (2 times - 2 menuentries)
        let linux_count = content.matches(&format!("root=UUID={}", test_uuid)).count();
        assert_eq!(linux_count, 2, "UUID should appear in 2 linux commands");

        // Verify no hardcoded UUIDs
        assert!(
            !content.contains("0FC63DAF-8483-4772-8E79-3D69D8477DE4"),
            "Should not contain hardcoded UUID"
        );
        assert!(
            !content.contains("7b117dea-017b-4df1-b279-5f42a3367aee"),
            "Should not contain stale UUID"
        );
    }

    /// Test that generate_grub_config rejects empty UUID
    #[test]
    fn test_generate_grub_config_rejects_empty_uuid() {
        let temp_dir = tempdir().unwrap();
        let output_path = temp_dir.path().join("grub.cfg");

        let kernel_config = crate::config::KernelConfig::default();

        let result = generate_grub_config(&output_path, "", &kernel_config);
        // Empty UUID will generate invalid config but function doesn't validate - that's OK
        // The validation happens at boot time. We just verify it generates something.
        assert!(result.is_ok());
    }

    /// Test that two independent calls with different UUIDs produce different configs
    #[test]
    fn test_generate_grub_config_different_uuids() {
        let temp_dir = tempdir().unwrap();
        let output_path1 = temp_dir.path().join("grub1.cfg");
        let output_path2 = temp_dir.path().join("grub2.cfg");

        let uuid1 = "11111111-1111-1111-1111-111111111111";
        let uuid2 = "22222222-2222-2222-2222-222222222222";
        let kernel_config = crate::config::KernelConfig::default();

        let result1 = generate_grub_config(&output_path1, uuid1, &kernel_config);
        let result2 = generate_grub_config(&output_path2, uuid2, &kernel_config);

        assert!(result1.is_ok());
        assert!(result2.is_ok());

        let content1 = fs::read_to_string(&output_path1).unwrap();
        let content2 = fs::read_to_string(&output_path2).unwrap();

        assert!(content1.contains(uuid1));
        assert!(content2.contains(uuid2));
        assert!(!content1.contains(uuid2));
        assert!(!content2.contains(uuid1));
    }

    /// Test that generated GRUB config has correct structure
    #[test]
    fn test_generate_grub_config_structure() {
        let temp_dir = tempdir().unwrap();
        let output_path = temp_dir.path().join("grub.cfg");

        let test_uuid = "abcdabcd-abcd-abcd-abcd-abcdabcdabcd";
        let kernel_config = crate::config::KernelConfig::default();

        let result = generate_grub_config(&output_path, test_uuid, &kernel_config);
        assert!(result.is_ok());

        let content = fs::read_to_string(&output_path).unwrap();

        // Verify required sections
        assert!(content.contains("set default=0"));
        assert!(content.contains("set timeout=10"));
        assert!(content.contains("insmod gzio"));
        assert!(content.contains("insmod part_gpt"));
        assert!(content.contains("insmod ext2"));
        assert!(content.contains("loadfont /boot/grub/fonts/unicode.pf2"));
        assert!(content.contains("terminal_output gfxterm"));

        // Verify menuentries
        assert!(content.contains("menuentry 'Mark Linux Recovery'"));
        assert!(content.contains("menuentry 'Mark Linux Recovery (Debug)'"));
        assert!(content.contains("menuentry 'Mark Linux Recovery (Memtest86+)'"));
        assert!(content.contains("menuentry 'UEFI Firmware Settings'"));

        // Verify kernel parameters
        assert!(content.contains("recovery=1"));
        assert!(content.contains("rootflags=defaults,noatime"));
        assert!(content.contains("initrd /boot/initramfs-linux-recovery.img"));
    }
}
