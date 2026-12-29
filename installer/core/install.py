#!/usr/bin/env python3
"""Mark Linux real installation engine.

Installs Mark Linux onto a dedicated partition, unallocated GPT space, or a
full target disk: formats the selected target partition(s), copies the live
read-only root filesystem into it, configures users / locale / boot, and
verifies the result.

This module never writes to the live environment and refuses to run against
the medium it was started from. It is the privileged backend behind the
graphical and CLI installer fronts.
"""

from __future__ import annotations

import argparse
import errno
import fcntl
import hashlib
import json
import os
import re
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import threading
from contextlib import contextmanager
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Any, Callable, Iterator, Sequence

from partition import (
    BootloaderType,
    DiskLayoutPlan,
    DualBootPlan,
    FilesystemType,
    GPT_TYPE_LINUX_ROOT_X86_64,
    GPT_TYPE_LINUX_SWAP,
    InstallMode,
    PartitionInfo,
    PartitionInstallPlan,
    StorageTopology,
    WindowsBootInfo,
    calculate_erase_disk_layout,
    detect_live_medium_disks,
    inspect_live_storage_topology,
    is_device_or_partition_of,
    is_partition_path,
    is_whole_disk_path,
    parent_disk_for_partition,
    validate_dualboot_plan,
    validate_partition_install_plan,
    validate_target_disk,
    verify_storage_fingerprint,
)


MINIMUM_DISK_BYTES = 20 * 1024**3  # 20 GiB planning minimum
MIN_ESP_FREE_BYTES = 16 * 1024 * 1024  # 16 MiB minimum free space on reused ESP
REQUIRED_TARGET_ROOT = Path("/mnt")
INSTALLER_LABEL = "MarkLinux"
CONFIRM_TOKEN_DEFAULT = Path("/tmp/marklinux-installer.confirm")
DEFAULT_INSTALL_LOCK_FILE = Path("/run/marklinux-installer.lock")
FALLBACK_INSTALL_LOG_PATH = Path("/run/marklinux-install.log")
CONFIRM_TOKEN_CONTENT = "ERASE"
CONFIRM_TOKEN_PARTITION_INSTALL = "INSTALL"
CONFIRM_TOKEN_DUALBOOT_CONTENT = CONFIRM_TOKEN_PARTITION_INSTALL
CONFIRM_TOKEN_MAX_BYTES = 4096
UUID_PATTERN = re.compile(r"^[0-9A-Fa-f-]+$")
BOOTMGFW_RELPATH_PATTERN = re.compile(r"^/[A-Za-z0-9_./-]+$")
COMPETING_DISPLAY_MANAGERS = (
    "lightdm.service",
    "gdm.service",
    "lxdm.service",
    "greetd.service",
)
SDDM_STATE_CONF_CONTENT = (
    "[Last]\n"
    "Session=/usr/share/wayland-sessions/mark-hyprland.desktop\n"
)

DEVICE_PATTERN = re.compile(r"^/dev/(?:sd[a-z]+|vd[a-z]+|xvd[a-z]+|nvme[0-9]+n[0-9]+|mmcblk[0-9]+)$")
USERNAME_PATTERN = re.compile(r"^[a-z_][a-z0-9_-]{0,31}$")
TIMEZONE_PATTERN = re.compile(r"^[A-Za-z0-9_+-]+(?:/[A-Za-z0-9_+.-]+)*$")
PERFORMANCE_PROFILES = {"Ultra Lite", "Balanced", "Cinematic", "Custom"}
PERFORMANCE_PROFILE_KEYS = {
    "Ultra Lite": "ultra-lite",
    "Balanced": "balanced",
    "Cinematic": "cinematic",
    "Custom": "custom",
}
KEYBOARD_LAYOUTS = (
    "us", "vn", "gb", "de", "fr", "es", "it", "pt", "br", "ru",
    "cn", "jp", "kr", "au", "ca", "pl", "nl", "se", "no", "dk", "fi", "ch",
)
CONSOLE_KEYMAP_MAP: dict[str, str] = {
    "us": "us",
    "vn": "us",
    "gb": "uk",
    "de": "de-latin1",
    "fr": "fr",
    "es": "es",
    "it": "it",
    "pt": "pt-latin1",
    "br": "br-abnt2",
    "ru": "ru",
    "cn": "us",
    "jp": "jp106",
    "kr": "us",
    "au": "us",
    "ca": "cf",
    "pl": "pl",
    "nl": "nl",
    "se": "sv-latin1",
    "no": "no",
    "dk": "dk",
    "fi": "fi",
    "ch": "sg",
}
KEYBOARD_VARIANT_PATTERN = re.compile(r"^[a-z0-9][a-z0-9_-]{0,31}$")
LOCALE_PATTERN = re.compile(r"^(?:C\.UTF-8|[a-z]{2,3}(?:_[A-Z]{2})?\.UTF-8(?:@[A-Za-z]+)?)$")
DATE_FORMATS = ("24h-iso", "24h-dmy", "12h-mdy")
DEFAULT_SUPPORTED_LOCALES_PATH = Path("/usr/share/i18n/SUPPORTED")
FIRSTBOOT_DROPIN_CONTENT = (
    "[Unit]\n"
    "Description=Initial Setup (non-interactive Mark Linux defaults)\n"
    "\n"
    "[Service]\n"
    "# Clear upstream interactive --prompt-* flags so boot never blocks on a blue\n"
    "# terminal UI asking for timezone, locale, keymap, or root password.\n"
    "# All user settings are configured by the Mark Linux graphical installer.\n"
    "# Without --force, systemd-firstboot never overwrites existing config files,\n"
    "# keeping manual installs and migrated systems intact.\n"
    "ExecStart=\n"
    "ExecStart=/usr/bin/systemd-firstboot --timezone=UTC --locale=C.UTF-8 --keymap=us --welcome=no --chrome=no --mute-console=no\n"
    "StandardInput=null\n"
    "StandardOutput=journal\n"
    "StandardError=journal\n"
    "TTYReset=no\n"
)
RESERVED_USERNAMES = {
    "root", "daemon", "bin", "sys", "nobody", "sync", "games", "mail", "man",
    "lp", "proxy", "shutdown", "halt", "systemd-network", "systemd-resolve",
    "systemd-timesyncd", "systemd-journal-remote", "systemd-remount-maker",
}
DEFAULT_ARCH_MIRRORLIST = (
    "## Mark Linux default Arch Linux mirrorlist (official HTTPS worldwide mirrors)\n"
    "Server = https://geo.mirror.pkgbuild.com/$repo/os/$arch\n"
    "Server = https://fastly.mirror.pkgbuild.com/$repo/os/$arch\n"
    "Server = https://mirror.rackspace.com/archlinux/$repo/os/$arch\n"
)
REQUIRED_TOOLS = (
    "wipefs", "sgdisk", "mkfs.fat", "mkswap", "mkfs.ext4", "mkfs.btrfs",
    "tar", "cp", "rm", "findmnt", "blkid", "mount", "umount", "swapon", "swapoff",
    "chroot", "arch-chroot", "genfstab",
    "grub-install", "grub-mkconfig", "mkinitcpio", "useradd", "userdel", "groupdel", "chpasswd",
    "locale-gen", "hwclock", "systemctl", "udevadm", "blockdev", "partprobe", "sync",
    "pacman-key",
)
CHROOT_ENV = {
    "PATH": "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
    "HOME": "/root",
    "LANG": "C",
    "TERM": "xterm-256color",
}
LIVE_INSTALL_DIR = "marklinux"
LIVE_BOOT_FLAVOR_SETS = (
    ("vmlinuz-linux-zen", "initramfs-linux-zen.img"),
    ("vmlinuz-linux", "initramfs-linux.img"),
)
KERNEL_PKGBASE_PATTERN = re.compile(r"^[a-z0-9][a-z0-9._+-]*$")
KERNEL_BZIMAGE_MAGIC_OFFSET = 0x202
KERNEL_MIN_IMAGE_BYTES = 1024 * 1024
LIVE_MICROCODE_FILES = (
    "intel-ucode.img",
    "amd-ucode.img",
)


class InstallError(RuntimeError):
    """Raised when an installation step fails or a safety check triggers."""


class InstallCancelledError(InstallError):
    """Raised when installation is cancelled (e.g. by SIGTERM or SIGINT)."""

    def __init__(self, message: str = "Installation cancelled.", *, signum: int | None = None) -> None:
        super().__init__(message)
        self.signum = signum


def normalize_install_mode(mode: str | InstallMode) -> InstallMode:
    """Normalize CLI or API install mode string into an InstallMode enum."""
    if isinstance(mode, InstallMode):
        return mode
    normalized = (mode or "erase_disk").strip().lower()
    if normalized in ("erase", "erase_disk"):
        return InstallMode.ERASE_DISK
    return InstallMode(normalized)


@dataclass(frozen=True)
class InstallConfig:
    disk_path: str
    disk_size_bytes: int
    username: str
    full_name: str
    timezone: str
    keyboard_layout: str
    performance_profile: str
    filesystem: str
    include_swap: bool
    hostname: str
    locale: str = "en_US.UTF-8"
    region: str = ""
    date_format: str = "24h-iso"
    keyboard_variant: str = ""
    install_mode: InstallMode = InstallMode.ERASE_DISK
    root_partition: str | None = None
    efi_partition: str | None = None
    home_partition: str | None = None
    format_home: bool = False
    swap_partition: str | None = None
    free_start_sector: int | None = None
    expected_root_partuuid: str | None = None
    expected_efi_uuid: str | None = None
    windows_esp_uuid: str | None = None


def _human_size(size: int) -> str:
    return f"{size / 1024**3:.1f} GiB"


def resolve_console_keymap(layout: str, variant: str = "") -> str:
    """Map an XKB keyboard layout and optional variant to a Linux console keymap."""
    if layout not in CONSOLE_KEYMAP_MAP:
        raise ValueError(f"The keyboard layout {layout!r} is not supported.")
    if layout == "us" and variant == "dvorak":
        return "dvorak"
    if layout == "us" and variant == "colemak":
        return "colemak"
    return CONSOLE_KEYMAP_MAP[layout]


def _load_supported_utf8_locales(path: Path) -> set[str]:
    """Parse a glibc SUPPORTED locale list and return all UTF-8 locale names."""
    supported: set[str] = set()
    for raw_line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split()
        if len(parts) >= 2 and parts[1] == "UTF-8":
            supported.add(parts[0])
    return supported


def _is_locale_supported(locale: str, supported_utf8: set[str]) -> bool:
    if locale == "C.UTF-8":
        return True
    if locale in supported_utf8:
        return True
    # Glibc lists UTF-8-only locales (e.g. vi_VN, be_BY@latin) without the
    # redundant .UTF-8 suffix in /usr/share/i18n/SUPPORTED.
    return locale.replace(".UTF-8", "", 1) in supported_utf8


def validate_install_config(
    config: InstallConfig,
    zoneinfo_root: Path = Path("/usr/share/zoneinfo"),
    supported_locales_path: Path | None = None,
) -> None:
    """Validate installer inputs before any destructive action."""
    mode = normalize_install_mode(config.install_mode)
    if mode == InstallMode.ERASE_DISK:
        if not isinstance(config.disk_path, str) or not config.disk_path:
            raise ValueError("Target disk (--disk) is required in erase_disk mode.")
        if not DEVICE_PATTERN.fullmatch(config.disk_path):
            raise ValueError(f"Invalid target disk path: {config.disk_path}")
        if isinstance(config.disk_size_bytes, bool) or not isinstance(config.disk_size_bytes, int):
            raise TypeError("Disk size must be an integer number of bytes.")
        if config.disk_size_bytes < MINIMUM_DISK_BYTES:
            raise ValueError(f"Target disk is smaller than the {MINIMUM_DISK_BYTES / 1024**3:.0f} GiB minimum.")
    else:
        if config.disk_path and not is_whole_disk_path(config.disk_path):
            raise ValueError(f"Invalid target disk path: {config.disk_path}")
        if isinstance(config.disk_size_bytes, bool) or not isinstance(config.disk_size_bytes, int):
            raise TypeError("Disk size must be an integer number of bytes.")
        if config.disk_size_bytes > 0 and config.disk_size_bytes < MINIMUM_DISK_BYTES:
            raise ValueError(f"Target disk is smaller than the {MINIMUM_DISK_BYTES / 1024**3:.0f} GiB minimum.")
        if mode in (InstallMode.EXISTING_PARTITION, InstallMode.MANUAL):
            if not config.root_partition or not is_partition_path(config.root_partition):
                raise ValueError(
                    f"{mode.value} mode requires a valid partition path for --root-partition."
                )
        elif config.root_partition is not None and not is_partition_path(config.root_partition):
            raise ValueError(f"Invalid root partition path: {config.root_partition}")
        if config.efi_partition is not None and not is_partition_path(config.efi_partition):
            raise ValueError(f"Invalid EFI partition path: {config.efi_partition}")
        if config.home_partition is not None and not is_partition_path(config.home_partition):
            raise ValueError(f"Invalid home partition path: {config.home_partition}")
        if config.swap_partition is not None and not is_partition_path(config.swap_partition):
            raise ValueError(f"Invalid swap partition path: {config.swap_partition}")
        if config.free_start_sector is not None and (
            isinstance(config.free_start_sector, bool)
            or not isinstance(config.free_start_sector, int)
            or config.free_start_sector < 0
        ):
            raise ValueError("free_start_sector must be a non-negative integer.")
        for field_name, uuid_val in (
            ("expected_root_partuuid", config.expected_root_partuuid),
            ("expected_efi_uuid", config.expected_efi_uuid),
            ("windows_esp_uuid", config.windows_esp_uuid),
        ):
            if uuid_val is not None and not UUID_PATTERN.fullmatch(uuid_val):
                raise ValueError(f"Invalid {field_name}: {uuid_val!r}")
    if not isinstance(config.username, str) or not USERNAME_PATTERN.fullmatch(config.username) or config.username in RESERVED_USERNAMES:
        raise ValueError("Choose a lowercase account name starting with a letter or underscore.")
    if not isinstance(config.full_name, str) or not config.full_name.strip():
        raise ValueError("A human friendly account name is required.")
    if (
        not isinstance(config.timezone, str)
        or not config.timezone
        or not TIMEZONE_PATTERN.fullmatch(config.timezone)
        or any(segment in ("", ".", "..") for segment in config.timezone.split("/"))
    ):
        raise ValueError("The time zone name is invalid.")
    timezone_path = (zoneinfo_root / config.timezone).resolve()
    if not timezone_path.is_relative_to(zoneinfo_root.resolve()) or not timezone_path.is_file():
        raise ValueError("The selected time zone is not available in this live environment.")
    if config.keyboard_layout not in KEYBOARD_LAYOUTS:
        raise ValueError(f"The keyboard layout {config.keyboard_layout!r} is not supported.")
    if not isinstance(config.keyboard_variant, str):
        raise ValueError("The keyboard variant must be a string.")
    if config.keyboard_variant and not KEYBOARD_VARIANT_PATTERN.fullmatch(config.keyboard_variant):
        raise ValueError(f"The keyboard variant {config.keyboard_variant!r} is not valid.")
    if not isinstance(config.locale, str) or not LOCALE_PATTERN.fullmatch(config.locale):
        raise ValueError(f"The locale {config.locale!r} is not valid.")
    if not isinstance(config.region, str):
        raise ValueError("The regional locale must be a string.")
    if config.region and not LOCALE_PATTERN.fullmatch(config.region):
        raise ValueError(f"The regional locale {config.region!r} is not valid.")
    if config.date_format not in DATE_FORMATS:
        raise ValueError(f"The date format {config.date_format!r} is not supported.")

    locales_file: Path | None
    if supported_locales_path is not None:
        if not supported_locales_path.is_file():
            raise ValueError(f"Supported locales file does not exist: {supported_locales_path}")
        locales_file = supported_locales_path
    elif DEFAULT_SUPPORTED_LOCALES_PATH.is_file():
        locales_file = DEFAULT_SUPPORTED_LOCALES_PATH
    else:
        locales_file = None

    if locales_file is not None:
        supported_utf8 = _load_supported_utf8_locales(locales_file)
        if not _is_locale_supported(config.locale, supported_utf8):
            raise ValueError(f"The locale {config.locale!r} is not supported in this live environment.")
        if config.region and not _is_locale_supported(config.region, supported_utf8):
            raise ValueError(f"The regional locale {config.region!r} is not supported in this live environment.")

    if config.performance_profile not in PERFORMANCE_PROFILES:
        raise ValueError("The performance profile is not supported.")
    if config.filesystem not in ("ext4", "btrfs"):
        raise ValueError("The filesystem must be ext4 or btrfs.")
    if not isinstance(config.hostname, str) or not re.fullmatch(r"[a-z0-9][a-z0-9-]{0,30}", config.hostname):
        raise ValueError("The hostname is invalid.")


