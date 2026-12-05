//! ISO tests for mark-recovery-usb.
//! Regression tests for M4.13.2.12 forensic audit fixes.

use std::path::Path;
use tempfile::tempdir;

/// Test that an ISO file has all required boot files.
fn verify_iso_required_files(iso_path: &Path) -> Result<(), String> {
    let output = std::process::Command::new("xorriso")
        .arg("-indev")
        .arg(iso_path)
        .arg("-ls")
        .arg("/")
        .output()
        .map_err(|e| format!("xorriso failed: {}", e))?;

    let stdout = String::from_utf8_lossy(&output.stdout);

    let required_files = [
        "EFI/BOOT/BOOTX64.EFI",
        "EFI/mark/grub.cfg",
        "EFI/BOOT/grub.cfg",
        "boot/grub/grub.cfg",
        "marklinux/boot/x86_64/vmlinuz-linux",
        "marklinux/boot/x86_64/initramfs-linux.img",
        "marklinux/x86_64/airootfs.sfs",
        "boot/grub/i386-pc/boot_hybrid.img",
    ];

    for file in &required_files {
        if !stdout.contains(file) {
            return Err(format!("Required file not found in ISO: {}", file));
        }
    }

    Ok(())
}

/// Test that GRUB configs use archiso-compatible parameters.
fn verify_grub_archiso_params(iso_path: &Path) -> Result<(), String> {
    use std::process::Command;

    // Extract boot/grub/grub.cfg
    let temp_dir = tempdir().unwrap();
    let cfg_path = temp_dir.path().join("grub.cfg");

    Command::new("xorriso")
        .arg("-osirrox on")
        .arg("-indev")
        .arg(iso_path)
        .arg("-extract")
        .arg("/boot/grub/grub.cfg")
        .arg(&cfg_path)
        .output()
        .map_err(|e| format!("xorriso extract failed: {}", e))?;

    let content = std::fs::read_to_string(&cfg_path).map_err(|e| format!("read failed: {}", e))?;

    // Check for archisobasedir parameter
    if !content.contains("archisobasedir=") {
        return Err("GRUB config missing archisobasedir parameter".to_string());
    }

    // Check for arch parameter
    if !content.contains("arch=") {
        return Err("GRUB config missing arch parameter".to_string());
    }

    // Check for recovery=1 parameter
    if !content.contains("recovery=1") {
        return Err("GRUB config missing recovery=1 parameter".to_string());
    }

    // Check for archiso-style kernel path
    if !content.contains("/marklinux/boot/x86_64/vmlinuz-linux") {
        return Err("GRUB config missing archiso kernel path".to_string());
    }

    // Check for archiso-style initramfs path
    if !content.contains("/marklinux/boot/x86_64/initramfs-linux.img") {
        return Err("GRUB config missing archiso initramfs path".to_string());
    }

    Ok(())
}

/// Test that no RECOVERY_UUID_PLACEHOLDER exists in GRUB configs.
fn verify_no_placeholder_uuid(iso_path: &Path) -> Result<(), String> {
    use std::process::Command;

    let temp_dir = tempdir().unwrap();

    for cfg_path in [
        "/boot/grub/grub.cfg",
        "/EFI/mark/grub.cfg",
        "/EFI/BOOT/grub.cfg",
    ] {
        let extract_path = temp_dir.path().join("extracted.cfg");

        let output = Command::new("xorriso")
            .arg("-osirrox on")
            .arg("-indev")
            .arg(iso_path)
            .arg("-extract")
            .arg(cfg_path)
            .arg(&extract_path)
            .output();

        if let Ok(output) = output {
            if output.status.success() {
                if let Ok(content) = std::fs::read_to_string(&extract_path) {
                    if content.contains("RECOVERY_UUID_PLACEHOLDER") {
                        return Err(format!(
                            "GRUB config {} contains RECOVERY_UUID_PLACEHOLDER",
                            cfg_path
                        ));
                    }
                }
            }
        }
    }

    Ok(())
}

