//! Regression tests for the M4.14.3.3.2.11 live-initramfs repair.
//!
//! The failing `.10` ISO shipped a hand-rolled initramfs without `losetup`,
//! without `/mnt`, and without the shared libraries needed by `mount`,
//! `lsblk`, and `umount`. It could never find `airootfs.sfs`; the emergency
//! shell then exited 0 as PID 1. These tests guard the Arch-native
//! mkinitcpio replacement.

use mark_recovery_usb::live_initramfs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::tempdir;

const M4_14_3_3_2_11_ISO: &str =
    "/mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.11.iso";

#[test]
fn validate_rejects_missing_initramfs() {
    let temp = tempdir().unwrap();
    let error = live_initramfs::validate_live_initramfs_layout(&temp.path().join("missing.img"))
        .unwrap_err();
    assert!(error.to_string().contains("Initramfs not found"));
}

#[test]
fn generate_rejects_missing_squashfs_without_creating_output() {
    let temp = tempdir().unwrap();
    let output = temp.path().join(live_initramfs::INITRAMFS_FILENAME);

    let error = live_initramfs::generate_live_initramfs(
        Path::new("/nonexistent/airootfs.sfs"),
        "7.3.6-arch1-1",
        &output,
    )
    .unwrap_err();

    assert!(error.to_string().contains("Live rootfs squashfs not found"));
    assert!(!output.exists());
}

#[test]
fn list_rejects_non_initramfs_file() {
    let temp = tempdir().unwrap();
    let image = temp.path().join("not-an-initramfs.img");
    std::fs::write(&image, b"this is not a cpio archive").unwrap();

    let error = live_initramfs::list_initramfs_entries(&image).unwrap_err();
    assert!(
        error.to_string().contains("Could not locate"),
        "unexpected error: {}",
        error
    );
}

/// Full generation against a real extracted live rootfs.
///
/// Set `MARK_LIVE_ROOTFS_DIR` to an extracted airootfs and
/// `MARK_LIVE_TEST_SQUASHFS` to the matching airootfs.sfs to enable it.
#[test]
fn generate_and_validate_with_real_live_rootfs() {
    let (Ok(rootfs), Ok(squashfs)) = (
        std::env::var("MARK_LIVE_ROOTFS_DIR"),
        std::env::var("MARK_LIVE_TEST_SQUASHFS"),
    ) else {
        eprintln!(
            "Skipping real live-initramfs generation: set MARK_LIVE_ROOTFS_DIR and \
             MARK_LIVE_TEST_SQUASHFS to enable it"
        );
        return;
    };
    if !Path::new(&rootfs).join("usr/bin/mkinitcpio").is_file() {
        eprintln!("Skipping: {} has no usr/bin/mkinitcpio", rootfs);
        return;
    }

    let kernel_version = detect_kernel_version(Path::new(&rootfs));
    let temp = tempdir().unwrap();
    let output = temp.path().join(live_initramfs::INITRAMFS_FILENAME);

    live_initramfs::generate_live_initramfs(Path::new(&squashfs), &kernel_version, &output)
        .expect("live initramfs generation failed");
    live_initramfs::validate_live_initramfs_layout(&output).expect("layout validation failed");

    let entries = live_initramfs::list_initramfs_entries(&output).unwrap();
    assert!(entries.iter().any(|entry| entry == "init"));
    assert!(entries.iter().any(|entry| entry == "hooks/marklinux"));
    assert!(entries.iter().any(|entry| entry == "usr/bin/losetup"));
    assert!(entries.iter().any(|entry| entry == "usr/bin/mount"));
    assert!(
        entries
            .iter()
            .any(|entry| entry.ends_with("kernel/fs/squashfs/squashfs.ko.zst"))
    );
}

/// Artifact-level validation of the built `.11` ISO when it is present.
#[test]
fn built_iso_contains_live_initramfs_and_dual_console_grub() {
    let iso = Path::new(M4_14_3_3_2_11_ISO);
    if !iso.is_file() {
        eprintln!("Skipping: {} is not built yet", iso.display());
        return;
    }

    let temp = tempdir().unwrap();
    let initramfs = temp.path().join(live_initramfs::INITRAMFS_FILENAME);
    extract_iso_file(
        iso,
        "/marklinux/boot/x86_64/initramfs-linux.img",
        &initramfs,
    );

    live_initramfs::validate_live_initramfs_layout(&initramfs)
        .expect("built ISO initramfs layout is invalid");

    let grub_cfg = temp.path().join("grub.cfg");
    extract_iso_file(iso, "/boot/grub/grub.cfg", &grub_cfg);
    let grub = std::fs::read_to_string(&grub_cfg).unwrap();

    assert!(grub.contains("archisosearchfilename=/marklinux/x86_64/airootfs.sfs"));
    assert!(grub.contains("console=ttyS0,115200 console=tty0"));
    assert!(grub.contains("init=/sbin/init"));
    assert!(grub.contains("terminal_output --append serial"));
}

fn detect_kernel_version(rootfs: &Path) -> String {
    let modules = rootfs.join("usr/lib/modules");
    let mut versions: Vec<String> = std::fs::read_dir(&modules)
        .unwrap_or_else(|error| panic!("failed to read {}: {}", modules.display(), error))
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    versions.sort();
    versions
        .pop()
        .unwrap_or_else(|| panic!("no kernel modules found in {}", modules.display()))
}

fn extract_iso_file(iso: &Path, entry: &str, destination: &Path) {
    let output = Command::new("xorriso")
        .args(["-osirrox", "on", "-indev"])
        .arg(iso)
        .arg("-extract")
        .arg(entry)
        .arg(destination)
        .output()
        .expect("failed to execute xorriso");
    assert!(
        output.status.success(),
        "xorriso failed to extract {}: {}",
        entry,
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(destination.is_file(), "{} was not extracted", entry);
}
