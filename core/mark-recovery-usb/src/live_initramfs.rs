//! Arch-native live ISO initramfs generation.
//!
//! The live ISO boots an Arch Linux root filesystem stored as `airootfs.sfs`.
//! The initramfs must locate the ISO9660 medium, mount the squashfs through a
//! loop device, create a writable overlay, and hand `/sysroot` to systemd.
//!
//! This module generates that initramfs with the `mkinitcpio` shipped inside
//! the staged rootfs, using a `marklinux` hook. It replaces the hand-rolled
//! cpio image that omitted required binaries and shared libraries, which made
//! ISO discovery impossible and eventually produced
//! `Attempted to kill init! exitcode=0x00000000`.
//!
//! The build host must provide `unsquashfs`, `chroot`, `zstd`, `mount`, and
//! `cpio`-compatible tooling. Set `MARK_LIVE_ROOTFS_DIR` to reuse an already
//! extracted rootfs during iterative builds.

use crate::error::{RecoveryUsbError, RecoveryUsbResult};
use anyhow::Context;
use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tracing::{debug, info, warn};

/// Environment variable pointing at a pre-extracted live rootfs.
pub const ROOTFS_ENV: &str = "MARK_LIVE_ROOTFS_DIR";

/// Name of the mkinitcpio hook installed into the live rootfs.
pub const HOOK_NAME: &str = "marklinux";

/// Initramfs file name used by the ISO staging layout.
pub const INITRAMFS_FILENAME: &str = "initramfs-linux.img";

/// mkinitcpio runtime hook.
///
/// The hook runs after `udev` and before `block`/`filesystems`. It only
/// registers a mount handler; mkinitcpio itself performs the final
/// `switch_root /sysroot /sbin/init` after the handler returns.
const MARKLINUX_HOOK: &str = r##"#!/usr/bin/ash
# Mark Linux live ISO initramfs hook.
#
# Locates the ISO9660 boot medium, mounts airootfs.sfs through a loop device,
# creates a writable overlay in a tmpfs cowspace, and exposes the result on
# /sysroot. mkinitcpio then performs the final switch_root to /sbin/init.
#
# Errors are fatal by design: log to the console and kernel log, then keep
# PID 1 alive. The process must never exit with status 0 and produce a
# misleading "Attempted to kill init" panic.

marklinux_log() {
    echo "[marklinux-initramfs] $*" >/dev/console 2>/dev/null || true
    echo "initramfs: $*" >/dev/kmsg 2>/dev/null || true
}

marklinux_fatal() {
    marklinux_log "FATAL: $*"
    marklinux_log "The live root filesystem could not be prepared."
    marklinux_log "PID 1 is kept alive so this error remains visible; reboot to retry."
    marklinux_log "BOOT FAILED: unable to prepare live rootfs; will stay alive until reboot"
    while :; do
        sleep 3600
    done
}

marklinux_probe_devices() {
    local dev type
    lsblk -rno PATH,TYPE 2>/dev/null | while read -r dev type; do
        case "${type}" in
            rom|disk|part) ;;
            *) continue ;;
        esac
        [ -b "${dev}" ] || continue
        marklinux_log "Probing ${dev} for ${archisosearchfilename}"
        if mount -t iso9660 -o ro "${dev}" /run/archiso/probe 2>/dev/null; then
            if [ -f "/run/archiso/probe${archisosearchfilename}" ]; then
                umount /run/archiso/probe 2>/dev/null || true
                echo "${dev}"
                return 0
            fi
            umount /run/archiso/probe 2>/dev/null || true
        fi
    done
}

marklinux_find_device() {
    local attempts dev
    if [ -n "${archisodevice}" ] && [ -b "${archisodevice}" ]; then
        echo "${archisodevice}"
        return 0
    fi
    attempts=0
    while [ "${attempts}" -lt 30 ]; do
        dev="$(marklinux_probe_devices)"
        if [ -n "${dev}" ]; then
            echo "${dev}"
            return 0
        fi
        attempts=$((attempts + 1))
        sleep 1
    done
    return 1
}

