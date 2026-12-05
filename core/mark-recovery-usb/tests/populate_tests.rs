//! Populate tests for mark-recovery-usb.

use mark_recovery_usb::config::{BootloaderConfig, FilesystemConfig, PopulationConfig};
use mark_recovery_usb::populate;
use std::fs;
use std::path::Path;
use tempfile::tempdir;

#[test]
fn test_populate_creates_directory_structure() {
    let temp_dir = tempdir().unwrap();
    let recovery_mount = temp_dir.path();

    let population_config = PopulationConfig::default();
    let bootloader_config = BootloaderConfig::default();
    let filesystem_config = FilesystemConfig::default();

    populate::populate_recovery_partition(
        recovery_mount,
        &population_config,
        &bootloader_config,
        &filesystem_config,
    )
    .unwrap();

    // Check essential directories exist
    assert!(recovery_mount.join("bin").exists());
    assert!(recovery_mount.join("sbin").exists());
    assert!(recovery_mount.join("lib").exists());
    assert!(recovery_mount.join("lib64").exists());
    assert!(recovery_mount.join("etc").exists());
    assert!(recovery_mount.join("etc/systemd/system").exists());
    assert!(recovery_mount.join("etc/mark").exists());
    assert!(recovery_mount.join("usr").exists());
    assert!(recovery_mount.join("usr/bin").exists());
    assert!(recovery_mount.join("usr/sbin").exists());
    assert!(recovery_mount.join("usr/lib").exists());
    assert!(recovery_mount.join("usr/lib64").exists());
    assert!(recovery_mount.join("usr/share").exists());
    assert!(recovery_mount.join("usr/lib/mark/recovery").exists());
    assert!(recovery_mount.join("var").exists());
    assert!(recovery_mount.join("var/lib/mark").exists());
    assert!(recovery_mount.join("var/log/mark").exists());
    assert!(recovery_mount.join("var/tmp").exists());
    assert!(recovery_mount.join("var/cache").exists());
    assert!(recovery_mount.join("var/lock").exists());
    assert!(recovery_mount.join("root").exists());
    assert!(recovery_mount.join("tmp").exists());
    assert!(recovery_mount.join("sys").exists());
    assert!(recovery_mount.join("proc").exists());
    assert!(recovery_mount.join("dev").exists());
    assert!(recovery_mount.join("run").exists());
    assert!(recovery_mount.join("boot").exists());
    assert!(recovery_mount.join("boot/grub").exists());
    assert!(recovery_mount.join("boot/grub/fonts").exists());
    assert!(recovery_mount.join("boot/grub/themes").exists());
}

#[test]
fn test_populate_creates_recovery_config() {
    let temp_dir = tempdir().unwrap();
    let recovery_mount = temp_dir.path();

    let population_config = PopulationConfig::default();
    let bootloader_config = BootloaderConfig::default();
    let filesystem_config = FilesystemConfig::default();

    populate::populate_recovery_partition(
        recovery_mount,
        &population_config,
        &bootloader_config,
        &filesystem_config,
    )
    .unwrap();

    // Check recovery.toml exists and has expected content
    let recovery_toml = recovery_mount.join("etc/mark/recovery.toml");
    assert!(recovery_toml.exists());
    let content = fs::read_to_string(&recovery_toml).unwrap();
    assert!(content.contains("vg_name = \"mark-vg\""));
    assert!(content.contains("thin_pool = \"mark-pool\""));
    assert!(content.contains("origin_lv = \"lv-root\""));
    assert!(content.contains("recovery_lv = \"lv-recovery\""));
}

#[test]
fn test_populate_creates_lvm_config() {
    let temp_dir = tempdir().unwrap();
    let recovery_mount = temp_dir.path();

    let population_config = PopulationConfig::default();
    let bootloader_config = BootloaderConfig::default();
    let filesystem_config = FilesystemConfig::default();

    populate::populate_recovery_partition(
        recovery_mount,
        &population_config,
        &bootloader_config,
        &filesystem_config,
    )
    .unwrap();

    let lvm_conf = recovery_mount.join("etc/lvm/lvm.conf");
    assert!(lvm_conf.exists());
    let content = fs::read_to_string(&lvm_conf).unwrap();
    assert!(content.contains("filter = [\"a|/dev/.*|\", \"r|.*|\"]"));
    assert!(content.contains("locking_type = 1"));
    assert!(content.contains("auto_activation_volume_list = [\"mark-vg\"]"));
}

#[test]
fn test_populate_creates_fstab() {
    let temp_dir = tempdir().unwrap();
    let recovery_mount = temp_dir.path();

    let population_config = PopulationConfig::default();
    let bootloader_config = BootloaderConfig::default();
    let filesystem_config = FilesystemConfig::default();

    populate::populate_recovery_partition(
        recovery_mount,
        &population_config,
        &bootloader_config,
        &filesystem_config,
    )
    .unwrap();

    let fstab = recovery_mount.join("etc/fstab");
    assert!(fstab.exists());
    let content = fs::read_to_string(&fstab).unwrap();
    assert!(content.contains("RECOVERY_UUID"));
    assert!(content.contains("EFI_UUID"));
    assert!(content.contains("ext4"));
    assert!(content.contains("vfat"));
}

