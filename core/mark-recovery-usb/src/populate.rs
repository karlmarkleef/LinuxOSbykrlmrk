//! Recovery partition population.

use crate::config::{BootloaderConfig, FilesystemConfig, PopulationConfig};
use crate::error::{RecoveryUsbError, RecoveryUsbResult};
use anyhow::Context;
use mark_recovery::config::RecoveryConfig;
use std::fs;
use std::path::Path;
use std::process::Command;
use tracing::{debug, info};

/// Populate the recovery partition with tools, configs, and scripts.
pub fn populate_recovery_partition(
    recovery_mount: &std::path::Path,
    population_config: &PopulationConfig,
    bootloader_config: &BootloaderConfig,
    filesystem_config: &FilesystemConfig,
) -> RecoveryUsbResult<()> {
    info!(
        "Populating recovery partition at: {}",
        recovery_mount.display()
    );

    create_directory_structure(recovery_mount)?;
    install_binaries(recovery_mount, population_config)?;
    install_libraries(recovery_mount, population_config)?;
    install_config(recovery_mount)?;
    install_scripts(recovery_mount, population_config)?;
    install_mark_recovery_cli(recovery_mount)?;
    install_systemd_units(recovery_mount)?;
    install_grub_assets(recovery_mount, &BootloaderConfig::default())?;
    install_memtest(recovery_mount, population_config)?;
    create_symlinks(recovery_mount)?;
    copy_documentation(recovery_mount, population_config)?;
    write_readme(recovery_mount)?;

    info!("✅ Recovery partition populated");
    Ok(())
}

/// Create directory structure.
fn create_directory_structure(root: &std::path::Path) -> RecoveryUsbResult<()> {
    let dirs = [
        "bin",
        "sbin",
        "lib",
        "lib64",
        "etc",
        "etc/systemd/system",
        "etc/mark",
        "etc/lvm",
        "usr",
        "usr/bin",
        "usr/sbin",
        "usr/lib",
        "usr/lib64",
        "usr/share",
        "usr/lib/mark/recovery",
        "var",
        "var/lib/mark",
        "var/log/mark",
        "var/tmp",
        "var/cache",
        "var/lock",
        "root",
        "tmp",
        "sys",
        "proc",
        "dev",
        "run",
        "boot",
        "boot/grub",
        "boot/grub/fonts",
        "boot/grub/themes",
    ];

    for dir in dirs {
        fs::create_dir_all(root.join(dir))
            .with_context(|| format!("Failed to create directory: {}", dir))?;
    }

    Ok(())
}

/// Install static binaries using cp command for WSL persistence.
/// Uses which() to find binaries, with absolute path fallbacks for critical tools.
fn install_binaries(root: &std::path::Path, config: &PopulationConfig) -> RecoveryUsbResult<()> {
    info!("Installing static binaries...");

    for bin in &config.binaries {
        let src = which(bin).or_else(|| fallback_path(bin));
        if let Some(src_path) = src {
            let dest = if src_path.to_string_lossy().contains("/sbin/") {
                root.join("sbin").join(bin)
            } else {
                root.join("usr/bin").join(bin)
            };

            let output = Command::new("cp")
                .arg(&src_path)
                .arg(&dest)
                .output()
                .with_context(|| {
                    format!("Failed to execute cp for {} to {}", bin, dest.display())
                })?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                debug!("Failed to copy {}: {}", bin, stderr);
            }
        } else {
            tracing::warn!("Binary not found: {}", bin);
        }
    }

    // Also copy mark-recovery if available
    if let Some(mark_recovery) = which("mark-recovery").or_else(|| fallback_path("mark-recovery")) {
        let dest = root.join("usr/bin/mark-recovery");
        let output = Command::new("cp")
            .arg(&mark_recovery)
            .arg(&dest)
            .output()
            .with_context(|| {
                format!(
                    "Failed to execute cp for mark-recovery to {}",
                    dest.display()
                )
            })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            debug!("Failed to copy mark-recovery: {}", stderr);
        }
    } else {
        tracing::warn!("mark-recovery binary not found in PATH or common locations");
    }

    Ok(())
}