marklinux_mount_handler() {
    local newroot="$1"
    local iso_dev sfs loop_dev

    mkdir -p /run/archiso/probe /run/archiso/bootmnt \
        /run/archiso/airootfs /run/archiso/cowspace
    if ! iso_dev="$(marklinux_find_device)"; then
        marklinux_fatal "No block device contains ${archisosearchfilename}"
    fi
    marklinux_log "Using ISO device ${iso_dev}"

    if ! mount -t iso9660 -o ro "${iso_dev}" /run/archiso/bootmnt 2>/dev/null; then
        marklinux_fatal "Failed to mount ${iso_dev} on /run/archiso/bootmnt"
    fi

    sfs="/run/archiso/bootmnt${archisobasedir}/${arch}/airootfs.sfs"
    if [ ! -f "${sfs}" ]; then
        marklinux_fatal "Squashfs image not found at ${sfs}"
    fi

    if ! loop_dev="$(losetup --find --show --read-only -- "${sfs}")"; then
        marklinux_fatal "Failed to attach a loop device for ${sfs}"
    fi
    marklinux_log "Attached ${sfs} as ${loop_dev}"

    if ! mount -t squashfs -o ro "${loop_dev}" /run/archiso/airootfs 2>/dev/null; then
        marklinux_fatal "Failed to mount squashfs ${loop_dev}"
    fi

    if ! mount -t tmpfs -o "x-initrd.mount,size=${cow_spacesize},mode=0755" \
        cowspace /run/archiso/cowspace 2>/dev/null; then
        marklinux_fatal "Failed to mount writable cowspace tmpfs"
    fi
    mkdir -p /run/archiso/cowspace/upperdir /run/archiso/cowspace/workdir

    if ! mount -t overlay -o "x-initrd.mount,lowerdir=/run/archiso/airootfs,upperdir=/run/archiso/cowspace/upperdir,workdir=/run/archiso/cowspace/workdir" \
        airootfs "${newroot}" 2>/dev/null; then
        marklinux_fatal "Failed to mount the writable overlay root on ${newroot}"
    fi

    if [ ! -x "${newroot}/usr/lib/systemd/systemd" ]; then
        marklinux_fatal "systemd is missing or not executable in the live root"
    fi
    if [ ! -x "${newroot}/sbin/init" ]; then
        marklinux_fatal "/sbin/init is missing or not executable in the live root"
    fi

    marklinux_log "Live root ready at ${newroot}; mkinitcpio will switch to systemd"
}

run_hook() {
    arch="$(getarg arch x86_64)"
    archisobasedir="$(getarg archisobasedir /marklinux)"
    archisodevice="$(getarg archisodevice)"
    archisosearchfilename="$(getarg archisosearchfilename "/${archisobasedir#/}/${arch}/airootfs.sfs")"
    cow_spacesize="$(getarg cow_spacesize 512M)"
    export mount_handler="marklinux_mount_handler"
}
"##;

/// mkinitcpio build hook: pulls in the loop/squashfs/overlay modules and the
/// storage utilities used by the runtime hook.
const MARKLINUX_INSTALL: &str = r#"#!/usr/bin/env bash
# Install hook for the Mark Linux live ISO initramfs.
build() {
    add_module "loop"
    add_module "squashfs"
    add_module "overlay"
    add_module "cdrom"
    add_module "sr_mod"
    add_module "isofs"
    add_binary "losetup"
    add_binary "lsblk"
    add_binary "mount"
    add_binary "umount"
    add_binary "blkid"
    add_binary "blockdev"
    add_runscript
}

help() {
    cat <<HELPEOF
This hook mounts the Mark Linux ISO9660 medium and its airootfs squashfs,
then builds a writable overlayfs root on /sysroot.
HELPEOF
}
"#;

/// mkinitcpio configuration used for the live initramfs.
const MKINITCPIO_CONFIG: &str = r#"MODULES=(loop squashfs overlay isofs sr_mod)
BINARIES=(losetup lsblk mount umount blkid blockdev)
FILES=()
HOOKS=(base udev modconf marklinux block filesystems)
COMPRESSION="zstd"
"#;

const CPIO_NEWC_MAGIC: &[u8; 6] = b"070701";
const CPIO_NEWC_CRC_MAGIC: &[u8; 6] = b"070702";
const CPIO_TRAILER: &[u8] = b"TRAILER!!!";
const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
const GZIP_MAGIC: [u8; 2] = [0x1F, 0x8B];
const CPIO_BLOCK_SIZE: usize = 512;
const CPIO_HEADER_SIZE: usize = 110;

/// Generate the live ISO initramfs from the staged `airootfs.sfs`.
///
/// The squashfs is extracted once (unless [`ROOTFS_ENV`] points at an already
/// extracted rootfs), the `marklinux` hook is installed, and `mkinitcpio` is
/// executed inside a chroot so module dependency resolution uses the exact
/// kernel modules shipped in the live rootfs.
pub fn generate_live_initramfs(
    squashfs: &Path,
    kernel_version: &str,
    output: &Path,
) -> RecoveryUsbResult<()> {
    if !squashfs.is_file() {
        return Err(RecoveryUsbError::Kernel(format!(
            "Live rootfs squashfs not found at {}",
            squashfs.display()
        )));
    }
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).with_context(|| {
            format!("Failed to create initramfs directory {}", parent.display())
        })?;
    }

    info!(
        "Generating live initramfs from {} (kernel {})",
        squashfs.display(),
        kernel_version
    );

    let reused_rootfs = std::env::var_os(ROOTFS_ENV).map(PathBuf::from);
    let mut scratch: Option<tempfile::TempDir> = None;

    let rootfs = match &reused_rootfs {
        Some(path) => {
            if !path.join("usr/bin/mkinitcpio").is_file() {
                return Err(RecoveryUsbError::Kernel(format!(
                    "{} points at {}, but that directory has no usr/bin/mkinitcpio",
                    ROOTFS_ENV,
                    path.display()
                )));
            }
            path.clone()
        }
        None => {
            let base = scratch_base();
            fs::create_dir_all(&base)
                .with_context(|| format!("Failed to create scratch base {}", base.display()))?;
            let dir = tempfile::Builder::new()
                .prefix("marklinux-live-rootfs-")
                .tempdir_in(&base)
                .with_context(|| {
                    format!(
                        "Failed to create scratch rootfs directory in {}",
                        base.display()
                    )
                })?;
            let path = dir.path().to_path_buf();
            scratch = Some(dir);
            path
        }
    };

    let mut mounts: Vec<PathBuf> = Vec::new();

    let build_result = build_initramfs(
        &rootfs,
        squashfs,
        kernel_version,
        output,
        scratch.is_some(),
        &mut mounts,
    );

    unmount_all(&mounts);

    if let Some(dir) = scratch {
        let path = dir.path().to_path_buf();
        if let Err(error) = dir.close() {
            warn!(
                "Failed to remove scratch live rootfs {}: {}",
                path.display(),
                error
            );
        }
    } else {
        remove_generated_files(&rootfs);
    }

    match build_result {
        Ok(()) => {}
        Err(error) => {
            let _ = fs::remove_file(output);
            return Err(error);
        }
    }

    validate_live_initramfs_layout(output)?;
    info!(
        "✅ Live initramfs generated: {} ({} MB)",
        output.display(),
        fs::metadata(output)?.len() / 1_000_000
    );
    Ok(())
}