def partition_path(disk_path: str, number: int) -> str:
    """Return the block device path of a numbered GPT partition."""
    stem = disk_path.removeprefix("/dev/")
    separator = "p" if stem.startswith(("nvme", "mmcblk", "loop")) else ""
    return f"/dev/{stem}{separator}{number}"


def partition_for(layout: DiskLayoutPlan, mount_point: str) -> Any:
    for partition in layout.partitions:
        if partition.mount_point == mount_point:
            return partition
    raise ValueError(f"No partition planned for mount point: {mount_point}")


def _openpgp_blob_has_secret_packet(blob: bytes) -> bool:
    """Detect RFC 4880 Tag-5 (Secret-Key) or Tag-7 (Secret-Subkey) binary packets."""
    if not blob or not (blob[0] & 0x80):
        return False
    idx = 0
    n = len(blob)
    while idx < n:
        ctb = blob[idx]
        if not (ctb & 0x80):
            break
        idx += 1
        if ctb & 0x40:
            tag = ctb & 0x3F
            if idx >= n:
                break
            first = blob[idx]
            idx += 1
            if first < 192:
                plen = first
            elif first < 224:
                if idx >= n:
                    break
                plen = ((first - 192) << 8) + blob[idx] + 192
                idx += 1
            elif first == 255:
                if idx + 4 > n:
                    break
                plen = int.from_bytes(blob[idx : idx + 4], "big")
                idx += 4
            else:
                return tag in (5, 7)
        else:
            tag = (ctb >> 2) & 0x0F
            ltype = ctb & 0x03
            if ltype == 0:
                if idx >= n:
                    break
                plen = blob[idx]
                idx += 1
            elif ltype == 1:
                if idx + 2 > n:
                    break
                plen = int.from_bytes(blob[idx : idx + 2], "big")
                idx += 2
            elif ltype == 2:
                if idx + 4 > n:
                    break
                plen = int.from_bytes(blob[idx : idx + 4], "big")
                idx += 4
            else:
                plen = n - idx
        if tag in (5, 7):
            return True
        idx += plen
    return False


def validate_pacman_conf_siglevel(text: str) -> None:
    """Fail closed if pacman.conf disables or weakens PGP signature verification.

    Enforces last-wins semantics for global [options] SigLevel and per-repo overrides,
    and rejects all Never/TrustAll forms including Package* and Database* prefixes.
    """
    section = ""
    global_siglevel = ""
    has_custom_section = False
    custom_siglevel = ""
    repo_siglevels: dict[str, str] = {}
    forbidden_re = re.compile(r"^(?:Package|Database)?(?:Never|TrustAll)$")

    for raw in text.splitlines():
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        if line.startswith("[") and line.endswith("]"):
            section = line[1:-1].strip()
            if section == "marklinux-custom":
                has_custom_section = True
            continue
        m = re.match(r"^(LocalFile|RemoteFile)?SigLevel\s*=\s*(.+)$", line)
        if not m:
            continue
        prefix, val = m.group(1) or "", m.group(2).strip()
        tokens = val.split()
        for tok in tokens:
            if forbidden_re.fullmatch(tok):
                raise InstallError(
                    f"Forbidden insecure pacman SigLevel token {tok!r} in [{section or 'global'}]: {line}"
                )
        if not prefix:
            if section == "options":
                global_siglevel = val
            elif section == "marklinux-custom":
                custom_siglevel = val
            elif section:
                repo_siglevels[section] = val

    global_tokens = set(global_siglevel.split())
    if not ({"Required", "PackageRequired"} & global_tokens) or ({"Optional", "PackageOptional"} & global_tokens):
        raise InstallError(
            "Final global [options] SigLevel in /etc/pacman.conf must enforce Required package signatures."
        )
    for repo_name, rval in repo_siglevels.items():
        rtoks = set(rval.split())
        if not ({"Required", "PackageRequired"} & rtoks) or ({"Optional", "PackageOptional"} & rtoks):
            raise InstallError(
                f"Repository [{repo_name}] in /etc/pacman.conf weakens SigLevel: {rval}"
            )
    if has_custom_section:
        custom_tokens = set(custom_siglevel.split())
        if (
            not ({"Required", "PackageRequired"} & custom_tokens)
            or "DatabaseRequired" not in custom_tokens
            or ({"Optional", "PackageOptional", "DatabaseOptional"} & custom_tokens)
        ):
            raise InstallError(
                "[marklinux-custom] in /etc/pacman.conf must enforce SigLevel = Required DatabaseRequired."
            )


def render_fstab(
    root_uuid: str,
    esp_uuid: str,
    root_filesystem: str = "ext4",
    swap_uuid: str | None = None,
    esp_mount_point: str = "/boot",
    home_uuid: str | None = None,
    home_filesystem: str | None = None,
) -> str:
    lines = ["# <fs>       <mount>   <type>    <options>           0      1"]
    if swap_uuid:
        lines.append(f"UUID={swap_uuid}\tnone\tswap\tsw\t0\t0")
    lines.append(f"UUID={root_uuid}\t/\t{root_filesystem}\tdefaults,noatime\t0\t1")
    if home_uuid:
        resolved_home_fs = home_filesystem or root_filesystem
        lines.append(f"UUID={home_uuid}\t/home\t{resolved_home_fs}\tdefaults,noatime\t0\t2")
    lines.append(f"UUID={esp_uuid}\t{esp_mount_point}\tvfat\tumask=0077,noatime\t0\t2")
    return "\n".join(lines) + "\n"


def render_grub_default(dual_boot: bool = False) -> str:
    timeout = 5 if dual_boot else 3
    disable_os_prober = "true" if dual_boot else "false"
    return (
        "GRUB_DEFAULT=0\n"
        f"GRUB_TIMEOUT={timeout}\n"
        'GRUB_DISTRIBUTOR="Mark Linux"\n'
        "GRUB_CMDLINE_LINUX=\"loglevel=3 quiet\"\n"
        'GRUB_CMDLINE_LINUX_DEFAULT="loglevel=3 quiet"\n'
        "GRUB_ENABLE_BLUETOOTH=false\n"
        f"GRUB_DISABLE_OS_PROBER={disable_os_prober}\n"
        "GRUB_DISABLE_RECOVERY=false\n"
    )


def render_windows_grub_custom(
    windows_esp_uuid: str,
    bootmgfw_relpath: str = "/EFI/Microsoft/Boot/bootmgfw.efi",
) -> str:
    """Render an executable /etc/grub.d/40_custom script for UEFI Windows chainloading."""
    if not isinstance(windows_esp_uuid, str) or not UUID_PATTERN.fullmatch(windows_esp_uuid):
        raise ValueError(f"Invalid Windows ESP UUID: {windows_esp_uuid!r}")
    if (
        not isinstance(bootmgfw_relpath, str)
        or not BOOTMGFW_RELPATH_PATTERN.fullmatch(bootmgfw_relpath)
        or ".." in bootmgfw_relpath.split("/")
    ):
        raise ValueError(f"Invalid Windows boot manager relative path: {bootmgfw_relpath!r}")
    return (
        "#!/bin/sh\n"
        "exec tail -n +3 $0\n"
        "# Generated by Mark Linux installer for deterministic UEFI Windows dual-boot.\n"
        "menuentry 'Windows Boot Manager' --class windows --class os {\n"
        "    insmod part_gpt\n"
        "    insmod fat\n"
        f"    search --no-floppy --fs-uuid --set=root {windows_esp_uuid}\n"
        f"    chainloader {bootmgfw_relpath}\n"
        "}\n"
    )


def _find_efi_file_in_dir(mount_root: Path, segments: Sequence[str]) -> Path | None:
    """Case-insensitively locate a relative path under a FAT32 ESP mount_root."""
    current = mount_root
    for segment in segments:
        target_lower = segment.lower()
        try:
            entries = list(current.iterdir())
        except OSError:
            return None
        matched = next((entry for entry in entries if entry.name.lower() == target_lower), None)
        if matched is None:
            return None
        current = matched
    return current if current.is_file() else None


def _find_windows_boot_manager_in_dir(mount_root: Path) -> Path | None:
    """Case-insensitively locate EFI/Microsoft/Boot/bootmgfw.efi under mount_root."""
    return _find_efi_file_in_dir(mount_root, ("efi", "microsoft", "boot", "bootmgfw.efi"))


def _sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(65536), b""):
            digest.update(chunk)
    return digest.hexdigest()


def probe_esp_for_windows_boot_manager(
    esp_path: str,
    mountpoints: list[str] | None = None,
) -> tuple[bool, str | None]:
    """Read-only probe of a FAT32 ESP for Windows Boot Manager (bootmgfw.efi).

    If the ESP is already mounted, inspects its existing mountpoint read-only.
    Otherwise, when running as root, mounts read-only under /run/marklinux-esp-probe-*,
    inspects, and unconditionally unmounts and removes the temporary directory.
    """
    existing_mounts = [mp for mp in (mountpoints or []) if isinstance(mp, str) and mp.strip()]
    if existing_mounts:
        for mp in existing_mounts:
            if _find_windows_boot_manager_in_dir(Path(mp)) is not None:
                return (True, "/EFI/Microsoft/Boot/bootmgfw.efi")
        return (False, None)

    if os.geteuid() != 0:
        return (False, None)

    tmpdir: str | None = None
    mounted = False
    try:
        tmpdir = tempfile.mkdtemp(prefix="marklinux-esp-probe-", dir="/run")
        result = subprocess.run(
            ["mount", "-t", "vfat", "-o", "ro", esp_path, tmpdir],
            capture_output=True,
            text=True,
            check=False,
        )
        if result.returncode != 0:
            return (False, None)
        mounted = True
        if _find_windows_boot_manager_in_dir(Path(tmpdir)) is not None:
            return (True, "/EFI/Microsoft/Boot/bootmgfw.efi")
        return (False, None)
    except OSError:
        return (False, None)
    finally:
        if mounted and tmpdir:
            subprocess.run(["umount", tmpdir], capture_output=True, text=True, check=False)
        if tmpdir:
            try:
                os.rmdir(tmpdir)
            except OSError:
                pass


def render_locale_gen(locale: str, region: str = "") -> str:
    """Render /etc/locale.gen with en_US.UTF-8 plus requested UTF-8 locales."""
    entries: list[str] = ["en_US.UTF-8 UTF-8"]
    for candidate in (locale, region):
        if candidate and candidate != "C.UTF-8":
            entry = f"{candidate} UTF-8"
            if entry not in entries:
                entries.append(entry)
    return "\n".join(entries) + "\n"


def render_locale_conf(locale: str, region: str = "") -> str:
    """Render /etc/locale.conf with LANG and optional regional LC_* overrides."""
    lines = [f"LANG={locale}"]
    if region and region != locale:
        for category in (
            "LC_TIME",
            "LC_NUMERIC",
            "LC_MONETARY",
            "LC_MEASUREMENT",
            "LC_PAPER",
            "LC_ADDRESS",
            "LC_TELEPHONE",
        ):
            lines.append(f"{category}={region}")
    return "\n".join(lines) + "\n"


def render_vconsole_conf(keyboard_layout: str, keyboard_variant: str = "") -> str:
    """Render /etc/vconsole.conf using the resolved Linux console keymap."""
    keymap = resolve_console_keymap(keyboard_layout, keyboard_variant)
    return f"KEYMAP={keymap}\nFONT=lat9w-16\n"


def render_xorg_keyboard_conf(keyboard_layout: str, keyboard_variant: str = "") -> str:
    """Render /etc/X11/xorg.conf.d/00-keyboard.conf for Xorg/SDDM."""
    if keyboard_layout not in KEYBOARD_LAYOUTS:
        raise ValueError(f"The keyboard layout {keyboard_layout!r} is not supported.")
    if keyboard_variant and not KEYBOARD_VARIANT_PATTERN.fullmatch(keyboard_variant):
        raise ValueError(f"The keyboard variant {keyboard_variant!r} is not valid.")
    lines = [
        "# Written by the Mark Linux installer.",
        'Section "InputClass"',
        '        Identifier "system-keyboard"',
        '        MatchIsKeyboard "on"',
        f'        Option "XkbLayout" "{keyboard_layout}"',
    ]
    if keyboard_variant:
        lines.append(f'        Option "XkbVariant" "{keyboard_variant}"')
    lines.append("EndSection")
    return "\n".join(lines) + "\n"


_HYPR_INPUT_LINE_RE = re.compile(r"^(\s*input\s*=\s*\{)(.*)(\}\s*,?\s*)$")
_HYPR_KB_LAYOUT_RE = re.compile(r'\bkb_layout\s*=\s*"[^"]*"')
_HYPR_KB_VARIANT_VALUE_RE = re.compile(r'\bkb_variant\s*=\s*"[^"]*"')
_HYPR_KB_VARIANT_LEADING_COMMA_RE = re.compile(r',\s*\bkb_variant\s*=\s*"[^"]*"')
_HYPR_KB_VARIANT_TRAILING_COMMA_RE = re.compile(r'\bkb_variant\s*=\s*"[^"]*"\s*,\s*')


def patch_hyprland_keyboard_config(
    content: str,
    keyboard_layout: str,
    keyboard_variant: str = "",
) -> str:
    """Safely update kb_layout and optional kb_variant inside hyprland.lua's input block."""
    if keyboard_layout not in KEYBOARD_LAYOUTS:
        raise ValueError(f"The keyboard layout {keyboard_layout!r} is not supported.")
    if keyboard_variant and not KEYBOARD_VARIANT_PATTERN.fullmatch(keyboard_variant):
        raise ValueError(f"The keyboard variant {keyboard_variant!r} is not valid.")

    output_lines: list[str] = []
    for raw_line in content.splitlines(keepends=True):
        if raw_line.endswith("\r\n"):
            line_body, line_ending = raw_line[:-2], "\r\n"
        elif raw_line.endswith("\n"):
            line_body, line_ending = raw_line[:-1], "\n"
        else:
            line_body, line_ending = raw_line, ""

        match = _HYPR_INPUT_LINE_RE.match(line_body)
        if not match:
            output_lines.append(raw_line)
            continue

        prefix, body, suffix = match.groups()
        has_variant = _HYPR_KB_VARIANT_VALUE_RE.search(body) is not None
        if has_variant:
            if keyboard_variant:
                body = _HYPR_KB_VARIANT_VALUE_RE.sub(
                    lambda _m: f'kb_variant = "{keyboard_variant}"',
                    body,
                    count=1,
                )
            else:
                if _HYPR_KB_VARIANT_LEADING_COMMA_RE.search(body):
                    body = _HYPR_KB_VARIANT_LEADING_COMMA_RE.sub("", body, count=1)
                elif _HYPR_KB_VARIANT_TRAILING_COMMA_RE.search(body):
                    body = _HYPR_KB_VARIANT_TRAILING_COMMA_RE.sub("", body, count=1)
                else:
                    body = _HYPR_KB_VARIANT_VALUE_RE.sub("", body, count=1)

        if _HYPR_KB_LAYOUT_RE.search(body):
            layout_replacement = f'kb_layout = "{keyboard_layout}"'
            if keyboard_variant and not has_variant:
                layout_replacement += f', kb_variant = "{keyboard_variant}"'
            body = _HYPR_KB_LAYOUT_RE.sub(
                lambda _m: layout_replacement,
                body,
                count=1,
            )
        else:
            insertion = f'kb_layout = "{keyboard_layout}"'
            if keyboard_variant and not has_variant:
                insertion += f', kb_variant = "{keyboard_variant}"'
            stripped_body = body.strip()
            if stripped_body:
                body = f" {insertion}, {stripped_body} "
            else:
                body = f" {insertion} "

        output_lines.append(f"{prefix}{body}{suffix}{line_ending}")

    return "".join(output_lines)