/// Find binary in PATH with absolute path fallbacks for critical tools.
fn which(bin: &str) -> Option<std::path::PathBuf> {
    std::env::var("PATH").ok().and_then(|path| {
        path.split(':').find_map(|dir| {
            let full = std::path::Path::new(dir).join(bin);
            if full.exists() && is_executable(&full) {
                Some(full)
            } else {
                None
            }
        })
    })
}

/// Try common absolute paths for a binary when which() fails.
fn fallback_path(bin: &str) -> Option<std::path::PathBuf> {
    let common_paths = [
        format!("/usr/sbin/{}", bin),
        format!("/usr/bin/{}", bin),
        format!("/sbin/{}", bin),
        format!("/bin/{}", bin),
    ];
    for path in &common_paths {
        let p = std::path::Path::new(path);
        if p.exists() && is_executable(p) {
            return Some(p.to_path_buf());
        }
    }
    None
}

fn is_executable(path: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(path)
            .map(|m| m.mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.extension().map(|e| e == "exe").unwrap_or(false)
    }
}

/// Install libraries using cp command for WSL persistence.
fn install_libraries(root: &std::path::Path, config: &PopulationConfig) -> RecoveryUsbResult<()> {
    info!("Installing libraries...");

    let lib_dirs = [
        "/lib/x86_64-linux-gnu",
        "/usr/lib/x86_64-linux-gnu",
        "/lib",
        "/usr/lib",
        "/lib64",
    ];

    for lib in &config.libraries {
        for lib_dir in &lib_dirs {
            let src = std::path::Path::new(lib_dir).join(lib);
            if src.exists() {
                let dest_dirs = [root.join("lib"), root.join("lib64"), root.join("usr/lib")];
                for dest_dir in &dest_dirs {
                    let output = Command::new("cp")
                        .arg(&src)
                        .arg(dest_dir.join(lib))
                        .output()
                        .with_context(|| {
                            format!("Failed to execute cp for {} to {}", lib, dest_dir.display())
                        })?;
                    if !output.status.success() {
                        let stderr = String::from_utf8_lossy(&output.stderr);
                        debug!(
                            "Failed to copy {} to {}: {}",
                            lib,
                            dest_dir.display(),
                            stderr
                        );
                    }
                }
                break;
            }
        }
    }

    // Copy ld-linux
    for lib_dir in &lib_dirs {
        let ld_linux = std::path::Path::new(lib_dir).join("ld-linux-x86-64.so.2");
        if ld_linux.exists() {
            let output = Command::new("cp")
                .arg(&ld_linux)
                .arg(root.join("lib64/ld-linux-x86-64.so.2"))
                .output()
                .with_context(|| "Failed to execute cp for ld-linux to lib64")?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                debug!("Failed to copy ld-linux to lib64: {}", stderr);
            }

            let output = Command::new("cp")
                .arg(&ld_linux)
                .arg(root.join("lib/ld-linux-x86-64.so.2"))
                .output()
                .with_context(|| "Failed to execute cp for ld-linux to lib")?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                debug!("Failed to copy ld-linux to lib: {}", stderr);
            }
            break;
        }
    }

    Ok(())
}