/// Validate that an initramfs has the mkinitcpio/archiso live-boot layout.
///
/// Required: `/init`, the `marklinux` hook, `switch_root`, the storage tools
/// used by the hook, udev, and the loop/squashfs/overlay kernel modules.
pub fn validate_live_initramfs_layout(image: &Path) -> RecoveryUsbResult<()> {
    if !image.is_file() {
        return Err(RecoveryUsbError::Kernel(format!(
            "Initramfs not found at {}",
            image.display()
        )));
    }

    info!("Validating live initramfs contents: {}", image.display());
    let entries = list_initramfs_entries(image)?;
    let names: BTreeSet<&str> = entries.iter().map(String::as_str).collect();

    let required = [
        "init",
        "config",
        "hooks/marklinux",
        "usr/bin/ash",
        "usr/bin/switch_root",
        "usr/bin/losetup",
        "usr/bin/lsblk",
        "usr/bin/mount",
        "usr/bin/umount",
        "usr/bin/blkid",
        "usr/bin/blockdev",
        "usr/lib/systemd/systemd-udevd",
    ];

    let missing: Vec<&str> = required
        .iter()
        .copied()
        .filter(|name| !names.contains(name))
        .collect();
    if !missing.is_empty() {
        return Err(RecoveryUsbError::Kernel(format!(
            "Live initramfs at {} is missing required entries: {:?}. \
             The live ISO cannot discover and mount its root filesystem without them.",
            image.display(),
            missing
        )));
    }

    let module_keys: BTreeSet<&str> = entries
        .iter()
        .filter_map(|entry| entry.strip_prefix("usr/lib/modules/"))
        .filter_map(|rest| rest.split_once('/').map(|(_, path)| path))
        .map(module_key)
        .collect();

    let required_modules = [
        "kernel/fs/squashfs/squashfs.ko",
        "kernel/fs/overlayfs/overlay.ko",
        "kernel/drivers/block/loop.ko",
    ];
    let missing_modules: Vec<&str> = required_modules
        .iter()
        .copied()
        .filter(|module| !module_keys.contains(module))
        .collect();
    if !missing_modules.is_empty() {
        return Err(RecoveryUsbError::Kernel(format!(
            "Live initramfs at {} is missing required kernel modules: {:?}",
            image.display(),
            missing_modules
        )));
    }

    info!("✅ Live initramfs validation passed: mkinitcpio layout is complete");
    Ok(())
}

/// List entry names from an mkinitcpio image (early CPIO + compressed CPIO).
pub fn list_initramfs_entries(image: &Path) -> RecoveryUsbResult<Vec<String>> {
    let bytes =
        fs::read(image).with_context(|| format!("Failed to read initramfs {}", image.display()))?;
    let offset = main_archive_offset(&bytes).ok_or_else(|| {
        RecoveryUsbError::Kernel(format!(
            "Could not locate the compressed CPIO archive in {}",
            image.display()
        ))
    })?;
    drop(bytes);

    let mut entries = parse_cpio_at_offset(image, 0)?;
    if offset > 0 {
        entries.extend(parse_cpio_at_offset(image, offset)?);
    }
    let unique: BTreeSet<String> = entries.into_iter().collect();
    Ok(unique.into_iter().collect())
}