def render_regional_metadata_json(config: InstallConfig) -> str:
    """Render regional settings metadata JSON for installed desktop utilities."""
    payload = {
        "locale": config.locale,
        "region": config.region or config.locale,
        "date_format": config.date_format,
        "timezone": config.timezone,
        "keyboard_layout": config.keyboard_layout,
        "keyboard_variant": config.keyboard_variant,
    }
    return json.dumps(payload, indent=2) + "\n"


def _mkfs_partition_command(filesystem: str, partition: str, label: str) -> list[str]:
    if filesystem == "btrfs":
        return ["/usr/sbin/mkfs.btrfs", "-f", "-L", label, partition]
    if filesystem == "ext4":
        return ["/usr/sbin/mkfs.ext4", "-F", "-L", label, partition]
    raise ValueError(f"Unsupported root filesystem: {filesystem}")


def mkfs_root_command(filesystem: str, root_partition: str) -> list[str]:
    """Return the exact mkfs command with filesystem-appropriate force flag."""
    return _mkfs_partition_command(filesystem, root_partition, "MarkLinux-Root")


def unallocated_sgdisk_commands(plan: PartitionInstallPlan) -> list[list[str]]:
    """Build strictly non-destructive additive sgdisk commands for unallocated-space mode.

    Never emits wipefs or sgdisk --zap-all; only creates new partition(s) in
    pre-validated unallocated sectors and verifies the GPT table.
    """
    if plan.mode not in (InstallMode.UNALLOCATED, InstallMode.ALONGSIDE):
        raise ValueError(
            f"unallocated_sgdisk_commands requires UNALLOCATED or ALONGSIDE mode, got {plan.mode.value}"
        )
    if plan.new_root_start_sector is None or plan.new_root_end_sector is None:
        raise ValueError("PartitionInstallPlan is missing new root sector boundaries.")

    commands: list[list[str]] = []
    if plan.new_swap_start_sector is not None and plan.new_swap_end_sector is not None:
        commands.append(
            [
                "sgdisk",
                "-n",
                f"0:{plan.new_swap_start_sector}:{plan.new_swap_end_sector}",
                "-t",
                f"0:{GPT_TYPE_LINUX_SWAP}",
                "-c",
                "0:MarkLinux-Swap",
                plan.disk_path,
            ]
        )
    commands.append(
        [
            "sgdisk",
            "-n",
            f"0:{plan.new_root_start_sector}:{plan.new_root_end_sector}",
            "-t",
            f"0:{GPT_TYPE_LINUX_ROOT_X86_64}",
            "-c",
            "0:MarkLinux-Root",
            plan.disk_path,
        ]
    )
    commands.append(["sgdisk", "-v", plan.disk_path])
    return commands


# Backward-compatible alias for earlier callers/tests.
alongside_sgdisk_commands = unallocated_sgdisk_commands


def sgdisk_commands(layout: DiskLayoutPlan) -> list[list[str]]:
    commands: list[list[str]] = [
        ["wipefs", "-a", layout.device_path],
        ["sgdisk", "--zap-all", layout.device_path],
    ]
    for partition in layout.partitions:
        commands.append(
            [
                "sgdisk",
                "-n",
                f"{partition.number}:{partition.start_sector}:{partition.end_sector}",
                "-t",
                f"{partition.number}:{partition.type_guid}",
                "-c",
                f"{partition.number}:{partition.name}",
                layout.device_path,
            ]
        )
    commands.append(["sgdisk", "-v", layout.device_path])
    commands.append(["udevadm", "settle"])
    return commands


def grub_efi_commands(no_nvram: bool = False) -> list[list[str]]:
    no_nvram_flag = ["--no-nvram"] if no_nvram else []
    return [
        [
            "chroot", str(REQUIRED_TARGET_ROOT), "/usr/bin/grub-install", "--target=x86_64-efi",
            "--efi-directory=/boot", "--bootloader-id=MarkLinux", "--recheck", *no_nvram_flag,
        ],
        [
            "chroot", str(REQUIRED_TARGET_ROOT), "/usr/bin/grub-install", "--target=x86_64-efi",
            "--efi-directory=/boot", "--removable", "--recheck", "--no-nvram",
        ],
    ]


def grub_partition_efi_commands(
    efi_directory: str = "/boot/efi",
    boot_directory: str = "/boot",
    no_nvram: bool = False,
) -> list[list[str]]:
    """Build UEFI GRUB install commands for partition-based installs on an existing ESP.

    Never passes --removable so /EFI/BOOT/BOOTX64.EFI on an existing ESP is untouched.
    """
    cmd = [
        "chroot",
        str(REQUIRED_TARGET_ROOT),
        "/usr/bin/grub-install",
        "--target=x86_64-efi",
        f"--efi-directory={efi_directory}",
        f"--boot-directory={boot_directory}",
        "--bootloader-id=MarkLinux",
        "--recheck",
    ]
    if no_nvram:
        cmd.append("--no-nvram")
    return [cmd]


# Backward-compatible alias for earlier callers/tests.
grub_dualboot_efi_commands = grub_partition_efi_commands


def grub_bios_commands(disk_path: str) -> list[list[str]]:
    device = disk_path.removeprefix("/dev/")
    return [
        [
            "chroot", str(REQUIRED_TARGET_ROOT), "/usr/bin/grub-install", "--target=i386-pc",
            "--recheck", "--boot-directory=/boot", f"/dev/{device}",
        ]
    ]


def _terminate_process_safely(proc: Any) -> None:
    """Terminate an active subprocess (and its session process group when possible)."""
    if proc is None:
        return
    try:
        poll = getattr(proc, "poll", None)
        if callable(poll) and poll() is not None:
            return
    except Exception:
        pass

    pid = getattr(proc, "pid", None)
    if isinstance(pid, int) and pid > 0:
        try:
            pgid = os.getpgid(pid)
            if pgid != os.getpgrp():
                os.killpg(pgid, signal.SIGTERM)
            else:
                os.kill(pid, signal.SIGTERM)
        except (ProcessLookupError, PermissionError, OSError):
            pass

    terminate = getattr(proc, "terminate", None)
    if callable(terminate):
        try:
            terminate()
        except (ProcessLookupError, PermissionError, OSError):
            pass

    wait = getattr(proc, "wait", None)
    if callable(wait):
        try:
            wait(timeout=2)
            return
        except TypeError:
            # Mocked wait() without timeout parameter
            return
        except Exception:
            pass

    if isinstance(pid, int) and pid > 0:
        try:
            pgid = os.getpgid(pid)
            if pgid != os.getpgrp():
                os.killpg(pgid, signal.SIGKILL)
            else:
                os.kill(pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError, OSError):
            pass

    kill = getattr(proc, "kill", None)
    if callable(kill):
        try:
            kill()
        except (ProcessLookupError, PermissionError, OSError):
            pass


class CommandRunner:
    def __init__(self) -> None:
        self.log_path = Path("/tmp/marklinux-install.log")
        self.fallback_log_path = FALLBACK_INSTALL_LOG_PATH
        self._active_process: subprocess.Popen | None = None

    def _open_log_fd(self, path: Path) -> int:
        # O_NOFOLLOW refuses to write through a symlink; O_CREAT|O_APPEND
        # keeps the existing append behavior for genuine regular files.
        return os.open(
            path,
            os.O_WRONLY | os.O_CREAT | os.O_APPEND | os.O_NOFOLLOW,
            0o600,
        )

    def log(self, line: str) -> None:
        fd: int | None = None
        for candidate in (self.log_path, self.fallback_log_path):
            try:
                fd = self._open_log_fd(candidate)
                break
            except OSError:
                continue
        if fd is None:
            return
        with os.fdopen(fd, "a", encoding="utf-8") as stream:
            stream.write(line + "\n")

    def terminate_active_process(self) -> None:
        proc = self._active_process
        if proc is not None:
            _terminate_process_safely(proc)

    def run(
        self,
        argv: Sequence[str],
        *,
        check: bool = True,
        input_text: str | None = None,
        capture: bool = False,
    ) -> subprocess.CompletedProcess:
        argv = [str(part) for part in argv]
        command = " ".join(argv)
        self.log(f"$ {command}")
        proc = subprocess.Popen(
            argv,
            stdin=subprocess.PIPE if input_text is not None else None,
            stdout=subprocess.PIPE if capture else None,
            stderr=subprocess.PIPE if capture else None,
            text=True,
            start_new_session=True,
        )
        self._active_process = proc
        try:
            stdout, stderr = proc.communicate(input=input_text)
        except BaseException:
            _terminate_process_safely(proc)
            raise
        finally:
            self._active_process = None
        result = subprocess.CompletedProcess(argv, proc.returncode, stdout, stderr)
        if check and result.returncode != 0:
            detail = (result.stderr or result.stdout or "").strip()
            raise InstallError(f"Command failed with status {result.returncode}: {command}. {detail}")
        return result