/// Install configuration files.
fn install_config(root: &std::path::Path) -> RecoveryUsbResult<()> {
    info!("Installing configuration...");

    // Recovery config
    let recovery_config = r#"
[recovery]
vg_name = "mark-vg"
thin_pool = "mark-pool"
origin_lv = "lv-root"
recovery_lv = "lv-recovery"

[tools]
lvm = "/sbin/lvm"
fsck = "/sbin/fsck.ext4"
restic = "/usr/bin/restic"

[rollback]
timeout_seconds = 300
poll_interval_seconds = 5
max_retries = 3

[diagnostics]
output_dir = "/var/lib/mark/recovery/exports"
include_logs = true
include_journal = true

[backup]
default_repo = "/mnt/backup"
"#;

    fs::write(root.join("etc/mark/recovery.toml"), recovery_config.trim())
        .with_context(|| "Failed to write recovery.toml")?;

    // LVM config
    let lvm_config = r#"
# LVM configuration for recovery environment
devices {
    filter = ["a|/dev/.*|", "r|.*|"]
}
global {
    locking_type = 1
    fallback_to_clustered_locking = 1
    locking_dir = "/run/lock/lvm"
}
activation {
    auto_activation_volume_list = ["mark-vg"]
}
    "#;

    fs::write(root.join("etc/lvm/lvm.conf"), lvm_config.trim())
        .with_context(|| "Failed to write lvm.conf")?;

    // fstab
    let fstab = r#"
# Recovery fstab
UUID=RECOVERY_UUID  /        ext4    defaults,noatime  0  1
UUID=EFI_UUID       /boot/efi vfat    defaults,noatime  0  2
    "#;

    fs::write(root.join("etc/fstab"), fstab.trim()).with_context(|| "Failed to write fstab")?;

    // mkinitcpio config for recovery
    let mkinitcpio_config = r#"
MODULES=(dm_mod dm_snapshot dm_thin_pool ext4 fat vfat nls_cp437 nls_iso8859-1)
BINARIES=(lvm lvconvert lvchange lvs vgs pvs fsck.ext4 resize2fs restic jq)
FILES=()
HOOKS=(base udev autodetect modconf block lvm2 filesystems keyboard fsck)
COMPRESSION="zstd"
COMPRESSION_OPTIONS=(-T0 -9)
    "#;

    fs::write(
        root.join("etc/mkinitcpio.conf.recovery"),
        mkinitcpio_config.trim(),
    )
    .with_context(|| "Failed to write mkinitcpio.conf.recovery")?;

    Ok(())
}

/// Install recovery scripts.
fn install_scripts(root: &std::path::Path, config: &PopulationConfig) -> RecoveryUsbResult<()> {
    info!("Installing recovery scripts...");

    let script_dir = root.join("usr/lib/mark/recovery");
    fs::create_dir_all(&script_dir).ok();

    // Create setup script
    let setup_script = r#"#!/bin/bash
# Recovery environment setup

set -euo pipefail

# Bind mount snapshot metadata
mkdir -p /var/lib/mark/snapshots
mount --bind /run/mark/snapshots /var/lib/mark/snapshots 2>/dev/null || true

# Bind mount backup repositories
mkdir -p /mnt/backup
mount /dev/mapper/mark-backup /mnt/backup 2>/dev/null || true

# Start dmeventd for thin pool monitoring
systemctl start dmeventd 2>/dev/null || true

# Set hostname
hostnamectl set-hostname mark-recovery

echo "Recovery environment ready"
"#;

    fs::write(root.join("usr/lib/mark/recovery/setup.sh"), setup_script)
        .with_context(|| "Failed to write setup.sh")?;

    // Make executable
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(root.join("usr/lib/mark/recovery/setup.sh"))?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(root.join("usr/lib/mark/recovery/setup.sh"), perms).ok();
    }

    // Rollback script
    let rollback_script = r#"#!/bin/bash
# Rollback wrapper for mark-recovery

set -euo pipefail

usage() {
    cat <<EOF
Usage: $0 <SNAPSHOT_ID> <AUTH_TOKEN> <REASON>
Execute rollback to specified snapshot.
EOF
}