#[test]
fn test_populate_creates_mkinitcpio_config() {
    let temp_dir = tempdir().unwrap();
    let recovery_mount = temp_dir.path();

    let population_config = PopulationConfig::default();
    let bootloader_config = BootloaderConfig::default();
    let filesystem_config = FilesystemConfig::default();

    populate::populate_recovery_partition(
        recovery_mount,
        &population_config,
        &bootloader_config,
        &filesystem_config,
    )
    .unwrap();

    let mkinitcpio = recovery_mount.join("etc/mkinitcpio.conf.recovery");
    assert!(mkinitcpio.exists());
    let content = fs::read_to_string(&mkinitcpio).unwrap();
    assert!(content.contains("MODULES=(dm_mod dm_snapshot dm_thin_pool"));
    assert!(content.contains("BINARIES=(lvm lvconvert lvchange"));
    assert!(
        content
            .contains("HOOKS=(base udev autodetect modconf block lvm2 filesystems keyboard fsck)")
    );
}

#[test]
fn test_populate_creates_recovery_scripts() {
    let temp_dir = tempdir().unwrap();
    let recovery_mount = temp_dir.path();

    let population_config = PopulationConfig::default();
    let bootloader_config = BootloaderConfig::default();
    let filesystem_config = FilesystemConfig::default();

    populate::populate_recovery_partition(
        recovery_mount,
        &population_config,
        &bootloader_config,
        &filesystem_config,
    )
    .unwrap();

    let setup_sh = recovery_mount.join("usr/lib/mark/recovery/setup.sh");
    let rollback_sh = recovery_mount.join("usr/lib/mark/recovery/rollback.sh");
    let diagnose_sh = recovery_mount.join("usr/lib/mark/recovery/diagnose.sh");

    assert!(setup_sh.exists());
    assert!(rollback_sh.exists());
    assert!(diagnose_sh.exists());

    // Check script content
    let setup_content = fs::read_to_string(&setup_sh).unwrap();
    assert!(setup_content.contains("mount --bind /run/mark/snapshots"));
    assert!(setup_content.contains("mount /dev/mapper/mark-backup"));
    assert!(setup_content.contains("systemctl start dmeventd"));
    assert!(setup_content.contains("hostnamectl set-hostname mark-recovery"));

    let rollback_content = fs::read_to_string(&rollback_sh).unwrap();
    assert!(rollback_content.contains("mark-recovery rollback execute"));
    assert!(rollback_content.contains("--auth-token"));
    assert!(rollback_content.contains("--reason"));
    assert!(rollback_content.contains("--json"));

    let diagnose_content = fs::read_to_string(&diagnose_sh).unwrap();
    assert!(diagnose_content.contains("mark-recovery snapshot list"));
    assert!(diagnose_content.contains("mark-recovery rollback list"));
    assert!(diagnose_content.contains("mark-recovery diagnose pool"));
    assert!(diagnose_content.contains("mark-recovery diagnose vg"));
    assert!(diagnose_content.contains("mark-recovery diagnose journal"));
    assert!(diagnose_content.contains("jq -s '.'"));
}

#[test]
fn test_populate_creates_systemd_units() {
    let temp_dir = tempdir().unwrap();
    let recovery_mount = temp_dir.path();

    let population_config = PopulationConfig::default();
    let bootloader_config = BootloaderConfig::default();
    let filesystem_config = FilesystemConfig::default();

    populate::populate_recovery_partition(
        recovery_mount,
        &population_config,
        &bootloader_config,
        &filesystem_config,
    )
    .unwrap();

    let service_file = recovery_mount.join("etc/systemd/system/mark-recovery-setup.service");
    assert!(service_file.exists());
    let content = fs::read_to_string(&service_file).unwrap();
    assert!(content.contains("Description=Mark Recovery Environment Setup"));
    assert!(content.contains("ExecStart=/usr/lib/mark/recovery/setup.sh"));
    assert!(content.contains("RemainAfterExit=yes"));
    assert!(content.contains("WantedBy=multi-user.target"));
}

#[test]
fn test_populate_creates_readme() {
    let temp_dir = tempdir().unwrap();
    let recovery_mount = temp_dir.path();

    let population_config = PopulationConfig::default();
    let bootloader_config = BootloaderConfig::default();
    let filesystem_config = FilesystemConfig::default();

    populate::populate_recovery_partition(
        recovery_mount,
        &population_config,
        &bootloader_config,
        &filesystem_config,
    )
    .unwrap();

    let readme = recovery_mount.join("README.txt");
    assert!(readme.exists());
    let content = fs::read_to_string(&readme).unwrap();
    assert!(content.contains("Mark Linux Recovery USB"));
    assert!(content.contains("mark-recovery --help"));
}

#[test]
fn test_population_config_defaults() {
    let config = PopulationConfig::default();
    assert!(config.binaries.contains(&"lvm".to_string()));
    assert!(config.binaries.contains(&"restic".to_string()));
    assert!(config.binaries.contains(&"jq".to_string()));
    assert!(config.libraries.contains(&"libc.so.6".to_string()));
    assert!(
        config
            .libraries
            .contains(&"libdevmapper.so.1.02".to_string())
    );
    assert!(config.scripts.contains(&"setup.sh".to_string()));
    assert!(config.scripts.contains(&"rollback.sh".to_string()));
    assert!(config.scripts.contains(&"diagnose.sh".to_string()));
}