fn build_initramfs(
    rootfs: &Path,
    squashfs: &Path,
    kernel_version: &str,
    output: &Path,
    extracted: bool,
    mounts: &mut Vec<PathBuf>,
) -> RecoveryUsbResult<()> {
    if extracted {
        extract_rootfs(squashfs, rootfs)?;
    }

    validate_kernel_version(rootfs, kernel_version)?;
    install_hook_files(rootfs)?;

    if ensure_mount(rootfs, "proc", "proc", mounts)? {
        debug!("Mounted proc for chroot: {}", rootfs.join("proc").display());
    }
    if ensure_mount(rootfs, "sysfs", "sys", mounts)? {
        debug!("Mounted sysfs for chroot: {}", rootfs.join("sys").display());
    }
    if ensure_bind_mount(Path::new("/dev"), &rootfs.join("dev"), mounts)? {
        debug!(
            "Bind-mounted /dev for chroot: {}",
            rootfs.join("dev").display()
        );
    }

    let chroot_image = rootfs.join("tmp/marklinux-initramfs.img");
    let _ = fs::remove_file(&chroot_image);

    let output_result = Command::new("chroot")
        .arg(rootfs)
        .arg("/usr/bin/mkinitcpio")
        .arg("-c")
        .arg("/tmp/marklinux-mkinitcpio.conf")
        .arg("-k")
        .arg(kernel_version)
        .arg("-g")
        .arg("/tmp/marklinux-initramfs.img")
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("Failed to execute mkinitcpio in {}", rootfs.display()))?;

    if !output_result.status.success() {
        return Err(RecoveryUsbError::Kernel(format!(
            "mkinitcpio failed in {} with status {}:\nstdout:\n{}\nstderr:\n{}",
            rootfs.display(),
            output_result.status,
            String::from_utf8_lossy(&output_result.stdout),
            String::from_utf8_lossy(&output_result.stderr),
        )));
    }

    if !chroot_image.is_file() {
        return Err(RecoveryUsbError::Kernel(format!(
            "mkinitcpio reported success but produced no image at {}",
            chroot_image.display()
        )));
    }

    fs::copy(&chroot_image, output).with_context(|| {
        format!(
            "Failed to copy initramfs from {} to {}",
            chroot_image.display(),
            output.display()
        )
    })?;
    set_mode(output, 0o644)?;
    Ok(())
}

fn extract_rootfs(squashfs: &Path, rootfs: &Path) -> RecoveryUsbResult<()> {
    info!(
        "Extracting live rootfs for mkinitcpio: {}",
        squashfs.display()
    );
    let output = Command::new("unsquashfs")
        .arg("-no-progress")
        .arg("-d")
        .arg(rootfs)
        .arg(squashfs)
        .output()
        .with_context(|| format!("Failed to execute unsquashfs on {}", squashfs.display()))?;

    if !output.status.success() {
        return Err(RecoveryUsbError::Kernel(format!(
            "unsquashfs failed for {} with status {}:\nstdout:\n{}\nstderr:\n{}",
            squashfs.display(),
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        )));
    }
    Ok(())
}

fn install_hook_files(rootfs: &Path) -> RecoveryUsbResult<()> {
    let initcpio = rootfs.join("usr/lib/initcpio");
    let hooks = initcpio.join("hooks");
    let install = initcpio.join("install");
    fs::create_dir_all(&hooks)?;
    fs::create_dir_all(&install)?;

    write_script(&hooks.join(HOOK_NAME), MARKLINUX_HOOK)?;
    write_script(&install.join(HOOK_NAME), MARKLINUX_INSTALL)?;

    let tmp = rootfs.join("tmp");
    fs::create_dir_all(&tmp)?;
    fs::write(tmp.join("marklinux-mkinitcpio.conf"), MKINITCPIO_CONFIG)
        .with_context(|| "Failed to write mkinitcpio configuration")?;
    Ok(())
}

fn validate_kernel_version(rootfs: &Path, kernel_version: &str) -> RecoveryUsbResult<()> {
    if kernel_version.is_empty()
        || !kernel_version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
    {
        return Err(RecoveryUsbError::Kernel(format!(
            "Invalid kernel version for initramfs generation: {:?}",
            kernel_version
        )));
    }

    let modules = rootfs.join("usr/lib/modules").join(kernel_version);
    if !modules.join("modules.dep").is_file() {
        let available = available_kernel_versions(rootfs);
        return Err(RecoveryUsbError::Kernel(format!(
            "Kernel modules for {} are missing from the live rootfs (looked in {}). Available: {:?}",
            kernel_version,
            modules.display(),
            available
        )));
    }
    Ok(())
}

fn available_kernel_versions(rootfs: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(rootfs.join("usr/lib/modules")) else {
        return Vec::new();
    };
    let mut versions: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    versions.sort();
    versions
}