if [[ $# -ne 3 ]]; then
    usage
    exit 1
fi

snapshot_id="$1"
auth_token="$2"
reason="$3"

exec mark-recovery rollback execute "$snapshot_id" \
    --auth-token "$auth_token" \
    --reason "$reason" \
    --json
"#;

    fs::write(
        root.join("usr/lib/mark/recovery/rollback.sh"),
        rollback_script,
    )
    .with_context(|| "Failed to write rollback.sh")?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(root.join("usr/lib/mark/recovery/rollback.sh"))?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(root.join("usr/lib/mark/recovery/rollback.sh"), perms).ok();
    }

    // Diagnose script
    let diagnose_script = r#"#!/bin/bash
# Diagnostics collection

set -euo pipefail

OUTPUT_DIR="/var/lib/mark/recovery/exports"
TIMESTAMP=$(date +%Y%m%d-%H%M%S)
OUTPUT_FILE="${OUTPUT_DIR}/diagnostics-${TIMESTAMP}.json"

mkdir -p "${OUTPUT_DIR}"

collect() {
    local cmd="$1"
    local name="$2"
    echo "Collecting ${name}..."
    eval "${cmd}" > "${OUTPUT_DIR}/${name}.txt" 2>&1 || true
}

# System info
collect "uname -a" "uname"
collect "cat /etc/os-release" "os-release"
collect "lscpu" "lscpu"
collect "free -h" "memory"
collect "df -h" "disk-usage"

# LVM info
collect "vgs -v" "vgs"
collect "lvs -a -o +devices" "lvs"
collect "pvs -v" "pvs"
collect "dmsetup ls --tree" "dmsetup"

# Thin pool
collect "lvs -o pool_lv,vg_name,data_percent,metadata_percent,health" "thin-pool"

# Snapshots
mark-recovery snapshot list --json > "${OUTPUT_DIR}/snapshots.json" 2>/dev/null || true

# Rollback operations
mark-recovery rollback list --json > "${OUTPUT_DIR}/rollback-ops.json" 2>/dev/null || true

# Thin pool monitor
mark-recovery diagnose pool --json > "${OUTPUT_DIR}/pool-status.json" 2>/dev/null || true

# VG status
mark-recovery diagnose vg --json > "${OUTPUT_DIR}/vg-status.json" 2>/dev/null || true

# Logs
cp -r /var/log/mark "${OUTPUT_DIR}/logs" 2>/dev/null || true

# Journal
mark-recovery diagnose journal --json > "${OUTPUT_DIR}/journal.json" 2>/dev/null || true

# Create final JSON bundle
jq -s '.' "${OUTPUT_DIR}"/*.json > "${OUTPUT_FILE}" 2>/dev/null || true

echo "Diagnostics saved to ${OUTPUT_FILE}"
"#;

    fs::write(
        root.join("usr/lib/mark/recovery/diagnose.sh"),
        diagnose_script,
    )
    .with_context(|| "Failed to write diagnose.sh")?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(root.join("usr/lib/mark/recovery/setup.sh"))?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(root.join("usr/lib/mark/recovery/setup.sh"), perms).ok();
        let mut perms = fs::metadata(root.join("usr/lib/mark/recovery/rollback.sh"))?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(root.join("usr/lib/mark/recovery/rollback.sh"), perms).ok();
        let mut perms = fs::metadata(root.join("usr/lib/mark/recovery/diagnose.sh"))?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(root.join("usr/lib/mark/recovery/diagnose.sh"), perms).ok();
    }

    Ok(())
}

/// Install mark-recovery CLI using cp command for WSL persistence.
fn install_mark_recovery_cli(root: &std::path::Path) -> RecoveryUsbResult<()> {
    if let Some(mark_recovery) = which("mark-recovery") {
        let dest = root.join("usr/bin/mark-recovery");
        let output = Command::new("cp")
            .arg(&mark_recovery)
            .arg(&dest)
            .output()
            .with_context(|| {
                format!(
                    "Failed to execute cp for mark-recovery to {}",
                    dest.display()
                )
            })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(RecoveryUsbError::Population(format!(
                "cp mark-recovery failed: {}",
                stderr
            )));
        }
        info!("✅ mark-recovery CLI installed");
    } else {
        tracing::warn!("mark-recovery binary not found in PATH");
    }
    Ok(())
}

/// Install systemd units.
fn install_systemd_units(root: &std::path::Path) -> RecoveryUsbResult<()> {
    info!("Installing systemd units...");

    let systemd_dir = root.join("etc/systemd/system");
    fs::create_dir_all(&systemd_dir).ok();

    let setup_service = r#"
[Unit]
Description=Mark Recovery Environment Setup
After=systemd-remount-fs.service
Before=multi-user.target

[Service]
Type=oneshot
ExecStart=/usr/lib/mark/recovery/setup.sh
RemainAfterExit=yes

[Install]
WantedBy=multi-user.target
    "#;

    fs::write(
        root.join("etc/systemd/system/mark-recovery-setup.service"),
        setup_service.trim(),
    )
    .with_context(|| "Failed to write mark-recovery-setup.service")?;

    let multi_user_dir = root.join("etc/systemd/system/multi-user.target.wants");
    fs::create_dir_all(&multi_user_dir).ok();

    // Create symlink
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(
            "/etc/systemd/system/mark-recovery-setup.service",
            multi_user_dir.join("mark-recovery-setup.service"),
        )
        .ok();
    }

    Ok(())
}

/// Install GRUB assets (fonts, themes).
fn install_grub_assets(
    root: &std::path::Path,
    _config: &BootloaderConfig,
) -> RecoveryUsbResult<()> {
    // GRUB fonts
    let font_dir = root.join("boot/grub/fonts");
    fs::create_dir_all(&font_dir).ok();

    if let Some(font_src) = which("unicode.pf2") {
        fs::copy(&font_src, root.join("boot/grub/fonts/unicode.pf2")).ok();
    } else if std::path::Path::new("/usr/share/grub/unicode.pf2").exists() {
        fs::copy(
            "/usr/share/grub/unicode.pf2",
            root.join("boot/grub/fonts/unicode.pf2"),
        )
        .ok();
    }

    // Theme directory
    if let Some(theme) = &_config.theme {
        let theme_dir = root.join("boot/grub/themes").join(theme);
        fs::create_dir_all(&theme_dir).ok();
    }

    Ok(())
}

/// Install memtest86+ using cp command for WSL persistence.
fn install_memtest(root: &std::path::Path, config: &PopulationConfig) -> RecoveryUsbResult<()> {
    let memtest_src: std::path::PathBuf = if config.memtest_path.exists() {
        config.memtest_path.clone()
    } else if std::path::Path::new("/boot/memtest86+").exists() {
        std::path::PathBuf::from("/boot/memtest86+")
    } else if std::path::Path::new("/usr/lib/memtest86+/memtest86+.bin").exists() {
        std::path::PathBuf::from("/usr/lib/memtest86+/memtest86+.bin")
    } else {
        return Ok(()); // Not available, skip
    };

    let dest = root.join("boot/memtest86+");
    let output = Command::new("cp")
        .arg(&memtest_src)
        .arg(&dest)
        .output()
        .with_context(|| format!("Failed to execute cp for memtest86+ to {}", dest.display()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Population(format!(
            "cp memtest86+ failed: {}",
            stderr
        )));
    }

    info!("✅ memtest86+ installed");
    Ok(())
}

/// Create symlinks.
fn create_symlinks(root: &std::path::Path) -> RecoveryUsbResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink("/usr/bin/bash", root.join("bin/bash")).ok();
        symlink("/usr/bin/bash", root.join("bin/sh")).ok();
    }
    Ok(())
}

/// Copy documentation.
fn copy_documentation(root: &std::path::Path, config: &PopulationConfig) -> RecoveryUsbResult<()> {
    if config.doc_dir.exists() {
        let dest = root.join("docs");
        fs::create_dir_all(&dest).ok();

        fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), std::io::Error> {
            for entry in fs::read_dir(src)? {
                let entry = entry?;
                let path = entry.path();
                let dest = dst.join(entry.file_name());
                if path.is_dir() {
                    fs::create_dir_all(&dest)?;
                    copy_dir_recursive(&path, &dest)?;
                } else {
                    fs::copy(&path, &dest)?;
                }
            }
            Ok(())
        }

        let _ = copy_dir_recursive(&config.doc_dir, &dest);
    }
    Ok(())
}

/// Write README.
fn write_readme(root: &std::path::Path) -> RecoveryUsbResult<()> {
    let readme = r#"
Mark Linux Recovery USB
=======================

Boot this USB to access the Mark Linux recovery environment.

Options:
1. Mark Linux Recovery (default) - Standard recovery environment
2. Mark Linux Recovery (Debug) - Verbose logging
3. Mark Linux Recovery (Memtest) - Memory test

Usage:
1. Boot from this USB
2. Select "Mark Linux Recovery"
3. Run: mark-recovery --help

Documentation: /docs/
"#;

    fs::write(root.join("README.txt"), readme.trim())
        .with_context(|| "Failed to write README.txt")?;

    Ok(())
}