class Installer:
    """Privileged, safety-gated real installation backend."""

    def __init__(
        self,
        config: InstallConfig,
        password: str,
        *,
        progress: Callable[[str, int | None], None] | None = None,
        progress_mode: bool = False,
        runner: CommandRunner | None = None,
        dry_run: bool = False,
        confirm_file: str | Path | None = None,
        cancel_file: str | Path | None = None,
        lock_file: str | Path | None = None,
        use_lock: bool | None = None,
    ) -> None:
        self.config = config
        self.password = password
        self._progress = progress or (lambda message, percent=None: None)
        self.progress_mode = progress_mode
        self._runner = runner or CommandRunner()
        self.dry_run = bool(dry_run)
        self._confirm_file = Path(confirm_file) if confirm_file else None
        self._cancel_file = Path(cancel_file) if cancel_file else None
        self._lock_file_override = Path(lock_file) if lock_file else None
        self._use_lock = (not self.dry_run) if use_lock is None else bool(use_lock)
        self._lock_fd: int | None = None
        self._percent = 0
        self.layout: DiskLayoutPlan | None = None
        self.partition_install_plan: PartitionInstallPlan | None = None
        self.target_root = REQUIRED_TARGET_ROOT
        self._root_mounted = False
        self._boot_mounted = False
        self._efi_mounted = False
        self._home_mounted = False
        self._swap_device: str | None = None
        self._windows_bootmgfw_sha256: str | None = None
        self._windows_bootmgfw_relpath: str = "/EFI/Microsoft/Boot/bootmgfw.efi"
        self._esp_bootx64_sha256: str | None = None
        self._target_root_uuid: str | None = None
        self._cancelled = False
        self._cancel_signal: int | None = None
        self._in_cleanup = False
        self._active_chroot_mounts: list[Path] = []
        self._active_processes: list[Any] = []

    def cancel(self, signum: int | None = None) -> None:
        """Mark the installation cancelled and terminate any active child process."""
        self._cancelled = True
        if signum is not None and self._cancel_signal is None:
            self._cancel_signal = signum
        terminate_runner = getattr(self._runner, "terminate_active_process", None)
        if callable(terminate_runner):
            try:
                terminate_runner()
            except Exception:
                pass
        for proc in list(self._active_processes):
            _terminate_process_safely(proc)

    def _check_cancelled(self) -> None:
        if not self._cancelled and self._cancel_file is not None and self._cancel_file.exists():
            self.cancel(signal.SIGTERM)
        if self._cancelled:
            sig = self._cancel_signal
            if sig is not None:
                msg = f"Installation cancelled by signal {sig}."
            else:
                msg = "Installation cancelled."
            raise InstallCancelledError(msg, signum=sig)

    def _cleanup_confirm_token(self) -> None:
        if self._confirm_file is not None:
            try:
                self._confirm_file.unlink()
            except OSError:
                pass
        if self._cancel_file is not None:
            try:
                self._cancel_file.unlink()
            except OSError:
                pass

    @contextmanager
    def _cancel_file_watcher(self) -> Iterator[None]:
        if self._cancel_file is None:
            yield
            return
        stop_event = threading.Event()
        cancel_path = self._cancel_file

        def _watch() -> None:
            while not stop_event.wait(0.15):
                if cancel_path.exists():
                    self.cancel(signal.SIGTERM)
                    return

        watcher = threading.Thread(
            target=_watch,
            name="marklinux-cancel-watcher",
            daemon=True,
        )
        watcher.start()
        try:
            yield
        finally:
            stop_event.set()
            watcher.join(timeout=1.0)

    @contextmanager
    def _signal_handlers(self) -> Iterator[None]:
        if threading.current_thread() is not threading.main_thread():
            yield
            return
        previous: dict[int, Any] = {}

        def _handle_signal(signum: int, _frame: Any) -> None:
            self.cancel(signum)
            if not self._in_cleanup:
                raise InstallCancelledError(
                    f"Installation cancelled by signal {signum}.",
                    signum=signum,
                )

        for sig in (signal.SIGTERM, signal.SIGINT):
            try:
                previous[sig] = signal.getsignal(sig)
                signal.signal(sig, _handle_signal)
            except (OSError, ValueError):
                pass
        try:
            yield
        finally:
            for sig, handler in previous.items():
                try:
                    signal.signal(sig, handler)
                except (OSError, ValueError):
                    pass

    def _resolve_lock_path(self) -> tuple[Path, bool]:
        if self._lock_file_override is not None:
            return self._lock_file_override, True
        env_path = os.environ.get("MARK_INSTALL_LOCK_FILE", "").strip()
        if env_path:
            return Path(env_path), True
        return DEFAULT_INSTALL_LOCK_FILE, False

    def _acquire_instance_lock(self) -> None:
        if not self._use_lock:
            return
        lock_path, explicit = self._resolve_lock_path()
        candidates = [lock_path]
        if not explicit:
            candidates.append(Path(tempfile.gettempdir()) / "marklinux-installer.lock")

        last_perm_error: OSError | None = None
        for idx, candidate in enumerate(candidates):
            try:
                candidate.parent.mkdir(parents=True, exist_ok=True)
                fd = os.open(candidate, os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
            except PermissionError as error:
                last_perm_error = error
                if idx + 1 < len(candidates):
                    continue
                raise InstallError(
                    f"Could not open installer lock file {candidate}: {error}"
                ) from error
            except OSError as error:
                if idx + 1 < len(candidates) and error.errno in (errno.EACCES, errno.EROFS):
                    last_perm_error = error
                    continue
                raise InstallError(
                    f"Could not open installer lock file {candidate}: {error}"
                ) from error

            try:
                fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except OSError as error:
                os.close(fd)
                if error.errno in (errno.EAGAIN, errno.EWOULDBLOCK, errno.EACCES):
                    raise InstallError(
                        "Another Mark Linux installer instance is already running."
                    ) from error
                raise InstallError(
                    f"Could not acquire installer lock {candidate}: {error}"
                ) from error
            self._lock_fd = fd
            return

        if last_perm_error is not None:
            raise InstallError(
                f"Could not open installer lock file: {last_perm_error}"
            ) from last_perm_error

    def _release_instance_lock(self) -> None:
        fd = self._lock_fd
        if fd is None:
            return
        self._lock_fd = None
        try:
            fcntl.flock(fd, fcntl.LOCK_UN)
        except OSError:
            pass
        try:
            os.close(fd)
        except OSError:
            pass

    @staticmethod
    def _unescape_mount_path(raw: str) -> str:
        return (
            raw.replace("\\040", " ")
            .replace("\\011", "\t")
            .replace("\\012", "\n")
            .replace("\\134", "\\")
        )

    def _read_proc_mounts(self) -> list[tuple[str, str, str]]:
        entries: list[tuple[str, str, str]] = []
        try:
            text = Path("/proc/mounts").read_text(encoding="utf-8")
        except OSError:
            return entries
        for line in text.splitlines():
            fields = line.split()
            if len(fields) >= 3:
                entries.append(
                    (
                        self._unescape_mount_path(fields[0]),
                        self._unescape_mount_path(fields[1]),
                        fields[2],
                    )
                )
        return entries

    def _read_proc_swaps(self) -> list[str]:
        swaps: list[str] = []
        try:
            text = Path("/proc/swaps").read_text(encoding="utf-8")
        except OSError:
            return swaps
        for line in text.splitlines()[1:]:
            fields = line.split()
            if fields and fields[0].startswith("/"):
                swaps.append(self._unescape_mount_path(fields[0]))
        return swaps

    _INSTALLER_SUBMOUNTS = (
        "boot",
        "boot/efi",
        "home",
        "dev",
        "proc",
        "sys",
        "run",
        "sys/firmware/efi/efivars",
    )

    def _find_mounts_under_target(self) -> list[str]:
        raw_root = str(self.target_root).rstrip("/") or "/"
        real_root = os.path.realpath(raw_root).rstrip("/") or "/"
        prefixes = {raw_root, real_root}
        if "/" in prefixes:
            return []
        all_mounts = [
            mountpoint.rstrip("/") or "/"
            for _source, mountpoint, _fstype in self._read_proc_mounts()
        ]
        target_itself_mounted = any(mp in prefixes for mp in all_mounts)
        matched: list[str] = []
        for norm_mp in all_mounts:
            for prefix in prefixes:
                if norm_mp == prefix:
                    if norm_mp not in matched:
                        matched.append(norm_mp)
                    break
                if norm_mp.startswith(prefix + "/"):
                    if target_itself_mounted:
                        if norm_mp not in matched:
                            matched.append(norm_mp)
                        break
                    rel = norm_mp[len(prefix) + 1:]
                    if any(
                        rel == sub or rel.startswith(sub + "/")
                        for sub in self._INSTALLER_SUBMOUNTS
                    ):
                        if norm_mp not in matched:
                            matched.append(norm_mp)
                        break
        return sorted(matched, key=lambda p: (p.count("/"), len(p)), reverse=True)

    def _recover_stale_target_mounts(self) -> None:
        """Detect and safely clean up stale leftover mounts under target_root before installing."""
        if self.dry_run:
            return
        raw_root = str(self.target_root).rstrip("/") or "/"
        real_root = os.path.realpath(raw_root).rstrip("/") or "/"
        prefixes = {p for p in (raw_root, real_root) if p != "/"}

        for swap_path in self._read_proc_swaps():
            if any(swap_path.startswith(prefix + "/") for prefix in prefixes):
                self._runner.log(f"WARNING: Disabling stale swap under target: {swap_path}")
                self._run(["swapoff", swap_path], check=False)

        stale_mounts = self._find_mounts_under_target()
        if not stale_mounts:
            return

        self._runner.log(
            f"WARNING: Found stale leftover mount(s) under {self.target_root}: "
            f"{', '.join(stale_mounts)}; attempting cleanup in reverse depth order."
        )
        for mp in stale_mounts:
            self._run(["/usr/sbin/umount", mp], check=False)

        remaining = self._find_mounts_under_target()
        if remaining:
            raise InstallError(
                f"Target mount point {self.target_root} still has active/busy stale mount(s) "
                f"after cleanup: {', '.join(remaining)}. Unmount them and retry."
            )

    @property
    def dualboot_plan(self) -> PartitionInstallPlan | None:
        return self.partition_install_plan

    @dualboot_plan.setter
    def dualboot_plan(self, value: PartitionInstallPlan | None) -> None:
        self.partition_install_plan = value

    @property
    def is_partition_install(self) -> bool:
        return normalize_install_mode(self.config.install_mode) != InstallMode.ERASE_DISK

    @property
    def is_dual_boot(self) -> bool:
        return self.is_partition_install

    def _should_install_bios_grub(self) -> bool:
        return not self.is_partition_install

    def _inspect_topology(self) -> StorageTopology:
        return inspect_live_storage_topology(
            esp_windows_probe=lambda part: probe_esp_for_windows_boot_manager(
                part.path, part.mountpoints
            )[0]
        )

    def _record_esp_file_hash(
        self,
        topology: StorageTopology,
        esp_path: str,
        rel_segments: Sequence[str],
    ) -> str | None:
        esp_part = next(
            (p for d in topology.disks for p in d.partitions if p.path == esp_path),
            None,
        )
        mountpoints = esp_part.mountpoints if esp_part is not None else []
        for mp in mountpoints:
            candidate = _find_efi_file_in_dir(Path(mp), rel_segments)
            if candidate is not None:
                return _sha256_file(candidate)
        if os.geteuid() != 0 or not Path(esp_path).is_block_device():
            return None
        tmpdir: str | None = None
        mounted = False
        try:
            tmpdir = tempfile.mkdtemp(prefix="marklinux-esp-hash-", dir="/run")
            res = subprocess.run(
                ["mount", "-t", "vfat", "-o", "ro", esp_path, tmpdir],
                capture_output=True,
                text=True,
                check=False,
            )
            if res.returncode == 0:
                mounted = True
                candidate = _find_efi_file_in_dir(Path(tmpdir), rel_segments)
                if candidate is not None:
                    return _sha256_file(candidate)
        except OSError:
            return None
        finally:
            if mounted and tmpdir:
                subprocess.run(["umount", tmpdir], capture_output=True, text=True, check=False)
            if tmpdir:
                try:
                    os.rmdir(tmpdir)
                except OSError:
                    pass
        return None

    def _record_windows_bootmgfw_hash(
        self,
        topology: StorageTopology,
        plan: PartitionInstallPlan,
    ) -> str | None:
        win_boot = plan.windows_boot
        if win_boot is None:
            return None
        return self._record_esp_file_hash(
            topology,
            win_boot.esp_path,
            ("efi", "microsoft", "boot", "bootmgfw.efi"),
        )

    def _record_esp_bootx64_hash(
        self,
        topology: StorageTopology,
        plan: PartitionInstallPlan,
    ) -> str | None:
        return self._record_esp_file_hash(
            topology,
            plan.efi_partition_path,
            ("efi", "boot", "bootx64.efi"),
        )

    def _check_esp_mount_statvfs(self, mount_path: str, esp_path: str) -> None:
        try:
            st = os.statvfs(mount_path)
        except OSError as error:
            raise InstallError(
                f"Could not inspect free space on EFI System Partition {esp_path} ({mount_path}): {error}"
            ) from error
        st_rdonly = getattr(os, "ST_RDONLY", 1)
        if getattr(st, "f_flag", 0) & st_rdonly:
            raise InstallError(
                f"EFI System Partition {esp_path} is mounted read-only at {mount_path} and cannot be updated."
            )
        free_bytes = st.f_bavail * (st.f_frsize or st.f_bsize)
        if free_bytes < MIN_ESP_FREE_BYTES:
            raise InstallError(
                f"EFI System Partition {esp_path} has insufficient free space "
                f"({free_bytes // (1024 * 1024)} MiB free; at least "
                f"{MIN_ESP_FREE_BYTES // (1024 * 1024)} MiB required)."
            )

    def _verify_esp_writable_and_space(
        self,
        topology: StorageTopology,
        plan: PartitionInstallPlan,
    ) -> None:
        """Verify selected ESP is writable and has >= 16 MiB free BEFORE formatting /."""
        efi_entry = next(
            (
                (d, p)
                for d in topology.disks
                for p in d.partitions
                if p.path == plan.efi_partition_path
            ),
            None,
        )
        if efi_entry is None:
            raise InstallError(
                f"EFI System Partition {plan.efi_partition_path} disappeared before formatting."
            )
        efi_disk, efi_part = efi_entry
        if efi_disk.is_read_only:
            raise InstallError(
                f"EFI System Partition {plan.efi_partition_path} resides on a read-only disk ({efi_disk.path})."
            )
        if efi_part.size_bytes > 0 and efi_part.size_bytes < MIN_ESP_FREE_BYTES:
            raise InstallError(
                f"EFI System Partition {plan.efi_partition_path} is too small "
                f"({efi_part.size_bytes // (1024 * 1024)} MiB; at least "
                f"{MIN_ESP_FREE_BYTES // (1024 * 1024)} MiB required)."
            )
        if efi_part.fsavail_bytes is not None and efi_part.fsavail_bytes < MIN_ESP_FREE_BYTES:
            raise InstallError(
                f"EFI System Partition {plan.efi_partition_path} has insufficient free space "
                f"({efi_part.fsavail_bytes // (1024 * 1024)} MiB free; at least "
                f"{MIN_ESP_FREE_BYTES // (1024 * 1024)} MiB required)."
            )

        existing_mounts = [mp for mp in efi_part.mountpoints if mp and Path(mp).is_dir()]
        if existing_mounts:
            self._check_esp_mount_statvfs(existing_mounts[0], plan.efi_partition_path)
            return

        if os.geteuid() == 0 and Path(plan.efi_partition_path).is_block_device():
            ro_proc = subprocess.run(
                ["/usr/bin/blockdev", "--getro", plan.efi_partition_path],
                capture_output=True,
                text=True,
                check=False,
            )
            if ro_proc.returncode == 0 and (ro_proc.stdout or "").strip() not in ("", "0"):
                raise InstallError(
                    f"EFI System Partition {plan.efi_partition_path} is read-only."
                )
            tmpdir: str | None = None
            mounted = False
            try:
                tmpdir = tempfile.mkdtemp(prefix="marklinux-esp-check-", dir="/run")
                res = subprocess.run(
                    ["mount", "-t", "vfat", "-o", "rw", plan.efi_partition_path, tmpdir],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                if res.returncode != 0:
                    detail = (res.stderr or res.stdout or "").strip()
                    raise InstallError(
                        f"EFI System Partition {plan.efi_partition_path} could not be mounted "
                        f"read-write before formatting: {detail}"
                    )
                mounted = True
                self._check_esp_mount_statvfs(tmpdir, plan.efi_partition_path)
            finally:
                if mounted and tmpdir:
                    subprocess.run(["umount", tmpdir], capture_output=True, text=True, check=False)
                if tmpdir:
                    try:
                        os.rmdir(tmpdir)
                    except OSError:
                        pass

    # -- progress / logging -------------------------------------------------
    def _emit(self, message: str, percent: int | None = None) -> None:
        value = self._percent if percent is None else percent
        self._progress(f"{value}% {message}", value)
        self._percent = min(100, max(self._percent, value))

    def _run(self, argv: Sequence[str], *, check: bool = True, input_text: str | None = None, capture: bool = False) -> subprocess.CompletedProcess:
        result = self._runner.run(list(argv), check=check, input_text=input_text, capture=capture)
        command_text = " ".join(str(item) for item in argv)
        self._emit(f"ran: {command_text[:100]}", self._percent)
        return result

    @contextmanager
    def chroot_mounts(self) -> Iterator[Path]:
        target = self.target_root
        mounts = [
            ("/dev", "dev", "bind"),
            ("/proc", "proc", "proc"),
            ("/sys", "sys", "bind"),
            ("/run", "run", "bind"),
        ]
        # mount --bind /sys is non-recursive, so /sys/firmware/efi/efivars would
        # be empty inside the chroot and grub-install would fail to create the
        # UEFI NVRAM boot entry. Bind-mount efivars explicitly when available.
        efivars_src = Path("/sys/firmware/efi/efivars")
        if efivars_src.is_dir():
            mounts.append((str(efivars_src), "sys/firmware/efi/efivars", "bind"))
        bound: list[Path] = []
        try:
            for source, relative, mount_type in mounts:
                destination = target / relative
                destination.mkdir(parents=True, exist_ok=True)
                self._run(["mount", "--bind", source, str(destination)])
                bound.append(destination)
                self._active_chroot_mounts.append(destination)
            yield target
        finally:
            for destination in reversed(bound):
                self._run(["umount", str(destination)], check=False)
                if destination in self._active_chroot_mounts:
                    self._active_chroot_mounts.remove(destination)

    def chroot_run(
        self,
        argv: Sequence[str],
        *,
        check: bool = True,
        input_text: str | None = None,
    ) -> subprocess.CompletedProcess:
        return self._run(
            ["chroot", str(self.target_root), *[str(part) for part in argv]],
            check=check,
            input_text=input_text,
        )

    def write_text(self, relative: str, content: str, mode: int = 0o644) -> None:
        path = self.target_root / relative.lstrip("/")
        path.parent.mkdir(parents=True, exist_ok=True)
        if path.exists() or path.is_symlink():
            path.unlink()
        path.write_text(content, encoding="utf-8")
        path.chmod(mode)

    # -- safety checks ------------------------------------------------------
    def mounted_devices(self) -> set[str]:
        devices: set[str] = set()
        try:
            for line in Path("/proc/mounts").read_text(encoding="utf-8").splitlines():
                fields = line.split()
                if len(fields) >= 2 and fields[0].startswith("/"):
                    devices.add(fields[0])
                    try:
                        resolved = os.path.realpath(fields[0])
                        if resolved.startswith("/"):
                            devices.add(resolved)
                    except OSError:
                        pass
            for line in Path("/proc/swaps").read_text(encoding="utf-8").splitlines():
                fields = line.split()
                if len(fields) >= 1 and fields[0].startswith("/"):
                    devices.add(fields[0])
                    try:
                        resolved = os.path.realpath(fields[0])
                        if resolved.startswith("/"):
                            devices.add(resolved)
                    except OSError:
                        pass
        except OSError:
            pass
        return devices

    def _live_medium_source(self) -> str | None:
        result = self._runner.run(
            ["/usr/bin/findmnt", "-rn", "-no", "SOURCE", "/run/archiso/bootmnt"],
            check=False,
            capture=True,
        )
        source = (result.stdout or "").strip().split("\n")[0]
        return source or None

    def _validate_target(self) -> None:
        validate_install_config(self.config)
        missing = [tool for tool in REQUIRED_TOOLS if shutil.which(tool) is None]
        if missing:
            raise InstallError(f"The live environment is missing installer tools: {', '.join(missing)}")
        mounted = self.mounted_devices()
        if any(is_device_or_partition_of(self.config.disk_path, device) for device in mounted):
            raise InstallError(f"Target disk {self.config.disk_path} or one of its partitions is mounted.")
        validate_target_disk(
            self.config.disk_path,
            self.config.disk_size_bytes,
            is_read_only=False,
            active_mount_devices=mounted or None,
        )
        live_sources = [self._live_medium_source()]
        # copytoram/Ventoy leave /run/archiso/bootmnt unmounted or behind a
        # device-mapper node, so also consult mountinfo, cmdline and dm slaves.
        live_sources.extend(detect_live_medium_disks())
        for live_source in live_sources:
            if live_source and (
                is_device_or_partition_of(self.config.disk_path, live_source)
                or is_device_or_partition_of(live_source, self.config.disk_path)
            ):
                raise RuntimeError(f"Refusing to overwrite the live installation medium ({live_source}).")

    # -- installation steps -------------------------------------------------
    def preflight(self) -> DiskLayoutPlan:
        self._validate_target()
        size_result = self._runner.run(["/usr/bin/blockdev", "--getsize64", self.config.disk_path], capture=True)
        try:
            actual_size = int((size_result.stdout or "").strip())
        except (TypeError, ValueError) as error:
            raise InstallError(f"Could not read the size of {self.config.disk_path}.") from error
        read_only = self._runner.run(["/usr/bin/blockdev", "--getro", self.config.disk_path], capture=True)
        if (read_only.stdout or "").strip() != "0":
            raise InstallError(f"Target disk {self.config.disk_path} is read-only.")
        if actual_size < self.config.disk_size_bytes:
            raise InstallError(
                f"The target disk changed size ({_human_size(actual_size)}); refusing to install."
            )
        self.config = InstallConfig(
            disk_path=self.config.disk_path,
            disk_size_bytes=actual_size,
            username=self.config.username,
            full_name=self.config.full_name,
            timezone=self.config.timezone,
            keyboard_layout=self.config.keyboard_layout,
            performance_profile=self.config.performance_profile,
            filesystem=self.config.filesystem,
            include_swap=self.config.include_swap,
            hostname=self.config.hostname,
            locale=self.config.locale,
            region=self.config.region,
            date_format=self.config.date_format,
            keyboard_variant=self.config.keyboard_variant,
        )
        self.layout = calculate_erase_disk_layout(
            disk_path=self.config.disk_path,
            disk_size_bytes=self.config.disk_size_bytes,
            memory_bytes=None,
            filesystem=FilesystemType(self.config.filesystem),
            bootloader=BootloaderType.GRUB,
            include_swap=self.config.include_swap,
            include_bios_boot=True,
        )
        self._emit("Target disk validated", 5)
        return self.layout

    def preflight_partition_install(self) -> tuple[StorageTopology, PartitionInstallPlan]:
        validate_install_config(self.config)
        missing = [tool for tool in REQUIRED_TOOLS if shutil.which(tool) is None]
        if missing:
            raise InstallError(f"The live environment is missing installer tools: {', '.join(missing)}")
        topology = self._inspect_topology()
        plan = validate_partition_install_plan(
            topology=topology,
            mode=normalize_install_mode(self.config.install_mode),
            disk_path=self.config.disk_path or None,
            root_partition=self.config.root_partition,
            efi_partition=self.config.efi_partition,
            home_partition=self.config.home_partition,
            format_home=self.config.format_home,
            swap_partition=self.config.swap_partition,
            filesystem=FilesystemType(self.config.filesystem),
            include_swap=self.config.include_swap,
            memory_bytes=None,
            free_start_sector=self.config.free_start_sector,
        )
        expected_fp = plan.fingerprint
        if self.config.expected_root_partuuid is not None:
            expected_fp = replace(expected_fp, target_partuuid=self.config.expected_root_partuuid)
        if self.config.expected_efi_uuid is not None:
            expected_fp = replace(expected_fp, efi_uuid=self.config.expected_efi_uuid)
        verify_storage_fingerprint(expected_fp, topology)
        if self.config.windows_esp_uuid is not None and plan.windows_boot is not None:
            if plan.windows_boot.esp_uuid and plan.windows_boot.esp_uuid != self.config.windows_esp_uuid:
                raise RuntimeError(
                    f"Storage fingerprint mismatch: expected Windows ESP UUID "
                    f"{self.config.windows_esp_uuid}, found {plan.windows_boot.esp_uuid}."
                )
        self.partition_install_plan = plan
        self._emit("Partition-based storage plan validated", 5)
        return topology, plan

    # Backward-compatible alias for earlier callers/tests.
    preflight_dualboot = preflight_partition_install

    def run(self) -> dict[str, Any]:
        if os.geteuid() != 0:
            raise RuntimeError("The installer backend must run as root (via sudo or pkexec).")
        self._percent = 0
        self._cancelled = False
        self._cancel_signal = None
        self._acquire_instance_lock()
        try:
            with self._signal_handlers(), self._cancel_file_watcher():
                self._check_cancelled()
                self._recover_stale_target_mounts()
                self._check_cancelled()
                if self.is_partition_install:
                    return self._run_partition_install()
                layout = self.preflight()
                try:
                    self._check_cancelled()
                    self._percent = 20
                    self._emit("Erasing target disk", 25)
                    for argv in sgdisk_commands(layout):
                        self._check_cancelled()
                        self._run(argv)
                    self._run(["/usr/bin/partprobe", layout.device_path])
                    self._run(["/usr/bin/udevadm", "settle"])
                    self._emit("GPT layout created", 35)

                    self._check_cancelled()
                    esp = partition_for(layout, "/boot")
                    swap = next((partition for partition in layout.partitions if partition.filesystem == "swap"), None)
                    root = partition_for(layout, "/")
                    self._run(["/usr/sbin/mkfs.fat", "-F32", "-n", INSTALLER_LABEL, partition_path(layout.device_path, esp.number)])
                    if swap is not None:
                        self._run(["/usr/sbin/mkswap", "-L", f"{INSTALLER_LABEL}-swap", partition_path(layout.device_path, swap.number)])
                    self._run(mkfs_root_command(layout.filesystem.value, partition_path(layout.device_path, root.number)))
                    self._emit("Partitions formatted", 45)

                    self._check_cancelled()
                    root_type = layout.filesystem.value
                    self._run(["mount", "-t", root_type, partition_path(layout.device_path, root.number), str(self.target_root)])
                    self._root_mounted = True
                    self._run(["mkdir", "-p", str(self.target_root / "boot")])
                    self._run(["mount", "-t", "vfat", "-o", "umask=0077", partition_path(layout.device_path, esp.number), str(self.target_root / "boot")])
                    self._boot_mounted = True
                    if swap is not None:
                        self._swap_device = partition_path(layout.device_path, swap.number)
                        self._run(["swapon", self._swap_device])

                    self._check_cancelled()
                    self._copy_rootfs()
                    self._check_cancelled()
                    self._copy_boot_artifacts()
                    self._emit("System files and boot files copied from the live ISO", 60)

                    self._check_cancelled()
                    self._configure_installed_system(layout)
                    self._check_cancelled()
                    self._install_bootloader()
                    self._check_cancelled()
                    self._verify()
                    self._emit("Installation finished", 100)
                    return {
                        "device_path": layout.device_path,
                        "filesystem": layout.filesystem.value,
                        "partitions": [partition.mount_point for partition in layout.partitions],
                    }
                finally:
                    self._in_cleanup = True
                    try:
                        self._cleanup_mounts()
                        self._cleanup_confirm_token()
                    finally:
                        self._in_cleanup = False
        finally:
            self._in_cleanup = True
            try:
                self._cleanup_confirm_token()
                self._release_instance_lock()
            finally:
                self._in_cleanup = False

    def _run_partition_install(self) -> dict[str, Any]:
        topology, plan = self.preflight_partition_install()
        if plan.windows_boot is not None:
            self._windows_bootmgfw_relpath = plan.windows_boot.bootmgfw_relpath
            self._windows_bootmgfw_sha256 = self._record_windows_bootmgfw_hash(topology, plan)
        self._esp_bootx64_sha256 = self._record_esp_bootx64_hash(topology, plan)

        try:
            self._percent = 20
            actual_root_path = plan.root_partition_path
            actual_swap_path = plan.swap_partition_path

            if plan.mode in (InstallMode.UNALLOCATED, InstallMode.ALONGSIDE):
                self._check_cancelled()
                live_topology = self._inspect_topology()
                verify_storage_fingerprint(plan.fingerprint, live_topology)
                self._verify_esp_writable_and_space(live_topology, plan)
                self._check_cancelled()
                self._emit("Creating new partition(s) in unallocated space", 25)
                for argv in unallocated_sgdisk_commands(plan):
                    self._check_cancelled()
                    self._run(argv)
                self._run(["/usr/bin/partprobe", plan.disk_path])
                self._run(["/usr/bin/udevadm", "settle"])
                self._emit("Partition(s) created in unallocated space", 35)

                self._check_cancelled()
                post_topology = self._inspect_topology()
                target_disk = next((d for d in post_topology.disks if d.path == plan.disk_path), None)
                if target_disk is None:
                    raise InstallError(f"Target disk {plan.disk_path} disappeared after partitioning.")

                created_root = next(
                    (
                        p
                        for p in target_disk.partitions
                        if p.start_sector == plan.new_root_start_sector
                        and (plan.new_root_end_sector is None or p.end_sector == plan.new_root_end_sector)
                        and (not p.parttype or p.parttype.lower() == GPT_TYPE_LINUX_ROOT_X86_64)
                    ),
                    None,
                )
                if created_root is None:
                    raise InstallError(
                        f"Could not locate newly created root partition at sectors "
                        f"{plan.new_root_start_sector}..{plan.new_root_end_sector} on {plan.disk_path}."
                    )
                if created_root.is_protected or created_root.os_role in {
                    "windows", "msr", "windows_recovery", "efi",
                }:
                    raise InstallError(
                        f"Refusing to format newly resolved partition {created_root.path}: "
                        f"classified as protected ({created_root.os_role})."
                    )
                if created_root.is_mounted or created_root.mountpoints:
                    raise InstallError(f"Refusing to format mounted partition {created_root.path}.")
                actual_root_path = created_root.path

                if plan.new_swap_start_sector is not None:
                    created_swap = next(
                        (
                            p
                            for p in target_disk.partitions
                            if p.start_sector == plan.new_swap_start_sector
                            and (plan.new_swap_end_sector is None or p.end_sector == plan.new_swap_end_sector)
                            and (not p.parttype or p.parttype.lower() == GPT_TYPE_LINUX_SWAP)
                        ),
                        None,
                    )
                    if created_swap is None:
                        raise InstallError(
                            f"Could not locate newly created swap partition at sectors "
                            f"{plan.new_swap_start_sector}..{plan.new_swap_end_sector} on {plan.disk_path}."
                        )
                    if created_swap.is_protected or created_swap.os_role in {
                        "windows", "msr", "windows_recovery", "efi",
                    }:
                        raise InstallError(
                            f"Refusing to format protected partition {created_swap.path} as swap."
                        )
                    if created_swap.is_mounted or created_swap.mountpoints:
                        raise InstallError(f"Refusing to format mounted swap partition {created_swap.path}.")
                    actual_swap_path = created_swap.path
                    self._check_cancelled()
                    self._run(["/usr/sbin/mkswap", "-L", f"{INSTALLER_LABEL}-swap", actual_swap_path])

                self._check_cancelled()
                self._run(mkfs_root_command(plan.filesystem.value, actual_root_path))
                self._emit("Selected partition(s) formatted", 45)
            else:
                self._check_cancelled()
                live_topology = self._inspect_topology()
                verify_storage_fingerprint(plan.fingerprint, live_topology)
                self._verify_esp_writable_and_space(live_topology, plan)
                self._check_cancelled()
                self._emit("Formatting selected partition(s)", 35)
                self._run(mkfs_root_command(plan.filesystem.value, actual_root_path))
                if plan.home_partition_path and plan.format_home:
                    self._run(_mkfs_partition_command(plan.filesystem.value, plan.home_partition_path, "MarkLinux-Home"))
                if actual_swap_path:
                    # Reuse an already-formatted swap partition without destructive mkswap;
                    # only initialize if it is an unformatted GPT Linux swap partition.
                    live_swap = next(
                        (p for d in live_topology.disks for p in d.partitions if p.path == actual_swap_path),
                        None,
                    )
                    if live_swap is None or (live_swap.fstype or "").strip().lower() != "swap":
                        self._run(["/usr/sbin/mkswap", "-L", f"{INSTALLER_LABEL}-swap", actual_swap_path])
                self._emit("Selected partition(s) formatted", 45)

            resolved_plan = replace(
                plan,
                root_partition_path=actual_root_path,
                swap_partition_path=actual_swap_path,
            )
            self.partition_install_plan = resolved_plan

            self._check_cancelled()
            self._run(["mount", "-t", resolved_plan.filesystem.value, actual_root_path, str(self.target_root)])
            self._root_mounted = True
            if resolved_plan.home_partition_path:
                self._run(["mkdir", "-p", str(self.target_root / "home")])
                self._run(["mount", resolved_plan.home_partition_path, str(self.target_root / "home")])
                self._home_mounted = True
            efi_target = self.target_root / resolved_plan.efi_mount_point.lstrip("/")
            self._run(["mkdir", "-p", str(efi_target)])
            self._run(["mount", "-t", "vfat", "-o", "umask=0077", resolved_plan.efi_partition_path, str(efi_target)])
            self._efi_mounted = True
            if actual_swap_path:
                self._swap_device = actual_swap_path
                self._run(["swapon", self._swap_device])

            self._check_cancelled()
            self._copy_rootfs()
            self._check_cancelled()
            self._copy_boot_artifacts()
            self._emit("System files and boot files copied from the live ISO", 60)

            self._check_cancelled()
            self._configure_installed_system(None, partition_install_plan=resolved_plan)
            self._check_cancelled()
            self._install_bootloader()
            self._check_cancelled()
            self._verify()
            self._emit("Installation finished", 100)
            return {
                "mode": resolved_plan.mode.value,
                "device_path": resolved_plan.disk_path,
                "root_partition": resolved_plan.root_partition_path,
                "efi_partition": resolved_plan.efi_partition_path,
                "filesystem": resolved_plan.filesystem.value,
                "windows_detected": resolved_plan.windows_boot is not None or bool(self.config.windows_esp_uuid),
            }
        finally:
            self._in_cleanup = True
            try:
                self._cleanup_mounts()
                self._cleanup_confirm_token()
            finally:
                self._in_cleanup = False

    # Backward-compatible alias for earlier callers/tests.
    _run_dualboot = _run_partition_install

    def _copy_rootfs(self) -> None:
        excludes = (
            "proc", "sys", "dev", "run", "tmp", "mnt", "media", "boot", "lost+found",
            "home", "var/tmp", "var/cache/pacman", "var/log",
            "var/lib/systemd", "var/lib/dbus", "var/lib/private", "etc/resolv.conf",
            "etc/pacman.d/gnupg",
        )
        tar = ["/usr/bin/tar", "-C", "/", "--one-file-system", "--xattrs", "--acls", "--numeric-owner", "-cpf", "-"]
        for entry in excludes:
            tar += ["--exclude", f"./{entry}", "--exclude", f"./{entry}/*"]
        tar.append(".")
        producer = subprocess.Popen(
            tar,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            start_new_session=True,
        )
        consumer = subprocess.Popen(
            ["/usr/bin/tar", "-C", str(self.target_root), "--xattrs", "--acls", "--numeric-owner", "-xpf", "-"],
            stdin=producer.stdout,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            start_new_session=True,
        )
        self._active_processes.extend([producer, consumer])
        try:
            producer.stdout.close()
            _consumer_out, consumer_err = consumer.communicate()
            producer_err = producer.stderr.read()
            producer_err_text = producer_err.decode("utf-8", "replace") if isinstance(producer_err, bytes) else (producer_err or "")
            producer.wait()
            consumer.wait()
        except BaseException:
            _terminate_process_safely(consumer)
            _terminate_process_safely(producer)
            raise
        finally:
            for p in (producer, consumer):
                if p in self._active_processes:
                    self._active_processes.remove(p)
        self._check_cancelled()
        if consumer.returncode != 0:
            raise RuntimeError(f"Live rootfs copy failed: {consumer_err.decode('utf-8', 'replace').strip()}")
        if producer.returncode != 0:
            raise RuntimeError(f"Live rootfs tar reader failed: {producer_err_text.strip()}")

    # ------------------------------------------------------------------
    # Target kernel installation
    #
    # The live ISO keeps its kernel and archiso initramfs on the *boot medium*
    # (<medium>/marklinux/boot/x86_64), and mkarchiso strips /boot out of
    # airootfs.erofs. That medium is not reliably mounted at
    # /run/archiso/bootmnt (copytoram, Ventoy, differing search paths), so the
    # installer must never depend on it. The kernel package contents are
    # already part of the copied rootfs: /usr/lib/modules/<kver>/vmlinuz and
    # /usr/lib/modules/<kver>/pkgbase. The target initramfs is then generated
    # for the installed system by mkinitcpio, never copied from the live ISO.
    # ------------------------------------------------------------------
    def _running_kernel_release(self) -> str:
        return os.uname().release

    def _discover_target_kernel(self) -> tuple[str, str, Path]:
        """Return ``(kernel_release, pkgbase, vmlinuz_path)`` from the copied rootfs."""
        modules_dir = self.target_root / "usr" / "lib" / "modules"
        found: list[tuple[str, str, Path]] = []
        listing: list[str] = []
        if modules_dir.is_dir():
            for entry in sorted(modules_dir.iterdir()):
                if not entry.is_dir():
                    continue
                image = entry / "vmlinuz"
                listing.append(f"{entry.name}{'' if image.is_file() else ' (no vmlinuz)'}")
                if not image.is_file():
                    continue
                flavor = ""
                pkgbase_file = entry / "pkgbase"
                if pkgbase_file.is_file():
                    flavor = pkgbase_file.read_text(encoding="utf-8", errors="replace").strip()
                if not KERNEL_PKGBASE_PATTERN.fullmatch(flavor):
                    flavor = "linux-zen" if entry.name.endswith("-zen") or "-zen" in entry.name else "linux"
                found.append((entry.name, flavor, image))
        if not found:
            raise InstallError(
                "No installable kernel found in the copied system. "
                f"Looked for {modules_dir}/<kernel-release>/vmlinuz. "
                f"Entries: {', '.join(listing) or 'none'}. "
                "The live image must contain the kernel package (linux-zen or linux)."
            )

        running = self._running_kernel_release()
        for item in found:
            if item[0] == running:
                return item
        preferred = [item for item in found if item[1] in ("linux-zen", "linux")]
        if len(preferred) == 1:
            self._runner.log(
                f"WARNING: running kernel {running} not present in target; using {preferred[0][0]}."
            )
            return preferred[0]
        raise InstallError(
            f"Ambiguous kernel selection: running kernel {running!r} is not installed in the target and "
            f"multiple candidates exist ({', '.join(item[0] for item in found)})."
        )

    @staticmethod
    def _validate_kernel_image(image: Path) -> None:
        try:
            size = image.stat().st_size
            with image.open("rb") as handle:
                handle.seek(KERNEL_BZIMAGE_MAGIC_OFFSET)
                magic = handle.read(4)
        except OSError as error:
            raise InstallError(f"Cannot read kernel image {image}: {error}") from error
        if size < KERNEL_MIN_IMAGE_BYTES or magic != b"HdrS":
            raise InstallError(
                f"Kernel image {image} is not a valid x86 bzImage (size={size}, header={magic!r})."
            )

    def _iso_microcode_dirs(self) -> list[Path]:
        """Dynamically discover directories that may hold live-medium microcode images."""
        dirs: list[Path] = []
        try:
            for line in Path("/proc/self/mountinfo").read_text(encoding="utf-8").splitlines():
                head, sep, tail = line.partition(" - ")
                if not sep:
                    continue
                head_fields = head.split()
                tail_fields = tail.split()
                if len(head_fields) < 5 or not tail_fields:
                    continue
                mountpoint = head_fields[4].replace("\\040", " ")
                if tail_fields[0] in ("iso9660", "udf") or mountpoint.startswith("/run/archiso/"):
                    dirs.append(Path(mountpoint) / LIVE_INSTALL_DIR / "boot")
                    dirs.append(Path(mountpoint) / "boot")
        except OSError:
            pass
        dirs.append(Path("/run/archiso/bootmnt") / LIVE_INSTALL_DIR / "boot")
        dirs.append(Path("/boot"))
        seen: set[str] = set()
        unique: list[Path] = []
        for item in dirs:
            if str(item) not in seen:
                seen.add(str(item))
                unique.append(item)
        return unique

    def _copy_boot_artifacts(self) -> None:
        """Install the target kernel from the copied rootfs; never from the live medium.

        Fails closed: raises InstallError with diagnostics when no valid kernel
        can be installed into the *target* /boot. The target initramfs is built
        later by ``mkinitcpio -P`` inside the target chroot.
        """
        target_root = self.target_root
        if str(target_root.resolve()) in ("/", ""):
            raise InstallError("Refusing to install a kernel into the live root filesystem.")
        boot_dir = target_root / "boot"
        if boot_dir.resolve() == Path("/boot").resolve():
            raise InstallError("Refusing to write boot files into the live environment's /boot.")
        boot_dir.mkdir(parents=True, exist_ok=True)

        kver, flavor, image = self._discover_target_kernel()
        self._validate_kernel_image(image)
        destination = boot_dir / f"vmlinuz-{flavor}"
        temporary = boot_dir / f".vmlinuz-{flavor}.installing"
        try:
            shutil.copyfile(image, temporary)
            os.chmod(temporary, 0o644)
            os.replace(temporary, destination)
        except OSError as error:
            try:
                temporary.unlink()
            except OSError:
                pass
            raise InstallError(f"Failed to install kernel {image} -> {destination}: {error}") from error
        if destination.stat().st_size != image.stat().st_size:
            raise InstallError(f"Installed kernel {destination} is truncated.")
        self._runner.log(f"Installed target kernel {kver} ({flavor}) at {destination}")

        # Early-boot CPU microcode is best-effort: the live medium may be absent.
        found_any = False
        for ucode_name in LIVE_MICROCODE_FILES:
            for ucode_dir in self._iso_microcode_dirs():
                ucode_src = ucode_dir / ucode_name
                if ucode_src.is_file():
                    shutil.copyfile(ucode_src, boot_dir / ucode_name)
                    found_any = True
                    break
        if not found_any:
            self._runner.log(
                "WARNING: CPU microcode images were not found on the live medium; "
                "the installed system boots without early microcode until the "
                "intel-ucode/amd-ucode packages are reinstalled."
            )

    def _remove(self, path: Path) -> None:
        self._run(["/usr/bin/rm", "-rf", str(path)], check=False)

    def _blkid_uuid(self, device: str) -> str:
        result = self._run(["/usr/bin/blkid", "-s", "UUID", "-o", "value", device], capture=True)
        value = (result.stdout or "").strip()
        if not value:
            raise InstallError(f"Could not read filesystem UUID from {device}.")
        return value

    def _blkid_fstype(self, device: str) -> str:
        result = self._run(["/usr/bin/blkid", "-s", "TYPE", "-o", "value", device], capture=True, check=False)
        value = (result.stdout or "").strip()
        return value or self.config.filesystem

    def _configure_installed_system(
        self,
        layout: DiskLayoutPlan | None,
        *,
        partition_install_plan: PartitionInstallPlan | None = None,
        dualboot_plan: PartitionInstallPlan | None = None,
    ) -> None:
        active_plan = partition_install_plan if partition_install_plan is not None else dualboot_plan
        self._remove(self.target_root / "etc" / "mkinitcpio.conf.d" / "archiso.conf")
        self._remove(self.target_root / "etc" / "sddm.conf.d" / "autologin.conf")
        self._remove(self.target_root / "etc" / "systemd" / "system" / "marklinux-live-user.service")
        self._remove(self.target_root / "etc" / "systemd" / "system" / "multi-user.target.wants" / "marklinux-live-user.service")
        self._remove(self.target_root / "etc" / "systemd" / "system" / "mark-vmtoolsd.service")
        self._remove(self.target_root / "etc" / "systemd" / "system" / "multi-user.target.wants" / "mark-vmtoolsd.service")
        self._remove(self.target_root / "etc" / "systemd" / "system" / "getty@tty1.service.d")
        self._remove(self.target_root / "etc" / "sudoers.d" / "10-live")
        # Remove live-only SSH drop-in that enables root password authentication.
        self._remove(self.target_root / "etc" / "ssh" / "sshd_config.d" / "10-archiso.conf")
        self._remove(self.target_root / "etc" / "polkit-1" / "rules.d" / "49-marklinux-installer.rules")
        self._remove(self.target_root / "etc" / "machine-id")
        self._remove(self.target_root / "var" / "lib" / "systemd" / "random-seed")
        # Never inherit the live session's ephemeral local GPG signing key.
        self._remove(self.target_root / "etc" / "pacman.d" / "gnupg")
        # Strip any stray competing display manager symlinks, unsupported uwsm session,
        # and live-only welcome autostart entry.
        for dm_service in COMPETING_DISPLAY_MANAGERS:
            self._remove(self.target_root / "etc" / "systemd" / "system" / dm_service)
            self._remove(self.target_root / "etc" / "systemd" / "system" / "graphical.target.wants" / dm_service)
        self._remove(self.target_root / "usr" / "share" / "wayland-sessions" / "hyprland-uwsm.desktop")
        self._remove(self.target_root / "etc" / "skel" / ".config" / "autostart" / "mark-linux-welcome.desktop")

        has_sddm = (self.target_root / "usr" / "lib" / "systemd" / "system" / "sddm.service").is_file()
        has_binderfs = (self.target_root / "etc" / "systemd" / "system" / "mark-binderfs.service").is_file()
        has_waydroid_broker = (self.target_root / "etc" / "systemd" / "system" / "mark-waydroid-broker.service").is_file()
        has_waydroid_net = (self.target_root / "etc" / "systemd" / "system" / "mark-waydroid-net.service").is_file()
        has_nm_wait_online = (self.target_root / "usr" / "lib" / "systemd" / "system" / "NetworkManager-wait-online.service").is_file()
        has_timesyncd = (self.target_root / "usr" / "lib" / "systemd" / "system" / "systemd-timesyncd.service").is_file()
        has_pacman_init = (self.target_root / "etc" / "systemd" / "system" / "pacman-init.service").is_file()
        if active_plan is not None:
            root_uuid = self._blkid_uuid(active_plan.root_partition_path)
            self._target_root_uuid = root_uuid
            esp_uuid = self._blkid_uuid(active_plan.efi_partition_path)
            swap_uuid = (
                self._blkid_uuid(active_plan.swap_partition_path)
                if active_plan.swap_partition_path
                else None
            )
            home_uuid = (
                self._blkid_uuid(active_plan.home_partition_path)
                if active_plan.home_partition_path
                else None
            )
            home_fs = (
                self.config.filesystem
                if (active_plan.home_partition_path and active_plan.format_home)
                else (
                    self._blkid_fstype(active_plan.home_partition_path)
                    if active_plan.home_partition_path
                    else None
                )
            )
            self.write_text(
                "etc/fstab",
                render_fstab(
                    root_uuid,
                    esp_uuid,
                    self.config.filesystem,
                    swap_uuid,
                    esp_mount_point=active_plan.efi_mount_point,
                    home_uuid=home_uuid,
                    home_filesystem=home_fs,
                ),
            )
            win_esp_uuid: str | None = None
            win_relpath = self._windows_bootmgfw_relpath
            if active_plan.windows_boot is not None:
                win_esp_uuid = (
                    active_plan.windows_boot.esp_uuid
                    or self._blkid_uuid(active_plan.windows_boot.esp_path)
                )
                win_relpath = active_plan.windows_boot.bootmgfw_relpath
            elif self.config.windows_esp_uuid:
                win_esp_uuid = self.config.windows_esp_uuid
            self.write_text("etc/default/grub", render_grub_default(dual_boot=bool(win_esp_uuid)), 0o644)
            if win_esp_uuid:
                self.write_text(
                    "etc/grub.d/40_custom",
                    render_windows_grub_custom(win_esp_uuid, win_relpath),
                    0o755,
                )
        else:
            if layout is None:
                raise InstallError("Erase-disk configuration requires a DiskLayoutPlan.")
            root_device = partition_path(layout.device_path, partition_for(layout, "/").number)
            esp_device = partition_path(layout.device_path, partition_for(layout, "/boot").number)
            swap_partition = next((p for p in layout.partitions if p.filesystem == "swap"), None)
            swap_uuid = self._blkid_uuid(partition_path(layout.device_path, swap_partition.number)) if swap_partition else None
            root_uuid = self._blkid_uuid(root_device)
            self._target_root_uuid = root_uuid
            self.write_text("etc/fstab", render_fstab(
                root_uuid, self._blkid_uuid(esp_device),
                self.config.filesystem, swap_uuid,
            ))
            self.write_text("etc/default/grub", render_grub_default(), 0o644)
        if has_sddm:
            self.write_text("var/lib/sddm/state.conf", SDDM_STATE_CONF_CONTENT, 0o644)
        self.write_text("etc/sudoers.d/10-wheel", f"%wheel\tALL=(ALL:ALL) ALL\n", 0o440)
        self.write_text("etc/hostname", f"{self.config.hostname}\n", 0o644)
        self.write_text(
            "etc/hosts",
            f"127.0.0.1\tlocalhost\n::1\tlocalhost\n127.0.1.1\t{self.config.hostname}.localdomain {self.config.hostname}\n",
        )
        self.write_text("etc/locale.conf", render_locale_conf(self.config.locale, self.config.region))
        self.write_text("etc/locale.gen", render_locale_gen(self.config.locale, self.config.region), 0o644)
        self.write_text(
            "etc/vconsole.conf",
            render_vconsole_conf(self.config.keyboard_layout, self.config.keyboard_variant),
        )
        self.write_text("etc/timezone", f"{self.config.timezone}\n", 0o644)
        self.write_text(
            "etc/X11/xorg.conf.d/00-keyboard.conf",
            render_xorg_keyboard_conf(self.config.keyboard_layout, self.config.keyboard_variant),
            0o644,
        )
        self.write_text(
            "etc/systemd/system/systemd-firstboot.service.d/10-marklinux-no-prompt.conf",
            FIRSTBOOT_DROPIN_CONTENT,
            0o644,
        )
        # Ensure Pacman can reach official Arch HTTPS mirrors and enforces strict signatures.
        self.write_text("etc/pacman.d/mirrorlist", DEFAULT_ARCH_MIRRORLIST, 0o644)
        pacman_conf_path = self.target_root / "etc" / "pacman.conf"
        if pacman_conf_path.is_file():
            validate_pacman_conf_siglevel(pacman_conf_path.read_text(encoding="utf-8"))
        # The rootfs copy deliberately excludes volatile directories, so recreate
        # them with the permissions expected by the installed system.
        for relative_path in ("tmp", "var/tmp"):
            directory = self.target_root / relative_path
            directory.mkdir(parents=True, exist_ok=True)
            directory.chmod(0o1777)
        localtime = self.target_root / "etc" / "localtime"
        if localtime.exists() or localtime.is_symlink():
            localtime.unlink()
        localtime.symlink_to(f"/usr/share/zoneinfo/{self.config.timezone}")
        # _copy_rootfs excludes /etc/resolv.conf; restore the systemd-resolved stub
        # symlink on targets where systemd-resolved.service is enabled.
        resolved_want = (
            self.target_root
            / "etc"
            / "systemd"
            / "system"
            / "multi-user.target.wants"
            / "systemd-resolved.service"
        )
        resolv_conf = self.target_root / "etc" / "resolv.conf"
        if (resolved_want.exists() or resolved_want.is_symlink()) and not (
            resolv_conf.exists() or resolv_conf.is_symlink()
        ):
            resolv_conf.parent.mkdir(parents=True, exist_ok=True)
            resolv_conf.symlink_to("/run/systemd/resolve/stub-resolv.conf")
        self.write_text(
            "etc/skel/.config/marklinux/performance-profile",
            f"{PERFORMANCE_PROFILE_KEYS[self.config.performance_profile]}\n",
            0o644,
        )
        self.write_text(
            "etc/skel/.config/marklinux/regional.json",
            render_regional_metadata_json(self.config),
            0o644,
        )
        hypr_config = self.target_root / "etc" / "skel" / ".config" / "hypr" / "hyprland.lua"
        if hypr_config.is_file():
            patched_hypr = patch_hyprland_keyboard_config(
                hypr_config.read_text(encoding="utf-8"),
                self.config.keyboard_layout,
                self.config.keyboard_variant,
            )
            self.write_text("etc/skel/.config/hypr/hyprland.lua", patched_hypr, 0o644)

        with self.chroot_mounts() as chroot_target:
            enable_units = ["NetworkManager.service", "bluetooth.service", "fstrim.timer"]
            if has_nm_wait_online:
                enable_units.append("NetworkManager-wait-online.service")
            if has_binderfs:
                enable_units.append("mark-binderfs.service")
            if has_waydroid_broker:
                enable_units.append("mark-waydroid-broker.service")
            if has_waydroid_net:
                enable_units.append("mark-waydroid-net.service")
            if has_timesyncd:
                enable_units.append("systemd-timesyncd.service")
            if has_pacman_init:
                enable_units.append("pacman-init.service")
            self.chroot_run(["/usr/bin/systemctl", "enable", *enable_units])
            if has_sddm:
                self.chroot_run(["/usr/bin/chown", "-R", "sddm:sddm", "/var/lib/sddm"], check=False)
                self.chroot_run(["/usr/bin/chmod", "0750", "/var/lib/sddm"], check=False)
                self.chroot_run(["/usr/bin/systemctl", "enable", "sddm.service"])
                self.chroot_run(["/usr/bin/systemctl", "set-default", "graphical.target"])
            else:
                self.chroot_run(["/usr/bin/systemctl", "enable", "getty@tty1.service"])
                self.chroot_run(["/usr/bin/systemctl", "set-default", "multi-user.target"])
            self.chroot_run(["/usr/bin/systemd-machine-id-setup"])
            self._initialize_pacman_keyring()
            # The live session runs as this account, so userdel's busy check
            # would otherwise refuse to edit the target passwd.
            # CRITICAL: When reusing an existing preserved /home partition
            # (format_home=False), NEVER pass --remove to userdel so any
            # pre-existing /home/mark directory is preserved intact.
            if active_plan is not None:
                preserve_home = bool(active_plan.home_partition_path) and not active_plan.format_home
            else:
                preserve_home = bool(self.config.home_partition) and not self.config.format_home
            userdel_cmd = (
                ["/usr/bin/userdel", "--force", "mark"]
                if preserve_home
                else ["/usr/bin/userdel", "--force", "--remove", "mark"]
            )
            self.chroot_run(userdel_cmd, check=False)
            self.chroot_run(["/usr/bin/groupdel", "--force", "mark"], check=False)
            self.chroot_run([
                "/usr/bin/useradd", "-m", "-U", "-c", self.config.full_name,
                "-G", "wheel,video,render,input,audio,storage,optical",
                "-s", "/usr/bin/bash", self.config.username,
            ])
            self._remove(
                self.target_root / "home" / self.config.username / ".config" / "autostart" / "mark-linux-welcome.desktop"
            )
            self.chroot_run(["/usr/bin/chpasswd"], input_text=f"{self.config.username}:{self.password}\n")
            self.chroot_run(["/usr/bin/locale-gen"])
            self.chroot_run(["/usr/bin/hwclock", "--systohc"], check=False)
            self.chroot_run(["/usr/bin/systemctl", "daemon-reload"])
            self._ensure_mkinitcpio_presets()
            try:
                self.chroot_run(["/usr/bin/mkinitcpio", "-P"])
            except Exception as error:  # noqa: BLE001 - re-raised with diagnostics
                raise InstallError(
                    "Target initramfs generation failed (mkinitcpio -P in the target chroot): "
                    f"{error}. The installation is incomplete and would not boot; "
                    "see the installer log for the full mkinitcpio output."
                ) from error

    def _initialize_pacman_keyring(self) -> None:
        """Initialize the installed system's unique Pacman GPG keyring and populate trusted keys.

        Must be called inside an active ``chroot_mounts()`` context. Generates a
        fresh machine-local master signing key on the target and populates the
        official Arch Linux keyring plus the independent Mark Linux custom public
        keyring (when present), then terminates chroot gpg-agent daemons so
        unmounting the target root never fails with EBUSY.
        """
        keyrings_dir = self.target_root / "usr" / "share" / "pacman" / "keyrings"
        arch_gpg = keyrings_dir / "archlinux.gpg"
        arch_trusted = keyrings_dir / "archlinux-trusted"
        if not arch_gpg.is_file() or arch_gpg.stat().st_size == 0 or not arch_trusted.is_file() or arch_trusted.stat().st_size == 0:
            raise InstallError(
                "Official Arch Linux keyring files are missing in target /usr/share/pacman/keyrings "
                "(expected non-empty archlinux.gpg and archlinux-trusted)."
            )

        priv_marker = b"BEGIN PGP " + b"PRIVATE KEY BLOCK"
        if priv_marker in arch_gpg.read_bytes():
            raise InstallError("Forbidden private PGP key block detected in target archlinux.gpg.")

        ml_gpg = keyrings_dir / "marklinux.gpg"
        ml_trusted = keyrings_dir / "marklinux-trusted"
        has_ml_gpg = ml_gpg.is_file() and ml_gpg.stat().st_size > 0
        has_ml_trusted = ml_trusted.is_file() and ml_trusted.stat().st_size > 0
        if has_ml_gpg != has_ml_trusted:
            raise InstallError(
                "Partial Mark Linux custom keyring in target /usr/share/pacman/keyrings "
                "(both marklinux.gpg and marklinux-trusted must be present together)."
            )
        if has_ml_gpg and priv_marker in ml_gpg.read_bytes():
            raise InstallError("Forbidden private PGP key block detected in target marklinux.gpg.")

        for blob_path in (arch_gpg, *((ml_gpg,) if has_ml_gpg else ())):
            if _openpgp_blob_has_secret_packet(blob_path.read_bytes()):
                raise InstallError(
                    f"Forbidden binary OpenPGP secret-key packet detected in target {blob_path.name}."
                )

        try:
            self.chroot_run(["/usr/bin/pacman-key", "--init"])
            self.chroot_run(["/usr/bin/pacman-key", "--populate", "archlinux"])
            if has_ml_gpg:
                self.chroot_run(["/usr/bin/pacman-key", "--populate", "marklinux"])
        finally:
            self.chroot_run(
                ["/usr/bin/gpgconf", "--homedir", "/etc/pacman.d/gnupg", "--kill", "all"],
                check=False,
            )

    def _detect_kernel_image(self) -> tuple[str, Path]:
        """Detect the installed kernel package flavor and image path under /boot."""
        boot_dir = self.target_root / "boot"
        for flavor in ("linux-zen", "linux"):
            candidate = boot_dir / f"vmlinuz-{flavor}"
            if candidate.is_file():
                return flavor, candidate
        if boot_dir.is_dir():
            for candidate in sorted(boot_dir.glob("vmlinuz-*")):
                if candidate.is_file():
                    return candidate.name.removeprefix("vmlinuz-"), candidate
        raise InstallError(
            f"No kernel image found under {boot_dir} (checked vmlinuz-linux-zen, vmlinuz-linux, vmlinuz-*)."
        )

    def _ensure_mkinitcpio_presets(self) -> None:
        """Ensure mkinitcpio preset files exist before generating initramfs.

        The live rootfs is copied verbatim from the live ISO. Kernel packages
        may ship no ``etc/`` files, so ``/etc/mkinitcpio.d/`` may be empty.
        ``mkinitcpio -P`` requires at least one preset file; without it the
        command fails with ``No presets found in /etc/mkinitcpio.d``.

        Kernel versions and flavors (e.g. ``linux-zen``, ``linux``) are
        detected dynamically from ``/usr/lib/modules/`` and ``/boot/vmlinuz-*``.
        """
        preset_dir = self.target_root / "etc" / "mkinitcpio.d"
        modules_dir = self.target_root / "usr" / "lib" / "modules"
        boot_dir = self.target_root / "boot"

        existing = sorted(preset_dir.glob("*.preset")) if preset_dir.is_dir() else []
        if existing:
            return

        # --- Diagnostics collected for a useful error message ---
        kernel_versions: list[str] = []
        if modules_dir.is_dir():
            for entry in sorted(modules_dir.iterdir()):
                if entry.is_dir():
                    kernel_versions.append(entry.name)

        kernel_images: list[str] = []
        if boot_dir.is_dir():
            for entry in sorted(boot_dir.glob("vmlinuz*")):
                kernel_images.append(entry.name)

        if not kernel_versions and not kernel_images:
            detail = (
                "No installed kernel found. Cannot generate initramfs presets. "
                f"Checked {modules_dir} and {boot_dir}. "
                "Install a kernel package (e.g. 'linux-zen' or 'linux') before running the installer."
            )
            raise InstallError(detail)

        # If no module directories were found but kernel images exist,
        # try to derive kernel version from image name (e.g. vmlinuz-6.1.5-arch1-1)
        if not kernel_versions and kernel_images:
            for img in kernel_images:
                if img.startswith("vmlinuz-"):
                    kernel_versions.append(img.removeprefix("vmlinuz-"))

        # --- Generate a preset for each detected kernel ---
        preset_dir.mkdir(parents=True, exist_ok=True)
        generated_presets = 0
        checked_details: list[str] = []
        for kver in kernel_versions:
            # Verify kernel modules exist for this version
            kmod_dir = modules_dir / kver
            if not kmod_dir.is_dir():
                raise InstallError(
                    f"Kernel modules not found at {kmod_dir} for version {kver}."
                )

            # Resolve the package flavor specifically for THIS kver
            flavor = ""
            pkgbase_file = kmod_dir / "pkgbase"
            if pkgbase_file.is_file():
                candidate_pkgbase = pkgbase_file.read_text(encoding="utf-8", errors="replace").strip()
                if KERNEL_PKGBASE_PATTERN.fullmatch(candidate_pkgbase):
                    flavor = candidate_pkgbase
            if not flavor:
                if kver.endswith("-zen") or "-zen" in kver:
                    flavor = "linux-zen"
                elif kver.endswith("-lts") or "-lts" in kver:
                    flavor = "linux-lts"
                elif kver.endswith("-hardened") or "-hardened" in kver:
                    flavor = "linux-hardened"
                else:
                    flavor = "linux"

            # Resolve kernel image matching THIS kver/flavor
            kernel_image = boot_dir / f"vmlinuz-{flavor}"
            if not kernel_image.is_file():
                alt_image = boot_dir / f"vmlinuz-{kver}"
                if alt_image.is_file():
                    kernel_image = alt_image
                    flavor = kver
                elif len(kernel_versions) == 1:
                    flavor, kernel_image = self._detect_kernel_image()
                else:
                    checked_details.append(f"{kver} (expected vmlinuz-{flavor} or vmlinuz-{kver})")
                    continue

            preset_path = preset_dir / f"{flavor}.preset"
            preset_content = (
                f"# mkinitcpio preset file for the '{flavor}' package\n"
                "\n"
                'ALL_config="/etc/mkinitcpio.conf"\n'
                f'ALL_kver="/boot/{kernel_image.name}"\n'
                "\n"
                "PRESETS=('default' 'fallback')\n"
                "\n"
                'default_config="/etc/mkinitcpio.conf"\n'
                f'default_image="/boot/initramfs-{flavor}.img"\n'
                "\n"
                'fallback_config="/etc/mkinitcpio.conf"\n'
                f'fallback_image="/boot/initramfs-{flavor}-fallback.img"\n'
                'fallback_options="-S autodetect"\n'
            )
            preset_path.write_text(preset_content, encoding="utf-8")
            preset_path.chmod(0o644)
            generated_presets += 1

        if generated_presets == 0:
            raise InstallError(
                "Kernel image not found for any installed kernel module version. "
                f"Checked: {', '.join(checked_details) or ', '.join(kernel_versions)} under {boot_dir}."
            )

    def _install_bootloader(self) -> None:
        has_efi = Path("/sys/firmware/efi").is_dir()
        # /boot is copied empty by the installer, so create GRUB's output
        # directory before grub-mkconfig opens /boot/grub/grub.cfg.
        (self.target_root / "boot" / "grub").mkdir(parents=True, exist_ok=True)
        with self.chroot_mounts() as chroot_target:
            if self.is_partition_install:
                if not has_efi:
                    raise InstallError("Partition-based UEFI bootloader installation requires UEFI firmware.")
                efi_dir = self.partition_install_plan.efi_mount_point if self.partition_install_plan else "/boot/efi"
                try:
                    for argv in grub_partition_efi_commands(
                        efi_directory=efi_dir,
                        boot_directory="/boot",
                        no_nvram=False,
                    ):
                        self._run(argv)
                except InstallError as error:
                    warning_msg = (
                        "WARNING: UEFI NVRAM boot entry creation failed "
                        f"({error}); falling back to --no-nvram. "
                        "You may need to select MarkLinux in your UEFI firmware boot menu."
                    )
                    self._runner.log(warning_msg)
                    self._emit(warning_msg, self._percent)
                    for argv in grub_partition_efi_commands(
                        efi_directory=efi_dir,
                        boot_directory="/boot",
                        no_nvram=True,
                    ):
                        self._run(argv)
            elif has_efi:
                # Try writing the UEFI NVRAM entry first; fall back to --no-nvram
                # with a clear warning when firmware exposes no writable EFI vars,
                # and always install the removable fallback path.
                primary_cmd, removable_cmd = grub_efi_commands(no_nvram=False)
                try:
                    self._run(primary_cmd)
                except InstallError as error:
                    warning_msg = (
                        "WARNING: UEFI NVRAM boot entry creation failed "
                        f"({error}); falling back to --no-nvram with removable fallback."
                    )
                    self._runner.log(warning_msg)
                    self._emit(warning_msg, self._percent)
                    fallback_primary, _ = grub_efi_commands(no_nvram=True)
                    self._run(fallback_primary)
                self._run(removable_cmd)
            if self._should_install_bios_grub():
                self.chroot_run(["/usr/bin/grub-install", "--target=i386-pc", "--recheck", "--boot-directory=/boot", f"/dev/{self.config.disk_path.removeprefix('/dev/')}"])
            self.chroot_run(["/usr/bin/grub-mkconfig", "-o", "/boot/grub/grub.cfg"])

    def _verify(self) -> None:
        flavor, kernel_image = self._detect_kernel_image()
        kernel_boot_path = f"/boot/{kernel_image.name}"
        initramfs_boot_path = f"/boot/initramfs-{flavor}.img"
        pacman_conf_path = self.target_root / "etc" / "pacman.conf"
        if pacman_conf_path.is_file():
            validate_pacman_conf_siglevel(pacman_conf_path.read_text(encoding="utf-8"))
        with self.chroot_mounts() as chroot_target:
            ok = self.chroot_run(["/usr/bin/test", "-s", "/boot/grub/grub.cfg"], check=False)
            if ok.returncode != 0:
                raise RuntimeError("GRUB configuration was not generated at /boot/grub/grub.cfg.")
            grub_script_check = self.target_root / "usr" / "bin" / "grub-script-check"
            if grub_script_check.is_file():
                ok = self.chroot_run(
                    ["/usr/bin/grub-script-check", "/boot/grub/grub.cfg"],
                    check=False,
                )
                if ok.returncode != 0:
                    raise RuntimeError(
                        "GRUB configuration failed syntax validation (grub-script-check /boot/grub/grub.cfg)."
                    )
            ok = self.chroot_run(["/usr/bin/test", "-s", kernel_boot_path], check=False)
            if ok.returncode != 0:
                raise RuntimeError(f"Kernel image was not found at {kernel_boot_path}.")
            ok = self.chroot_run(["/usr/bin/test", "-s", initramfs_boot_path], check=False)
            if ok.returncode != 0:
                raise RuntimeError(f"Initramfs was not generated at {initramfs_boot_path}.")
            ok = self.chroot_run(["/usr/bin/id", self.config.username], check=False)
            if ok.returncode != 0:
                raise RuntimeError(f"Installed account {self.config.username} was not created.")
            for required_etc in (
                "/etc/fstab",
                "/etc/localtime",
                "/etc/locale.conf",
                "/etc/vconsole.conf",
                "/etc/hostname",
                "/etc/machine-id",
                "/etc/pacman.d/mirrorlist",
                "/etc/pacman.d/gnupg/trustdb.gpg",
            ):
                ok = self.chroot_run(["/usr/bin/test", "-s", required_etc], check=False)
                if ok.returncode != 0:
                    raise RuntimeError(
                        f"Required system configuration file was not generated at {required_etc}."
                    )
            has_pubring = (
                self.chroot_run(["/usr/bin/test", "-s", "/etc/pacman.d/gnupg/pubring.gpg"], check=False).returncode == 0
                or self.chroot_run(["/usr/bin/test", "-s", "/etc/pacman.d/gnupg/pubring.kbx"], check=False).returncode == 0
            )
            if not has_pubring:
                raise RuntimeError(
                    "Required Pacman public keyring was not generated at /etc/pacman.d/gnupg/pubring.{gpg,kbx}."
                )
            try:
                repair_bin = self.target_root / "usr" / "local" / "bin" / "mark-pacman-keyring-repair"
                if repair_bin.is_file():
                    ok = self.chroot_run(
                        ["/usr/local/bin/mark-pacman-keyring-repair", "--verify-only"],
                        check=False,
                    )
                else:
                    ok = self.chroot_run(["/usr/bin/pacman-key", "--list-keys"], check=False)
                if ok.returncode != 0:
                    raise RuntimeError(
                        "Installed Pacman GPG keyring failed trust verification."
                    )
            finally:
                self.chroot_run(
                    ["/usr/bin/gpgconf", "--homedir", "/etc/pacman.d/gnupg", "--kill", "all"],
                    check=False,
                )

        # Validate /etc/fstab exists, is non-empty, and references the actual target root UUID
        fstab_path = self.target_root / "etc" / "fstab"
        if not fstab_path.is_file() or fstab_path.stat().st_size == 0:
            raise RuntimeError("Target /etc/fstab is missing or empty.")
        fstab_text = fstab_path.read_text(encoding="utf-8", errors="replace")
        if self._target_root_uuid is not None:
            if f"UUID={self._target_root_uuid}" not in fstab_text:
                raise RuntimeError(
                    f"Target /etc/fstab does not reference target root UUID={self._target_root_uuid}."
                )

        # Validate /boot/grub/grub.cfg contains Mark Linux menuentry, kernel, initramfs, and root UUID
        grub_cfg_path = self.target_root / "boot" / "grub" / "grub.cfg"
        if not grub_cfg_path.is_file() or grub_cfg_path.stat().st_size == 0:
            raise RuntimeError("GRUB configuration file missing or empty at target /boot/grub/grub.cfg.")
        grub_cfg_text = grub_cfg_path.read_text(encoding="utf-8", errors="replace")
        if not re.search(r"menuentry\s+['\"][^'\"]*Mark Linux", grub_cfg_text, re.IGNORECASE):
            raise RuntimeError("GRUB configuration is missing a Mark Linux menuentry.")
        if "vmlinuz-" not in grub_cfg_text:
            raise RuntimeError("GRUB configuration is missing a kernel (vmlinuz-) entry.")
        if "initramfs-" not in grub_cfg_text:
            raise RuntimeError("GRUB configuration is missing an initramfs (initramfs-) entry.")
        if self._target_root_uuid is not None and f"root=UUID={self._target_root_uuid}" not in grub_cfg_text:
            raise RuntimeError(
                f"GRUB configuration does not reference target root=UUID={self._target_root_uuid}."
            )

        if self.is_partition_install and self.partition_install_plan is not None:
            efi_rel = self.partition_install_plan.efi_mount_point.lstrip("/")
            efi_root = self.target_root / efi_rel
            efi_exe = _find_efi_file_in_dir(efi_root, ("efi", "marklinux", "grubx64.efi"))
            if efi_exe is None or efi_exe.stat().st_size == 0:
                raise RuntimeError(
                    f"UEFI bootloader executable was not installed at /{efi_rel}/EFI/MarkLinux/grubx64.efi."
                )
            if self._esp_bootx64_sha256 is not None:
                bootx64_file = _find_efi_file_in_dir(efi_root, ("efi", "boot", "bootx64.efi"))
                if bootx64_file is None:
                    raise RuntimeError(
                        "Fallback UEFI bootloader (/EFI/BOOT/BOOTX64.EFI) is missing from the reused ESP after installation!"
                    )
                if _sha256_file(bootx64_file) != self._esp_bootx64_sha256:
                    raise RuntimeError(
                        "Fallback UEFI bootloader (/EFI/BOOT/BOOTX64.EFI) SHA-256 changed during installation!"
                    )
            windows_expected = (
                self.partition_install_plan.windows_boot is not None
                or bool(self.config.windows_esp_uuid)
            )
            if windows_expected:
                if "Windows Boot Manager" not in grub_cfg_text or "bootmgfw.efi" not in grub_cfg_text:
                    raise RuntimeError(
                        "GRUB configuration is missing the Windows Boot Manager chainload entry."
                    )
            if self._windows_bootmgfw_sha256 is not None and self.partition_install_plan.windows_boot is not None:
                if self.partition_install_plan.windows_boot.esp_path == self.partition_install_plan.efi_partition_path:
                    bootmgfw_file = _find_windows_boot_manager_in_dir(efi_root)
                    if bootmgfw_file is None:
                        raise RuntimeError(
                            "Windows Boot Manager (bootmgfw.efi) is missing from the shared ESP after installation!"
                        )
                    post_hash = _sha256_file(bootmgfw_file)
                else:
                    post_hash = self._record_windows_bootmgfw_hash(
                        self._inspect_topology(),
                        self.partition_install_plan,
                    )
                if post_hash != self._windows_bootmgfw_sha256:
                    raise RuntimeError(
                        "Windows Boot Manager (bootmgfw.efi) SHA-256 changed during installation!"
                    )
        elif not self.is_partition_install and Path("/sys/firmware/efi").is_dir():
            efi_rel = "boot/efi" if self._efi_mounted else "boot"
            efi_root = self.target_root / efi_rel
            # Check primary MarkLinux EFI executable and removable fallback BOOTX64.EFI
            efi_exe = _find_efi_file_in_dir(efi_root, ("efi", "marklinux", "grubx64.efi"))
            if efi_exe is None and efi_rel == "boot":
                alt_root = self.target_root / "boot" / "efi"
                if alt_root.is_dir():
                    efi_exe = _find_efi_file_in_dir(alt_root, ("efi", "marklinux", "grubx64.efi"))
                    if efi_exe is not None:
                        efi_root = alt_root
                        efi_rel = "boot/efi"
            if efi_exe is None or efi_exe.stat().st_size == 0:
                raise RuntimeError(
                    f"UEFI bootloader executable was not installed at /{efi_rel}/EFI/MarkLinux/grubx64.efi."
                )
            bootx64_exe = _find_efi_file_in_dir(efi_root, ("efi", "boot", "bootx64.efi"))
            if bootx64_exe is None or bootx64_exe.stat().st_size == 0:
                raise RuntimeError(
                    f"Removable UEFI fallback bootloader was not installed at /{efi_rel}/EFI/BOOT/BOOTX64.EFI."
                )

    def _cleanup_mounts(self) -> None:
        for chroot_mp in reversed(list(self._active_chroot_mounts)):
            self._run(["/usr/sbin/umount", str(chroot_mp)], check=False)
        self._active_chroot_mounts.clear()
        if self._swap_device:
            self._run(["swapoff", self._swap_device], check=False)
            self._swap_device = None
        if self._efi_mounted:
            efi_rel = (
                self.partition_install_plan.efi_mount_point.lstrip("/")
                if self.partition_install_plan is not None
                else "boot/efi"
            )
            self._run(["/usr/sbin/umount", str(self.target_root / efi_rel)], check=False)
            self._efi_mounted = False
        if self._boot_mounted:
            self._run(["/usr/sbin/umount", str(self.target_root / "boot")], check=False)
            self._boot_mounted = False
        if self._home_mounted:
            self._run(["/usr/sbin/umount", str(self.target_root / "home")], check=False)
            self._home_mounted = False
        if self._root_mounted:
            self._run(["/usr/sbin/umount", str(self.target_root)], check=False)
            self._root_mounted = False
        # Also clean up any remaining active submounts under target_root visible in /proc/mounts
        for mp in self._find_mounts_under_target():
            self._run(["/usr/sbin/umount", mp], check=False)
        self._run(["/usr/bin/sync"], check=False)


def build_config_from_arguments(
    *,
    disk: str,
    disk_size_bytes: int,
    user: str,
    full_name: str,
    timezone: str,
    keyboard_layout: str,
    performance_profile: str,
    filesystem: str,
    no_swap: bool,
    hostname: str,
    locale: str = "en_US.UTF-8",
    region: str = "",
    date_format: str = "24h-iso",
    keyboard_variant: str = "",
    install_mode: str | InstallMode = InstallMode.ERASE_DISK,
    root_partition: str | None = None,
    efi_partition: str | None = None,
    home_partition: str | None = None,
    format_home: bool = False,
    swap_partition: str | None = None,
    free_start_sector: int | None = None,
    expected_root_partuuid: str | None = None,
    expected_efi_uuid: str | None = None,
    windows_esp_uuid: str | None = None,
) -> InstallConfig:
    normalized_mode = normalize_install_mode(install_mode)
    return InstallConfig(
        disk_path=disk,
        disk_size_bytes=disk_size_bytes,
        username=user,
        full_name=full_name or user,
        timezone=timezone,
        keyboard_layout=keyboard_layout,
        performance_profile=performance_profile,
        filesystem=filesystem,
        include_swap=not no_swap,
        hostname=hostname,
        locale=locale,
        region=region,
        date_format=date_format,
        keyboard_variant=keyboard_variant,
        install_mode=normalized_mode,
        root_partition=root_partition,
        efi_partition=efi_partition,
        home_partition=home_partition,
        format_home=format_home,
        swap_partition=swap_partition,
        free_start_sector=free_start_sector,
        expected_root_partuuid=expected_root_partuuid,
        expected_efi_uuid=expected_efi_uuid,
        windows_esp_uuid=windows_esp_uuid,
    )


def _read_confirm_token(confirm_path: str | Path) -> str:
    """Safely read a one-time confirmation token from a regular non-symlink file."""
    flags = os.O_RDONLY | os.O_NOFOLLOW | getattr(os, "O_NONBLOCK", 0)
    fd = os.open(os.fspath(confirm_path), flags)
    try:
        st = os.fstat(fd)
        if not stat.S_ISREG(st.st_mode):
            raise OSError(errno.EINVAL, "Confirmation token path is not a regular file")
        if st.st_size > CONFIRM_TOKEN_MAX_BYTES:
            raise OSError(errno.EFBIG, "Confirmation token file exceeds size limit")
        chunks: list[bytes] = []
        total = 0
        while total <= CONFIRM_TOKEN_MAX_BYTES:
            chunk = os.read(fd, CONFIRM_TOKEN_MAX_BYTES + 1 - total)
            if not chunk:
                break
            chunks.append(chunk)
            total += len(chunk)
        if total > CONFIRM_TOKEN_MAX_BYTES:
            raise OSError(errno.EFBIG, "Confirmation token file exceeds size limit")
    finally:
        os.close(fd)
    return b"".join(chunks).decode("utf-8").strip()


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Mark Linux real installer backend")
    parser.add_argument(
        "--inspect-storage",
        action="store_true",
        help="Print live storage topology JSON (read-only) and exit.",
    )
    parser.add_argument(
        "--install-mode",
        choices=["erase", "erase_disk", "existing_partition", "manual", "unallocated", "alongside"],
        default="erase_disk",
        help="Installation mode (default: erase_disk).",
    )
    parser.add_argument("--disk", default=None)
    parser.add_argument("--disk-size-bytes", type=int, default=0)
    parser.add_argument("--root-partition", default=None)
    parser.add_argument("--efi-partition", default=None)
    parser.add_argument("--home-partition", default=None)
    parser.add_argument("--format-home", action="store_true", default=False)
    parser.add_argument("--swap-partition", default=None)
    parser.add_argument("--free-start-sector", type=int, default=None)
    parser.add_argument("--expected-root-partuuid", default=None)
    parser.add_argument("--expected-efi-uuid", default=None)
    parser.add_argument("--windows-esp-uuid", default=None)
    parser.add_argument("--user", default="mark")
    parser.add_argument("--full-name", default="")
    parser.add_argument("--timezone", default="UTC")
    parser.add_argument("--keyboard-layout", default="us")
    parser.add_argument("--keyboard-variant", default="")
    parser.add_argument("--locale", default="en_US.UTF-8")
    parser.add_argument("--region", default="")
    parser.add_argument("--date-format", default="24h-iso")
    parser.add_argument("--performance-profile", default="Balanced")
    parser.add_argument("--filesystem", default="ext4")
    parser.add_argument("--no-swap", action="store_true")
    parser.add_argument("--hostname", default="marklinux")
    parser.add_argument("--validate-only", action="store_true")
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--yes", action="store_true")
    parser.add_argument(
        "--confirm-file",
        default=str(CONFIRM_TOKEN_DEFAULT),
        help="One-time confirmation token file produced by the graphical installer.",
    )
    parser.add_argument(
        "--cancel-file",
        default=None,
        help="Optional sentinel path created by an unprivileged UI to request cross-UID cancellation.",
    )
    parser.add_argument("--password-stdin", action="store_true")
    args = parser.parse_args(argv)

    if args.inspect_storage:
        try:
            topology = inspect_live_storage_topology(
                esp_windows_probe=lambda part: probe_esp_for_windows_boot_manager(
                    part.path, part.mountpoints
                )[0]
            )
        except Exception as error:
            print(f"Mark Linux storage inspection failed: {error}", file=sys.stderr)
            return 1
        print(json.dumps(topology.to_dict(), indent=2))
        return 0

    install_mode = normalize_install_mode(args.install_mode)
    is_partition_install = install_mode != InstallMode.ERASE_DISK
    resolved_disk = args.disk
    if resolved_disk is None:
        if is_partition_install and args.root_partition and is_partition_path(args.root_partition):
            resolved_disk = parent_disk_for_partition(args.root_partition)
        else:
            resolved_disk = ""

    def _build_cfg() -> InstallConfig:
        return build_config_from_arguments(
            disk=resolved_disk,
            disk_size_bytes=args.disk_size_bytes,
            user=args.user,
            full_name=args.full_name,
            timezone=args.timezone,
            keyboard_layout=args.keyboard_layout,
            keyboard_variant=args.keyboard_variant,
            locale=args.locale,
            region=args.region,
            date_format=args.date_format,
            performance_profile=args.performance_profile,
            filesystem=args.filesystem,
            no_swap=args.no_swap,
            hostname=args.hostname,
            install_mode=install_mode,
            root_partition=args.root_partition,
            efi_partition=args.efi_partition,
            home_partition=args.home_partition,
            format_home=args.format_home,
            swap_partition=args.swap_partition,
            free_start_sector=args.free_start_sector,
            expected_root_partuuid=args.expected_root_partuuid,
            expected_efi_uuid=args.expected_efi_uuid,
            windows_esp_uuid=args.windows_esp_uuid,
        )

    config = _build_cfg()

    if args.validate_only:
        try:
            validate_install_config(config)
        except (ValueError, TypeError) as error:
            print(f"Mark Linux installer validation failed: {error}", file=sys.stderr)
            return 1
        print("VALID")
        return 0

    if not is_partition_install and not config.disk_path:
        print(
            "Mark Linux installer failed: --disk is required in erase_disk mode.",
            file=sys.stderr,
        )
        return 1

    allowed_tokens = (
        {CONFIRM_TOKEN_PARTITION_INSTALL, CONFIRM_TOKEN_CONTENT}
        if is_partition_install
        else {CONFIRM_TOKEN_CONTENT}
    )

    if not args.dry_run and not args.yes:
        if is_partition_install:
            answer = input("Type INSTALL to start the partition-based installation: ")
            if answer.strip() not in allowed_tokens:
                print("Aborted: install confirmation was not typed.")
                return 1
        else:
            answer = input("Type ERASE to start the real installation on the selected disk: ")
            if answer.strip() != "ERASE":
                print("Aborted: erase confirmation was not typed.")
                return 1

    if args.password_stdin:
        password = sys.stdin.readline().rstrip("\n")
    else:
        password = __import__("getpass").getpass("New password: ")

    if not password:
        print("Mark Linux installer failed: password must not be empty.", file=sys.stderr)
        return 1

    if args.yes and not args.dry_run:
        # --yes is the non-interactive path used by the graphical installer. It
        # is only honored when the GUI has written a one-time confirmation token
        # after the user confirmed in the dialog; this keeps the polkit
        # live-session rule from bypassing the interactive check.
        try:
            token = _read_confirm_token(args.confirm_file)
        except OSError:
            print(
                "Mark Linux installer failed: --yes requires a confirmation token "
                "from the graphical installer.",
                file=sys.stderr,
            )
            return 1
        except UnicodeDecodeError:
            print("Mark Linux installer failed: invalid confirmation token.", file=sys.stderr)
            return 1
        if token not in allowed_tokens:
            print("Mark Linux installer failed: invalid confirmation token.", file=sys.stderr)
            return 1
        try:
            Path(args.confirm_file).unlink()
        except OSError:
            pass

    if args.dry_run:
        try:
            validate_install_config(config)
        except (ValueError, TypeError) as error:
            print(f"Mark Linux installer failed: {error}", file=sys.stderr)
            return 1
        print("dry-run requested; validate and plan only")
        return 0

    installer = Installer(
        config=config,
        password=password,
        progress=lambda message, percent=None: print(message, flush=True),
        progress_mode=False,
        confirm_file=args.confirm_file if args.yes else None,
        cancel_file=args.cancel_file,
    )
    try:
        installer.run()
    except InstallCancelledError as error:
        print(f"Mark Linux installer cancelled: {error}", file=sys.stderr)
        if error.signum == signal.SIGTERM:
            return 143
        return 130
    except (RuntimeError, ValueError, OSError) as error:
        print(f"Mark Linux installer failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