fn ensure_mount(
    rootfs: &Path,
    fstype: &str,
    source: &str,
    mounts: &mut Vec<PathBuf>,
) -> RecoveryUsbResult<bool> {
    let target = rootfs.join(match fstype {
        "proc" => "proc",
        "sysfs" => "sys",
        other => other,
    });
    fs::create_dir_all(&target)?;
    if is_mountpoint(&target) {
        return Ok(false);
    }

    let output = Command::new("mount")
        .arg("-t")
        .arg(fstype)
        .arg(source)
        .arg(&target)
        .output()
        .with_context(|| format!("Failed to mount {} on {}", fstype, target.display()))?;

    if !output.status.success() {
        return Err(RecoveryUsbError::Kernel(format!(
            "Failed to mount {} on {}: {}",
            fstype,
            target.display(),
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    mounts.push(target);
    Ok(true)
}

fn ensure_bind_mount(
    source: &Path,
    target: &Path,
    mounts: &mut Vec<PathBuf>,
) -> RecoveryUsbResult<bool> {
    fs::create_dir_all(target)?;
    if is_mountpoint(target) {
        return Ok(false);
    }

    let output = Command::new("mount")
        .arg("--bind")
        .arg(source)
        .arg(target)
        .output()
        .with_context(|| {
            format!(
                "Failed to bind-mount {} on {}",
                source.display(),
                target.display()
            )
        })?;

    if !output.status.success() {
        return Err(RecoveryUsbError::Kernel(format!(
            "Failed to bind-mount {} on {}: {}",
            source.display(),
            target.display(),
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    mounts.push(target.to_path_buf());
    Ok(true)
}

fn is_mountpoint(path: &Path) -> bool {
    Command::new("mountpoint")
        .arg("-q")
        .arg(path)
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn unmount_all(mounts: &[PathBuf]) {
    for path in mounts.iter().rev() {
        let output = Command::new("umount").arg(path).output();
        match output {
            Ok(output) if output.status.success() => {}
            Ok(output) => warn!(
                "Failed to unmount {}: {}",
                path.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            ),
            Err(error) => warn!("Failed to execute umount for {}: {}", path.display(), error),
        }
    }
}

fn remove_generated_files(rootfs: &Path) {
    let paths = [
        rootfs.join("usr/lib/initcpio/hooks").join(HOOK_NAME),
        rootfs.join("usr/lib/initcpio/install").join(HOOK_NAME),
        rootfs.join("tmp/marklinux-mkinitcpio.conf"),
        rootfs.join("tmp/marklinux-initramfs.img"),
    ];
    for path in paths {
        if let Err(error) = fs::remove_file(&path) {
            if error.kind() != std::io::ErrorKind::NotFound {
                warn!("Failed to remove {}: {}", path.display(), error);
            }
        }
    }
}

fn write_script(path: &Path, contents: &str) -> RecoveryUsbResult<()> {
    fs::write(path, contents).with_context(|| format!("Failed to write {}", path.display()))?;
    set_mode(path, 0o755)
}

fn set_mode(path: &Path, mode: u32) -> RecoveryUsbResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let permissions = fs::Permissions::from_mode(mode);
        fs::set_permissions(path, permissions)
            .with_context(|| format!("Failed to set permissions on {}", path.display()))?;
    }
    Ok(())
}

/// Pick a disk-backed scratch location. `/var/tmp` is preferred because it
/// survives WSL restarts and avoids exhausting RAM-backed `/tmp` mounts.
fn scratch_base() -> PathBuf {
    if let Some(path) = std::env::var_os("MARK_LIVE_SCRATCH_DIR") {
        return PathBuf::from(path);
    }
    let var_tmp = PathBuf::from("/var/tmp");
    if var_tmp.is_dir() {
        var_tmp
    } else {
        std::env::temp_dir()
    }
}

/// Find the start of the compressed main CPIO archive in an mkinitcpio image.
///
/// mkinitcpio writes an uncompressed early CPIO (microcode) followed by zero
/// padding to a 512-byte boundary and then the compressed main archive. This
/// mirrors `lsinitcpio`'s `skip_early_img` logic.
fn main_archive_offset(image: &[u8]) -> Option<usize> {
    if image.starts_with(&ZSTD_MAGIC) || image.starts_with(&GZIP_MAGIC) {
        return Some(0);
    }

    if image.starts_with(CPIO_NEWC_MAGIC) || image.starts_with(CPIO_NEWC_CRC_MAGIC) {
        let Some(trailer) = image
            .windows(CPIO_TRAILER.len())
            .position(|window| window == CPIO_TRAILER)
        else {
            return Some(0);
        };
        let end = align_to_four(trailer + CPIO_TRAILER.len() + 1);
        if has_archive_magic(image, end) {
            return Some(end);
        }

        let mut offset = end.div_ceil(CPIO_BLOCK_SIZE) * CPIO_BLOCK_SIZE;
        while offset < image.len() && image[offset] == 0 {
            offset += CPIO_BLOCK_SIZE;
        }
        if has_archive_magic(image, offset) {
            return Some(offset);
        }
        return Some(0);
    }

    let trailer = image
        .windows(CPIO_TRAILER.len())
        .position(|window| window == CPIO_TRAILER)?;
    let end = align_to_four(trailer + CPIO_TRAILER.len() + 1);
    if has_archive_magic(image, end) {
        return Some(end);
    }
    let mut offset = end.div_ceil(CPIO_BLOCK_SIZE) * CPIO_BLOCK_SIZE;
    while offset < image.len() && image[offset] == 0 {
        offset += CPIO_BLOCK_SIZE;
    }
    has_archive_magic(image, offset).then_some(offset)
}

fn has_archive_magic(image: &[u8], offset: usize) -> bool {
    let Some(rest) = image.get(offset..) else {
        return false;
    };
    rest.starts_with(&ZSTD_MAGIC)
        || rest.starts_with(&GZIP_MAGIC)
        || rest.starts_with(CPIO_NEWC_MAGIC)
        || rest.starts_with(CPIO_NEWC_CRC_MAGIC)
}

fn parse_cpio_at_offset(image: &Path, offset: usize) -> RecoveryUsbResult<Vec<String>> {
    let mut file = fs::File::open(image)
        .with_context(|| format!("Failed to open initramfs {}", image.display()))?;
    file.seek(SeekFrom::Start(offset as u64))?;

    let mut magic = [0u8; 6];
    file.read_exact(&mut magic).with_context(|| {
        format!(
            "Failed to read the main archive header in {} at offset {}",
            image.display(),
            offset
        )
    })?;
    file.seek(SeekFrom::Start(offset as u64))?;

    if magic.starts_with(CPIO_NEWC_MAGIC) || magic.starts_with(CPIO_NEWC_CRC_MAGIC) {
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        return parse_newc_entries(&data);
    }

    let program = if magic.starts_with(&ZSTD_MAGIC) {
        Some("zstd")
    } else if magic.starts_with(&GZIP_MAGIC) {
        Some("gzip")
    } else {
        None
    }
    .ok_or_else(|| {
        RecoveryUsbError::Kernel(format!(
            "Unsupported initramfs compression in {} at offset {} (magic {:02x?})",
            image.display(),
            offset,
            magic
        ))
    })?;

    let output = Command::new(program)
        .arg("-dc")
        .stdin(Stdio::from(file))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .with_context(|| format!("Failed to execute {}", program))?;

    if !output.status.success() {
        return Err(RecoveryUsbError::Kernel(format!(
            "{} failed to decompress {}:\n{}",
            program,
            image.display(),
            String::from_utf8_lossy(&output.stderr)
        )));
    }

    parse_newc_entries(&output.stdout)
}

/// Parse names from a "newc" CPIO archive.
fn parse_newc_entries(data: &[u8]) -> RecoveryUsbResult<Vec<String>> {
    let mut entries = Vec::new();
    let mut position = 0usize;

    loop {
        if position + CPIO_HEADER_SIZE > data.len() {
            return Err(RecoveryUsbError::Kernel(
                "Truncated CPIO archive header".to_string(),
            ));
        }

        let header = &data[position..position + CPIO_HEADER_SIZE];
        let magic = &header[..6];
        if magic != CPIO_NEWC_MAGIC.as_slice() && magic != CPIO_NEWC_CRC_MAGIC.as_slice() {
            if header.iter().all(|byte| *byte == 0) {
                break;
            }
            return Err(RecoveryUsbError::Kernel(format!(
                "Invalid CPIO header magic at offset {}: {:02x?}",
                position, magic
            )));
        }

        let file_size = parse_hex_field(&header[54..62])?;
        let name_size = parse_hex_field(&header[94..102])?;
        if name_size == 0 {
            return Err(RecoveryUsbError::Kernel(
                "CPIO entry has an empty name".to_string(),
            ));
        }

        let name_start = position + CPIO_HEADER_SIZE;
        let name_end = name_start + name_size - 1;
        if name_end > data.len() {
            return Err(RecoveryUsbError::Kernel(
                "CPIO entry name exceeds archive size".to_string(),
            ));
        }
        let name = std::str::from_utf8(&data[name_start..name_end])
            .map_err(|error| {
                RecoveryUsbError::Kernel(format!("CPIO entry name is not UTF-8: {}", error))
            })?
            .to_string();

        if name == "TRAILER!!!" {
            break;
        }

        let normalized = normalize_entry_name(&name);
        if !normalized.is_empty() {
            entries.push(normalized);
        }

        let data_start = align_to_four(name_start + name_size);
        let data_end = data_start
            .checked_add(file_size)
            .ok_or_else(|| RecoveryUsbError::Kernel("CPIO entry size overflow".to_string()))?;
        if data_end > data.len() {
            return Err(RecoveryUsbError::Kernel(
                "CPIO entry data exceeds archive size".to_string(),
            ));
        }
        position = align_to_four(data_end);
    }

    Ok(entries)
}

fn parse_hex_field(field: &[u8]) -> RecoveryUsbResult<usize> {
    let text = std::str::from_utf8(field)
        .map_err(|error| RecoveryUsbError::Kernel(format!("Invalid CPIO field: {}", error)))?;
    usize::from_str_radix(text, 16).map_err(|error| {
        RecoveryUsbError::Kernel(format!(
            "Invalid hexadecimal CPIO field {:?}: {}",
            text, error
        ))
    })
}

fn align_to_four(value: usize) -> usize {
    value.div_ceil(4) * 4
}

fn normalize_entry_name(name: &str) -> String {
    name.trim_start_matches("./")
        .trim_start_matches('/')
        .trim_end_matches('/')
        .to_string()
}

fn module_key(path: &str) -> &str {
    for suffix in [".zst", ".xz", ".gz", ".lz4", ".lzma"] {
        if let Some(stripped) = path.strip_suffix(suffix) {
            return stripped;
        }
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_newc_entry(out: &mut Vec<u8>, name: &str, data: &[u8], inode: u32) {
        let header = format!(
            "070701{:08X}{:08X}{:08X}{:08X}{:08X}{:08X}{:08X}{:08X}{:08X}{:08X}{:08X}{:08X}{:08X}",
            inode,
            0o100644,
            0,
            0,
            1,
            0,
            data.len(),
            0,
            0,
            0,
            0,
            name.len() + 1,
            0
        );
        assert_eq!(header.len(), CPIO_HEADER_SIZE);
        out.extend_from_slice(header.as_bytes());
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        while out.len() % 4 != 0 {
            out.push(0);
        }
        out.extend_from_slice(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }

    fn newc_archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        for (index, (name, data)) in entries.iter().enumerate() {
            write_newc_entry(&mut out, name, data, index as u32 + 1);
        }
        write_newc_entry(&mut out, "TRAILER!!!", &[], entries.len() as u32 + 1);
        out
    }

    #[test]
    fn parses_newc_entry_names_with_alignment() {
        let archive = newc_archive(&[
            ("init", b"#!/usr/bin/ash"),
            ("usr/bin/losetup", b"ELF"),
            (
                "usr/lib/modules/1.2.3/kernel/fs/squashfs/squashfs.ko.zst",
                b"x",
            ),
        ]);

        let names = parse_newc_entries(&archive).unwrap();
        assert_eq!(
            names,
            vec![
                "init",
                "usr/bin/losetup",
                "usr/lib/modules/1.2.3/kernel/fs/squashfs/squashfs.ko.zst"
            ]
        );
    }

    #[test]
    fn rejects_truncated_newc_archive() {
        let archive = newc_archive(&[("init", b"data")]);
        let truncated = &archive[..40];
        assert!(parse_newc_entries(truncated).is_err());
    }

    #[test]
    fn locates_main_archive_after_early_cpio() {
        let mut early = newc_archive(&[("kernel/x86/microcode/test.bin", b"microcode")]);
        while early.len() % CPIO_BLOCK_SIZE != 0 {
            early.push(0);
        }
        let expected = early.len();
        early.extend_from_slice(&ZSTD_MAGIC);
        early.extend_from_slice(b"compressed-main-archive");

        assert_eq!(main_archive_offset(&early), Some(expected));
    }

    #[test]
    fn locates_main_archive_immediately_after_unpadded_early_cpio() {
        let mut image = newc_archive(&[("kernel/x86/microcode/test.bin", b"microcode")]);
        let expected = image.len();
        image.extend_from_slice(&ZSTD_MAGIC);
        image.extend_from_slice(b"compressed-main-archive");

        assert_eq!(main_archive_offset(&image), Some(expected));
    }

    #[test]
    fn accepts_image_without_early_cpio() {
        let mut image = ZSTD_MAGIC.to_vec();
        image.extend_from_slice(b"compressed-main-archive");
        assert_eq!(main_archive_offset(&image), Some(0));
    }

    #[test]
    fn hook_script_never_exits_and_requires_systemd() {
        assert!(MARKLINUX_HOOK.contains("export mount_handler=\"marklinux_mount_handler\""));
        assert!(MARKLINUX_HOOK.contains("while :; do"));
        assert!(MARKLINUX_HOOK.contains("sleep 3600"));
        assert!(MARKLINUX_HOOK.contains("mount -t squashfs"));
        assert!(MARKLINUX_HOOK.contains("mount -t overlay"));
        assert!(MARKLINUX_HOOK.contains("${newroot}/usr/lib/systemd/systemd"));
        assert!(MARKLINUX_HOOK.contains("${newroot}/sbin/init"));
        assert!(MARKLINUX_HOOK.contains("losetup --find --show --read-only"));
        assert!(!MARKLINUX_HOOK.contains("exec /bin/sh"));
        assert!(!MARKLINUX_HOOK.contains("exec sh"));
    }

    #[test]
    fn install_hook_pulls_required_runtime_tools() {
        for binary in ["losetup", "lsblk", "mount", "umount", "blkid", "blockdev"] {
            assert!(
                MARKLINUX_INSTALL.contains(&format!("add_binary \"{}\"", binary)),
                "install hook is missing add_binary for {}",
                binary
            );
        }
        for module in ["loop", "squashfs", "overlay", "cdrom", "sr_mod", "isofs"] {
            assert!(
                MARKLINUX_INSTALL.contains(&format!("add_module \"{}\"", module)),
                "install hook is missing add_module for {}",
                module
            );
        }
        assert!(MARKLINUX_INSTALL.contains("add_runscript"));
    }

    #[test]
    fn mkinitcpio_config_preloads_iso9660_and_scsi_cdrom_modules() {
        let modules = MKINITCPIO_CONFIG
            .lines()
            .find(|line| line.starts_with("MODULES="))
            .expect("MODULES line");
        for module in ["loop", "squashfs", "overlay", "isofs", "sr_mod"] {
            assert!(
                modules.contains(module),
                "MODULES is missing {} needed before the marklinux hook runs",
                module
            );
        }
    }

    #[test]
    fn mkinitcpio_config_orders_marklinux_before_block() {
        let hooks = MKINITCPIO_CONFIG
            .lines()
            .find(|line| line.starts_with("HOOKS="))
            .expect("HOOKS line");
        let marklinux = hooks.find("marklinux").expect("marklinux hook");
        let block = hooks.find("block").expect("block hook");
        assert!(marklinux < block);
        assert!(MKINITCPIO_CONFIG.contains("COMPRESSION=\"zstd\""));
    }

    #[test]
    fn kernel_version_validation_rejects_traversal() {
        let temp = tempfile::tempdir().unwrap();
        let error = validate_kernel_version(temp.path(), "../../etc").unwrap_err();
        assert!(error.to_string().contains("Invalid kernel version"));
    }

    #[test]
    fn kernel_version_validation_reports_missing_modules() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join("usr/lib/modules/6.1.0")).unwrap();
        fs::write(temp.path().join("usr/lib/modules/6.1.0/modules.dep"), b"").unwrap();

        assert!(validate_kernel_version(temp.path(), "6.1.0").is_ok());
        let error = validate_kernel_version(temp.path(), "7.0.0").unwrap_err();
        assert!(
            error
                .to_string()
                .contains("Kernel modules for 7.0.0 are missing")
        );
        assert!(error.to_string().contains("6.1.0"));
    }

    #[test]
    fn generate_rejects_missing_squashfs() {
        let temp = tempfile::tempdir().unwrap();
        let output = temp.path().join(INITRAMFS_FILENAME);
        let error = generate_live_initramfs(
            Path::new("/nonexistent/marklinux/airootfs.sfs"),
            "7.3.6-arch1-1",
            &output,
        )
        .unwrap_err();
        assert!(error.to_string().contains("Live rootfs squashfs not found"));
        assert!(!output.exists());
    }

    #[test]
    fn validation_accepts_mkinitcpio_systemd_udev_path() {
        let archive = newc_archive(&[
            ("init", b"#!/usr/bin/ash"),
            ("config", b""),
            ("hooks/marklinux", b""),
            ("usr/bin/ash", b""),
            ("usr/bin/switch_root", b""),
            ("usr/bin/losetup", b""),
            ("usr/bin/lsblk", b""),
            ("usr/bin/mount", b""),
            ("usr/bin/umount", b""),
            ("usr/bin/blkid", b""),
            ("usr/bin/blockdev", b""),
            ("usr/lib/systemd/systemd-udevd", b""),
            (
                "usr/lib/modules/1.2.3/kernel/fs/squashfs/squashfs.ko.zst",
                b"x",
            ),
            (
                "usr/lib/modules/1.2.3/kernel/fs/overlayfs/overlay.ko.zst",
                b"x",
            ),
            (
                "usr/lib/modules/1.2.3/kernel/drivers/block/loop.ko.zst",
                b"x",
            ),
        ]);
        let temp = tempfile::tempdir().unwrap();
        let image = temp.path().join("initramfs.img");
        fs::write(&image, &archive).unwrap();
        validate_live_initramfs_layout(&image).unwrap();
    }

    #[test]
    fn validation_rejects_missing_image() {
        let temp = tempfile::tempdir().unwrap();
        let error = validate_live_initramfs_layout(&temp.path().join("absent.img")).unwrap_err();
        assert!(error.to_string().contains("Initramfs not found"));
    }
}