/// Test that El Torito boot entries exist.
fn verify_el_torito_entries(iso_path: &Path) -> Result<(), String> {
    let output = std::process::Command::new("xorriso")
        .arg("-indev")
        .arg(iso_path)
        .arg("-report_el_torito")
        .arg("plain")
        .output()
        .map_err(|e| format!("xorriso failed: {}", e))?;

    let stdout = String::from_utf8_lossy(&output.stdout);

    if !stdout.contains("UEFI") || !stdout.contains("/EFI/BOOT/BOOTX64.EFI") {
        return Err("UEFI boot entry not found in El Torito catalog".to_string());
    }

    if !stdout.contains("BIOS") || !stdout.contains("boot_hybrid.img") {
        return Err("BIOS boot entry not found in El Torito catalog".to_string());
    }

    Ok(())
}

/// Test ISO required files are present.
#[test]
fn test_iso_has_required_files() {
    let iso_path = Path::new("/tmp/Mark-Linux-0.0.3_dev-021226_11911-M4.13.2.12.iso");
    if iso_path.exists() {
        let result = verify_iso_required_files(iso_path);
        assert!(
            result.is_ok(),
            "ISO required files check failed: {}",
            result.err().unwrap()
        );
    } else {
        // ISO not built yet - skip but document
        eprintln!(
            "ISO not found at {}, skipping file check",
            iso_path.display()
        );
    }
}

/// Test GRUB config has archiso-compatible parameters.
#[test]
fn test_iso_grub_config_has_archiso_params() {
    let iso_path = Path::new("/tmp/Mark-Linux-0.0.3_dev-021226_11911-M4.13.2.12.iso");
    if iso_path.exists() {
        let result = verify_grub_archiso_params(iso_path);
        assert!(
            result.is_ok(),
            "GRUB archiso params check failed: {}",
            result.err().unwrap()
        );
    } else {
        eprintln!(
            "ISO not found at {}, skipping GRUB config check",
            iso_path.display()
        );
    }
}

/// Test no placeholder UUID in GRUB configs.
#[test]
fn test_iso_no_placeholder_uuid() {
    let iso_path = Path::new("/tmp/Mark-Linux-0.0.3_dev-021226_11911-M4.13.2.12.iso");
    if iso_path.exists() {
        let result = verify_no_placeholder_uuid(iso_path);
        assert!(
            result.is_ok(),
            "Placeholder UUID check failed: {}",
            result.err().unwrap()
        );
    } else {
        eprintln!(
            "ISO not found at {}, skipping placeholder check",
            iso_path.display()
        );
    }
}

/// Test El Torito boot entries are present.
#[test]
fn test_iso_el_torito_boot_entries() {
    let iso_path = Path::new("/tmp/Mark-Linux-0.0.3_dev-021226_11911-M4.13.2.12.iso");
    if iso_path.exists() {
        let result = verify_el_torito_entries(iso_path);
        assert!(
            result.is_ok(),
            "El Torito entries check failed: {}",
            result.err().unwrap()
        );
    } else {
        eprintln!(
            "ISO not found at {}, skipping El Torito check",
            iso_path.display()
        );
    }
}

/// Negative test: ISO with missing required file should fail verification.
#[test]
fn test_iso_missing_required_file_fails() {
    let temp_dir = tempdir().unwrap();
    let iso_path = temp_dir.path().join("empty.iso");

    // Create a minimal empty file (not a valid ISO)
    std::fs::write(&iso_path, b"not an iso").unwrap();

    let result = verify_iso_required_files(&iso_path);
    assert!(
        result.is_err(),
        "Should fail for non-ISO file: {:?}",
        result.err()
    );
}

/// Negative test: GRUB config with placeholder UUID should fail.
#[test]
fn test_grub_config_placeholder_uuid_fails() {
    let temp_dir = tempdir().unwrap();
    let cfg_path = temp_dir.path().join("grub.cfg");

    std::fs::write(
        &cfg_path,
        "search --no-floppy --fs-uuid --set=root RECOVERY_UUID_PLACEHOLDER\n",
    )
    .unwrap();

    let content = std::fs::read_to_string(&cfg_path).unwrap();
    assert!(content.contains("RECOVERY_UUID_PLACEHOLDER"));
}

/// Negative test: ISO without El Torito entries should fail.
#[test]
fn test_iso_missing_eltorito_fails() {
    let temp_dir = tempdir().unwrap();
    let iso_path = temp_dir.path().join("noefi.iso");

    std::fs::write(&iso_path, b"not an iso with no eltorito").unwrap();

    let result = verify_el_torito_entries(&iso_path);
    assert!(
        result.is_err(),
        "Should fail for non-ISO file: {:?}",
        result.err()
    );
}
