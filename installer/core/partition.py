"""Mark Linux partition planning and disk safety validation engine.

Computes sector-aligned GPT partition tables, discovers live storage topology,
and validates dedicated-partition and full-disk safety invariants.
Never writes to disks; produces structured layout plans for inspection and execution.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
from dataclasses import dataclass, field
from enum import Enum
from pathlib import Path
from typing import Any, Callable, Sequence


MINIMUM_DISK_BYTES = 20 * 1024**3  # 20 GiB planning minimum
ESP_SIZE_BYTES = 512 * 1024 * 1024  # 512 MiB EFI System Partition
BIOS_BOOT_SIZE_BYTES = 1024 * 1024  # 1 MiB BIOS boot partition for GRUB i386-pc
SECTOR_SIZE = 512
ALIGNMENT_SECTORS = 2048  # 1 MiB alignment boundary
GPT_HEADER_SECTORS = 34  # Primary GPT header + partition table sectors
GPT_BACKUP_SECTORS = 33  # Backup GPT sectors at end of disk

GPT_TYPE_ESP = "c12a7328-f81f-11d2-ba4b-00a0c93ec93b"
GPT_TYPE_BIOS_BOOT = "21686148-6449-6e6f-744e-656564454649"
GPT_TYPE_LINUX_ROOT_X86_64 = "4f68bce3-e8cd-4db1-96e7-f311fe641777"
GPT_TYPE_LINUX_SWAP = "0657fd6d-a4ab-43c4-84e5-0933c84b4f4f"
GPT_TYPE_MSR = "e3c9e316-0b5c-4db8-817d-f92df00215ae"
GPT_TYPE_WIN_RECOVERY = "de94bba4-06d1-4d40-a16a-bfd50179d6ac"
GPT_TYPE_MS_BASIC_DATA = "ebd0a0a2-b9e5-4433-87c0-68b6b72699c7"
GPT_TYPE_LINUX_FS = "0fc63daf-8483-4772-8e79-3d69d8477de4"

DEFAULT_SHRINK_GUIDANCE = (
    "No unallocated space >= 20 GiB was found. Mark Linux does not automatically "
    "shrink existing partitions. Prepare at least 20 GiB of unallocated GPT space "
    "using an appropriate disk-management tool (such as GParted or your existing "
    "OS disk manager), or select an existing dedicated partition."
)

_DATA_LABEL_KEYWORDS = (
    "data",
    "backup",
    "media",
    "archive",
    "games",
    "shared",
    "storage",
)

DEVICE_PATTERN = re.compile(
    r"^/dev/(?:sd[a-z]+|vd[a-z]+|xvd[a-z]+|nvme[0-9]+n[0-9]+|mmcblk[0-9]+)$"
)
WHOLE_DISK_PATTERN = re.compile(
    r"^/dev/(?:sd[a-z]+|vd[a-z]+|xvd[a-z]+|nvme[0-9]+n[0-9]+|mmcblk[0-9]+|loop[0-9]+)$"
)
PART_DEVICE_PATTERN = re.compile(
    r"^/dev/(?:(?:sd|vd|xvd)[a-z]+[0-9]+|(?:nvme[0-9]+n[0-9]+|mmcblk[0-9]+|loop[0-9]+)p[0-9]+)$"
)
_P_SUFFIX_PART_RE = re.compile(
    r"^(/dev/(?:nvme[0-9]+n[0-9]+|mmcblk[0-9]+|loop[0-9]+))p([0-9]+)$"
)
_NUM_SUFFIX_PART_RE = re.compile(r"^(/dev/(?:sd|vd|xvd)[a-z]+)([0-9]+)$")


def is_whole_disk_path(path: str) -> bool:
    """Return True if path refers to a supported whole block device (not a partition)."""
    return isinstance(path, str) and WHOLE_DISK_PATTERN.fullmatch(path) is not None


def is_partition_path(path: str) -> bool:
    """Return True if path refers to a numbered partition block device."""
    return isinstance(path, str) and PART_DEVICE_PATTERN.fullmatch(path) is not None


def parent_disk_for_partition(part_path: str) -> str:
    """Return the parent whole-disk path for a numbered partition device path."""
    if not is_partition_path(part_path):
        raise ValueError(f"Invalid partition device path: {part_path}")
    match = _P_SUFFIX_PART_RE.fullmatch(part_path) or _NUM_SUFFIX_PART_RE.fullmatch(part_path)
    if not match:
        raise ValueError(f"Could not determine parent disk for partition: {part_path}")
    return match.group(1)


def partition_number_from_path(part_path: str) -> int:
    """Extract the 1-based partition number from a partition device path."""
    if not is_partition_path(part_path):
        raise ValueError(f"Invalid partition device path: {part_path}")
    match = _P_SUFFIX_PART_RE.fullmatch(part_path) or _NUM_SUFFIX_PART_RE.fullmatch(part_path)
    if not match:
        raise ValueError(f"Could not extract partition number from: {part_path}")
    number = int(match.group(2))
    if number <= 0:
        raise ValueError(f"Partition number must be positive: {part_path}")
    return number


def _partition_path_for_disk(disk_path: str, part_number: int) -> str:
    """Build the canonical partition path for a disk and 1-based partition number."""
    if not is_whole_disk_path(disk_path):
        raise ValueError(f"Invalid whole disk path: {disk_path}")
    if part_number <= 0:
        raise ValueError(f"Partition number must be positive, got: {part_number}")
    if disk_path.startswith(("/dev/nvme", "/dev/mmcblk", "/dev/loop")):
        return f"{disk_path}p{part_number}"
    return f"{disk_path}{part_number}"


def is_device_or_partition_of(disk_path: str, candidate_path: str) -> bool:
    """Match a whole disk or its numbered partitions without prefix collisions."""
    if candidate_path == disk_path:
        return True
    if not candidate_path.startswith(disk_path):
        return False
    suffix = candidate_path[len(disk_path):]
    if disk_path.startswith(("/dev/nvme", "/dev/mmcblk", "/dev/loop")):
        return re.fullmatch(r"p[0-9]+", suffix) is not None
    return re.fullmatch(r"[0-9]+", suffix) is not None


class FilesystemType(str, Enum):
    EXT4 = "ext4"
    BTRFS = "btrfs"


class BootloaderType(str, Enum):
    SYSTEMD_BOOT = "systemd-boot"
    GRUB = "grub"


class InstallMode(str, Enum):
    ERASE_DISK = "erase_disk"
    UNALLOCATED = "unallocated"
    ALONGSIDE = "alongside"
    EXISTING_PARTITION = "existing_partition"
    MANUAL = "manual"


@dataclass
class PartitionPlan:
    number: int
    name: str
    type_guid: str
    start_sector: int
    end_sector: int
    size_bytes: int
    filesystem: str
    mount_point: str
    flags: list[str] = field(default_factory=list)

    @property
    def size_gib(self) -> float:
        return round(self.size_bytes / (1024**3), 2)


@dataclass
class DiskLayoutPlan:
    device_path: str
    disk_size_bytes: int
    partition_table: str
    partitions: list[PartitionPlan]
    filesystem: FilesystemType
    bootloader: BootloaderType
    swap_enabled: bool
    swap_size_bytes: int
    unallocated_bytes: int

    def to_dict(self) -> dict[str, Any]:
        return {
            "device_path": self.device_path,
            "disk_size_bytes": self.disk_size_bytes,
            "disk_size_gib": round(self.disk_size_bytes / (1024**3), 2),
            "partition_table": self.partition_table,
            "filesystem": self.filesystem.value,
            "bootloader": self.bootloader.value,
            "swap_enabled": self.swap_enabled,
            "swap_size_bytes": self.swap_size_bytes,
            "unallocated_bytes": self.unallocated_bytes,
            "partitions": [
                {
                    "number": p.number,
                    "name": p.name,
                    "type_guid": p.type_guid,
                    "start_sector": p.start_sector,
                    "end_sector": p.end_sector,
                    "size_bytes": p.size_bytes,
                    "size_gib": p.size_gib,
                    "filesystem": p.filesystem,
                    "mount_point": p.mount_point,
                    "flags": p.flags,
                }
                for p in self.partitions
            ],
        }


@dataclass
class PartitionInfo:
    path: str
    parent_disk: str
    part_number: int
    start_sector: int
    end_sector: int
    size_bytes: int
    fstype: str
    parttype: str
    partuuid: str
    uuid: str
    label: str
    partlabel: str
    mountpoints: list[str]
    is_mounted: bool
    os_role: str
    is_protected: bool
    protection_reason: str
    has_windows_boot_manager: bool = False
    fsused_bytes: int | None = None
    fsavail_bytes: int | None = None
    contains_existing_data: bool = False
    existing_os_hint: str = ""

    def to_dict(self) -> dict[str, Any]:
        return {
            "path": self.path,
            "parent_disk": self.parent_disk,
            "part_number": self.part_number,
            "start_sector": self.start_sector,
            "end_sector": self.end_sector,
            "size_bytes": self.size_bytes,
            "size_gib": round(self.size_bytes / (1024**3), 2),
            "fstype": self.fstype,
            "parttype": self.parttype,
            "partuuid": self.partuuid,
            "uuid": self.uuid,
            "label": self.label,
            "partlabel": self.partlabel,
            "mountpoints": list(self.mountpoints),
            "is_mounted": self.is_mounted,
            "os_role": self.os_role,
            "is_protected": self.is_protected,
            "protection_reason": self.protection_reason,
            "has_windows_boot_manager": self.has_windows_boot_manager,
            "fsused_bytes": self.fsused_bytes,
            "fsavail_bytes": self.fsavail_bytes,
            "contains_existing_data": self.contains_existing_data,
            "existing_os_hint": self.existing_os_hint,
        }


@dataclass
class FreeSpaceRegion:
    disk_path: str
    start_sector: int
    end_sector: int
    size_bytes: int
    usable_for_install: bool

    def to_dict(self) -> dict[str, Any]:
        return {
            "disk_path": self.disk_path,
            "start_sector": self.start_sector,
            "end_sector": self.end_sector,
            "size_bytes": self.size_bytes,
            "size_gib": round(self.size_bytes / (1024**3), 2),
            "usable_for_install": self.usable_for_install,
        }


@dataclass
class DiskInfo:
    path: str
    size_bytes: int
    model: str
    pttype: str
    is_read_only: bool
    is_live_medium: bool
    partitions: list[PartitionInfo]
    free_regions: list[FreeSpaceRegion]

    def to_dict(self) -> dict[str, Any]:
        return {
            "path": self.path,
            "size_bytes": self.size_bytes,
            "size_gib": round(self.size_bytes / (1024**3), 2),
            "model": self.model,
            "pttype": self.pttype,
            "is_read_only": self.is_read_only,
            "is_live_medium": self.is_live_medium,
            "partitions": [p.to_dict() for p in self.partitions],
            "free_regions": [r.to_dict() for r in self.free_regions],
        }


@dataclass
class WindowsBootInfo:
    esp_path: str
    esp_disk: str
    esp_uuid: str
    bootmgfw_relpath: str = "/EFI/Microsoft/Boot/bootmgfw.efi"

    def to_dict(self) -> dict[str, Any]:
        return {
            "esp_path": self.esp_path,
            "esp_disk": self.esp_disk,
            "esp_uuid": self.esp_uuid,
            "bootmgfw_relpath": self.bootmgfw_relpath,
        }


@dataclass
class StorageTopology:
    firmware_mode: str
    live_medium_disk: str
    disks: list[DiskInfo]
    windows_detected: bool
    windows_boot: WindowsBootInfo | None
    efi_partitions: list[PartitionInfo]
    shrink_guidance: str
    live_medium_disks: tuple[str, ...] = ()

    def __post_init__(self) -> None:
        normalized: list[str] = []
        for disk in self.live_medium_disks:
            if isinstance(disk, str) and disk.strip() and disk.strip() not in normalized:
                normalized.append(disk.strip())
        if self.live_medium_disk and self.live_medium_disk not in normalized:
            normalized.insert(0, self.live_medium_disk)
        self.live_medium_disks = tuple(normalized)
        if not self.live_medium_disk and self.live_medium_disks:
            self.live_medium_disk = self.live_medium_disks[0]

    def to_dict(self) -> dict[str, Any]:
        return {
            "firmware_mode": self.firmware_mode,
            "live_medium_disk": self.live_medium_disk,
            "live_medium_disks": list(self.live_medium_disks),
            "disks": [d.to_dict() for d in self.disks],
            "windows_detected": self.windows_detected,
            "windows_boot": self.windows_boot.to_dict() if self.windows_boot else None,
            "efi_partitions": [p.to_dict() for p in self.efi_partitions],
            "shrink_guidance": self.shrink_guidance,
        }


@dataclass
class StorageFingerprint:
    disk_path: str
    disk_size_bytes: int
    pttype: str
    target_partition_path: str
    target_partuuid: str
    target_start_sector: int
    target_end_sector: int
    target_size_bytes: int
    efi_partition_path: str
    efi_uuid: str
    efi_partuuid: str
    expect_target_exists: bool = True
    home_partition_path: str = ""
    home_partuuid: str = ""
    home_start_sector: int = 0
    home_end_sector: int = 0
    home_size_bytes: int = 0
    swap_partition_path: str = ""
    swap_partuuid: str = ""
    swap_start_sector: int = 0
    swap_end_sector: int = 0
    swap_size_bytes: int = 0

    def to_dict(self) -> dict[str, Any]:
        return {
            "disk_path": self.disk_path,
            "disk_size_bytes": self.disk_size_bytes,
            "pttype": self.pttype,
            "target_partition_path": self.target_partition_path,
            "target_partuuid": self.target_partuuid,
            "target_start_sector": self.target_start_sector,
            "target_end_sector": self.target_end_sector,
            "target_size_bytes": self.target_size_bytes,
            "efi_partition_path": self.efi_partition_path,
            "efi_uuid": self.efi_uuid,
            "efi_partuuid": self.efi_partuuid,
            "expect_target_exists": self.expect_target_exists,
            "home_partition_path": self.home_partition_path,
            "home_partuuid": self.home_partuuid,
            "home_start_sector": self.home_start_sector,
            "home_end_sector": self.home_end_sector,
            "home_size_bytes": self.home_size_bytes,
            "swap_partition_path": self.swap_partition_path,
            "swap_partuuid": self.swap_partuuid,
            "swap_start_sector": self.swap_start_sector,
            "swap_end_sector": self.swap_end_sector,
            "swap_size_bytes": self.swap_size_bytes,
        }


@dataclass
class PartitionInstallPlan:
    mode: InstallMode
    disk_path: str
    filesystem: FilesystemType
    root_partition_path: str
    format_root: bool
    efi_partition_path: str
    efi_uuid: str
    efi_mount_point: str
    format_efi: bool
    home_partition_path: str | None
    format_home: bool
    swap_partition_path: str | None
    new_root_start_sector: int | None
    new_root_end_sector: int | None
    new_swap_start_sector: int | None
    new_swap_end_sector: int | None
    windows_boot: WindowsBootInfo | None
    fingerprint: StorageFingerprint
    destructive_summary: list[str]
    modified_partitions: list[dict[str, Any]] = field(default_factory=list)
    untouched_partitions: list[dict[str, Any]] = field(default_factory=list)

    def to_dict(self) -> dict[str, Any]:
        return {
            "mode": self.mode.value,
            "disk_path": self.disk_path,
            "filesystem": self.filesystem.value,
            "root_partition_path": self.root_partition_path,
            "format_root": self.format_root,
            "efi_partition_path": self.efi_partition_path,
            "efi_uuid": self.efi_uuid,
            "efi_mount_point": self.efi_mount_point,
            "format_efi": self.format_efi,
            "home_partition_path": self.home_partition_path,
            "format_home": self.format_home,
            "swap_partition_path": self.swap_partition_path,
            "new_root_start_sector": self.new_root_start_sector,
            "new_root_end_sector": self.new_root_end_sector,
            "new_swap_start_sector": self.new_swap_start_sector,
            "new_swap_end_sector": self.new_swap_end_sector,
            "windows_boot": self.windows_boot.to_dict() if self.windows_boot else None,
            "fingerprint": self.fingerprint.to_dict(),
            "destructive_summary": list(self.destructive_summary),
            "modified_partitions": [dict(item) for item in self.modified_partitions],
            "untouched_partitions": [dict(item) for item in self.untouched_partitions],
        }


# Backward-compatible alias for earlier callers/tests.
DualBootPlan = PartitionInstallPlan


def validate_target_disk(
    disk_path: str,
    disk_size_bytes: int,
    is_read_only: bool = False,
    active_mount_devices: set[str] | None = None,
) -> None:
    """Validate that target device is a writable whole disk not in active system use."""
    if not isinstance(disk_path, str) or not DEVICE_PATTERN.fullmatch(disk_path):
        raise ValueError(f"Invalid target disk path: {disk_path}. Must be a whole block device.")

    if isinstance(disk_size_bytes, bool) or not isinstance(disk_size_bytes, int):
        raise TypeError("Disk size must be an integer number of bytes.")

    if disk_size_bytes < MINIMUM_DISK_BYTES:
        raise ValueError(
            f"Disk size ({disk_size_bytes / 1024**3:.1f} GiB) is smaller than the required 20 GiB minimum."
        )

    if is_read_only:
        raise ValueError(f"Target disk {disk_path} is flagged read-only and cannot be modified.")

    if active_mount_devices:
        for mounted in active_mount_devices:
            if is_device_or_partition_of(disk_path, mounted):
                raise ValueError(
                    f"Target disk {disk_path} or one of its partitions ({mounted}) is currently mounted."
                )


def align_sector(sector: int, alignment: int = ALIGNMENT_SECTORS) -> int:
    """Round up sector to alignment boundary."""
    remainder = sector % alignment
    return sector if remainder == 0 else sector + (alignment - remainder)


def calculate_swap_size(memory_bytes: int | None) -> int:
    """Calculate recommended swap partition size based on system RAM."""
    if memory_bytes is None or memory_bytes <= 0:
        return 2 * 1024**3  # Default 2 GiB

    four_gib = 4 * 1024**3
    eight_gib = 8 * 1024**3

    if memory_bytes <= four_gib:
        return 4 * 1024**3  # 4 GiB swap for <= 4 GiB RAM
    elif memory_bytes <= eight_gib:
        return 2 * 1024**3  # 2 GiB swap for 4-8 GiB RAM
    else:
        return 0  # Systems with > 8 GiB RAM can use zram or optional swapfile


def calculate_erase_disk_layout(
    disk_path: str,
    disk_size_bytes: int,
    memory_bytes: int | None = None,
    filesystem: FilesystemType = FilesystemType.EXT4,
    bootloader: BootloaderType = BootloaderType.SYSTEMD_BOOT,
    include_swap: bool = True,
    include_bios_boot: bool = True,
    active_mount_devices: set[str] | None = None,
) -> DiskLayoutPlan:
    """Calculate a clean GPT partition layout for full-disk erase installation.

    Calculates:
    - Partition 1: ESP (512 MiB FAT32), type c12a7328-f81f-11d2-ba4b-00a0c93ec93b, mount /boot
    - Partition 2 (optional): BIOS boot (1 MiB), type 21686148-6449-6e6f-744e-656564454649
    - Partition 2/3 (optional): Swap, type 0657fd6d-a4ab-43c4-84e5-0933c84b4f4f
    - Partition 3/4: Root (ext4/btrfs), type 4f68bce3-e8cd-4db1-96e7-f311fe641777, mount /

    The BIOS boot partition lets the same disk boot on legacy-BIOS firmware
    through GRUB i386-pc while the ESP keeps UEFI boot working.
    """
    validate_target_disk(
        disk_path,
        disk_size_bytes,
        is_read_only=False,
        active_mount_devices=active_mount_devices,
    )

    total_sectors = disk_size_bytes // SECTOR_SIZE
    usable_end_sector = total_sectors - GPT_BACKUP_SECTORS - 1

    partitions: list[PartitionPlan] = []
    part_num = 1

    # Partition 1: ESP (512 MiB)
    esp_start = align_sector(GPT_HEADER_SECTORS, ALIGNMENT_SECTORS)
    esp_sectors = ESP_SIZE_BYTES // SECTOR_SIZE
    esp_end = esp_start + esp_sectors - 1
    partitions.append(
        PartitionPlan(
            number=part_num,
            name="MarkLinux-ESP",
            type_guid=GPT_TYPE_ESP,
            start_sector=esp_start,
            end_sector=esp_end,
            size_bytes=esp_sectors * SECTOR_SIZE,
            filesystem="vfat",
            mount_point="/boot",
            flags=["boot", "esp"],
        )
    )
    part_num += 1

    current_sector = align_sector(esp_end + 1, ALIGNMENT_SECTORS)

    # Optional BIOS boot partition (1 MiB) for GRUB's i386-pc target.
    if include_bios_boot:
        bios_sectors = BIOS_BOOT_SIZE_BYTES // SECTOR_SIZE
        bios_end = current_sector + bios_sectors - 1
        partitions.append(
            PartitionPlan(
                number=part_num,
                name="MarkLinux-BIOS",
                type_guid=GPT_TYPE_BIOS_BOOT,
                start_sector=current_sector,
                end_sector=bios_end,
                size_bytes=bios_sectors * SECTOR_SIZE,
                filesystem="bios-boot",
                mount_point="none",
                flags=["bios_grub"],
            )
        )
        part_num += 1
        current_sector = align_sector(bios_end + 1, ALIGNMENT_SECTORS)

    # Swap partition (optional)
    swap_size_bytes = calculate_swap_size(memory_bytes) if include_swap else 0
    if swap_size_bytes > 0:
        swap_sectors = swap_size_bytes // SECTOR_SIZE
        swap_end = current_sector + swap_sectors - 1
        partitions.append(
            PartitionPlan(
                number=part_num,
                name="MarkLinux-Swap",
                type_guid=GPT_TYPE_LINUX_SWAP,
                start_sector=current_sector,
                end_sector=swap_end,
                size_bytes=swap_sectors * SECTOR_SIZE,
                filesystem="swap",
                mount_point="none",
                flags=["swap"],
            )
        )
        part_num += 1
        current_sector = align_sector(swap_end + 1, ALIGNMENT_SECTORS)

    # Root Partition: Remaining usable disk space
    if current_sector >= usable_end_sector:
        raise ValueError("Insufficient disk space to allocate root partition.")

    root_end = usable_end_sector
    root_sectors = root_end - current_sector + 1
    root_bytes = root_sectors * SECTOR_SIZE

    if root_bytes < 10 * 1024**3:  # Root must have at least 10 GiB
        raise ValueError(
            f"Calculated root partition ({root_bytes / 1024**3:.1f} GiB) is smaller than the 10 GiB minimum."
        )

    partitions.append(
        PartitionPlan(
            number=part_num,
            name="MarkLinux-Root",
            type_guid=GPT_TYPE_LINUX_ROOT_X86_64,
            start_sector=current_sector,
            end_sector=root_end,
            size_bytes=root_bytes,
            filesystem=filesystem.value,
            mount_point="/",
            flags=[],
        )
    )

    allocated_bytes = sum(p.size_bytes for p in partitions)
    unallocated_bytes = disk_size_bytes - allocated_bytes

    return DiskLayoutPlan(
        device_path=disk_path,
        disk_size_bytes=disk_size_bytes,
        partition_table="gpt",
        partitions=partitions,
        filesystem=filesystem,
        bootloader=bootloader,
        swap_enabled=swap_size_bytes > 0,
        swap_size_bytes=swap_size_bytes,
        unallocated_bytes=unallocated_bytes,
    )


def _label_indicates_data(label: str, partlabel: str) -> bool:
    """Return True if a filesystem or GPT partition label suggests a user data volume."""
    generic_gpt_names = {
        "basic data partition",
        "microsoft basic data",
        "linux filesystem",
        "linux root (x86-64)",
    }
    for raw in (label, partlabel):
        cleaned = (raw or "").strip().lower()
        if not cleaned or cleaned in generic_gpt_names:
            continue
        if any(kw in cleaned for kw in _DATA_LABEL_KEYWORDS):
            return True
    return False


_PROTECTED_ROLES = frozenset({
    "windows",
    "msr",
    "windows_recovery",
    "efi",
    "encrypted",
    "lvm",
    "raid",
    "zfs",
    "macos",
})

_PROTECTED_SPECIAL_FS: dict[str, tuple[str, str]] = {
    "crypto_luks": ("encrypted", "Encrypted LUKS container — protected"),
    "lvm2_member": ("lvm", "LVM physical volume — protected"),
    "linux_raid_member": ("raid", "Software RAID member — protected"),
    "zfs_member": ("zfs", "ZFS pool member — protected"),
    "refs": ("windows", "Windows ReFS partition — protected"),
    "hfsplus": ("macos", "macOS HFS+ partition — protected"),
    "apfs": ("macos", "macOS APFS partition — protected"),
}


def classify_partition_role(
    fstype: str,
    parttype: str,
    partlabel: str = "",
    label: str = "",
) -> tuple[str, bool, str]:
    """Classify a partition's OS/data role and protection status.

    Returns ``(os_role, is_protected, protection_reason)``.
    """
    fs = (fstype or "").strip().lower()
    pt = (parttype or "").strip().lower()

    if pt == GPT_TYPE_ESP:
        return (
            "efi",
            True,
            "EFI System Partition — preserved, never formatted by default",
        )
    if pt == GPT_TYPE_MSR:
        return ("msr", True, "Microsoft Reserved Partition — protected system partition")
    if pt == GPT_TYPE_WIN_RECOVERY:
        return ("windows_recovery", True, "Windows Recovery Partition — protected system partition")
    if pt in {
        "5808c8aa-7e8f-42e0-85d2-e1e90434cfb3",  # Microsoft LDM metadata
        "af9b60a0-1431-4f62-bc68-3311714a69ad",  # Microsoft LDM data
        "e75caf8f-f680-4cee-afa3-b001e56efc2d",  # Microsoft Storage Spaces
    }:
        return (
            "windows",
            True,
            "Windows LDM / Storage Spaces partition — protected",
        )
    if fs in {"ntfs", "ntfs3", "bitlocker"}:
        return (
            "windows",
            True,
            "NTFS/BitLocker partition — protected, never formatted automatically",
        )
    if fs in _PROTECTED_SPECIAL_FS:
        role, reason = _PROTECTED_SPECIAL_FS[fs]
        return (role, True, reason)
    if fs in {"exfat", "vfat", "fat32", "fat16"}:
        return ("data", False, "")
    if fs in {"ext4", "btrfs", "xfs", "f2fs"} and _label_indicates_data(label, partlabel):
        return ("data", False, "")
    if fs in {"ext4", "btrfs", "xfs", "f2fs"} or pt in {
        GPT_TYPE_LINUX_ROOT_X86_64,
        GPT_TYPE_LINUX_FS,
    }:
        return ("linux", False, "")
    if fs == "swap" or pt == GPT_TYPE_LINUX_SWAP:
        return ("swap", False, "")
    if fs == "":
        return ("unformatted", False, "")
    return ("other", False, "")


def _infer_partition_contents(
    os_role: str,
    fstype: str,
) -> tuple[bool, str]:
    """Return ``(contains_existing_data, existing_os_hint)`` for a classified partition."""
    fs = (fstype or "").strip().lower()
    if os_role == "efi":
        return (True, "EFI Boot Files")
    if os_role == "msr":
        return (True, "Windows")
    if os_role == "windows_recovery":
        return (True, "Windows Recovery")
    if os_role == "windows":
        return (True, "Windows")
    if os_role == "encrypted":
        return (True, "Encrypted LUKS Container")
    if os_role == "lvm":
        return (True, "LVM Physical Volume")
    if os_role == "raid":
        return (True, "Software RAID Member")
    if os_role == "zfs":
        return (True, "ZFS Pool Member")
    if os_role == "macos":
        return (True, "macOS Partition")
    if os_role == "data":
        return (True, "Existing Data Partition")
    if os_role == "linux":
        return (bool(fs), "Existing Linux / Data Partition" if fs else "")
    if os_role in {"swap", "unformatted"}:
        return (False, "")
    return (bool(fs), "Existing Data Partition" if fs else "")


def compute_free_regions(
    disk_path: str,
    disk_size_bytes: int,
    partitions: list[PartitionInfo],
    pttype: str = "gpt",
) -> list[FreeSpaceRegion]:
    """Compute 1 MiB-aligned unallocated GPT regions on a disk.

    Raises ``ValueError`` if existing partitions have invalid or overlapping
    sector ranges.
    """
    if disk_size_bytes <= 0:
        return []

    total_sectors = disk_size_bytes // SECTOR_SIZE
    located_parts = [p for p in partitions if p.start_sector > 0 or p.end_sector > 0]

    for part in located_parts:
        if part.start_sector < 0 or part.end_sector < part.start_sector:
            raise ValueError(
                f"Invalid sector range on {disk_path}: {part.path} "
                f"({part.start_sector}..{part.end_sector})"
            )
        if total_sectors > 0 and part.end_sector >= total_sectors:
            raise ValueError(
                f"Partition {part.path} end sector ({part.end_sector}) exceeds "
                f"disk sector count ({total_sectors}) on {disk_path}"
            )

    sorted_parts = sorted(located_parts, key=lambda p: (p.start_sector, p.end_sector))
    for prev, curr in zip(sorted_parts, sorted_parts[1:]):
        if curr.start_sector <= prev.end_sector:
            raise ValueError(
                f"Overlapping partitions detected on {disk_path}: "
                f"{prev.path} ({prev.start_sector}..{prev.end_sector}) overlaps "
                f"{curr.path} ({curr.start_sector}..{curr.end_sector})"
            )

    if (pttype or "").strip().lower() != "gpt":
        return []

    usable_start = align_sector(GPT_HEADER_SECTORS, ALIGNMENT_SECTORS)
    usable_end = total_sectors - GPT_BACKUP_SECTORS - 1
    if usable_end < usable_start:
        return []

    min_gap_bytes = ALIGNMENT_SECTORS * SECTOR_SIZE  # 1 MiB minimum reported gap
    regions: list[FreeSpaceRegion] = []
    cursor = usable_start

    for part in sorted_parts:
        gap_start = align_sector(cursor, ALIGNMENT_SECTORS)
        gap_end = min(part.start_sector - 1, usable_end)
        if gap_end >= gap_start:
            size_bytes = (gap_end - gap_start + 1) * SECTOR_SIZE
            if size_bytes >= min_gap_bytes:
                regions.append(
                    FreeSpaceRegion(
                        disk_path=disk_path,
                        start_sector=gap_start,
                        end_sector=gap_end,
                        size_bytes=size_bytes,
                        usable_for_install=size_bytes >= MINIMUM_DISK_BYTES,
                    )
                )
        cursor = max(cursor, part.end_sector + 1)

    tail_start = align_sector(cursor, ALIGNMENT_SECTORS)
    if usable_end >= tail_start:
        size_bytes = (usable_end - tail_start + 1) * SECTOR_SIZE
        if size_bytes >= min_gap_bytes:
            regions.append(
                FreeSpaceRegion(
                    disk_path=disk_path,
                    start_sector=tail_start,
                    end_sector=usable_end,
                    size_bytes=size_bytes,
                    usable_for_install=size_bytes >= MINIMUM_DISK_BYTES,
                )
            )

    return regions


def _parse_bool_flag(value: Any) -> bool:
    if isinstance(value, bool):
        return value
    if isinstance(value, (int, float)):
        return bool(value)
    if isinstance(value, str):
        return value.strip().lower() in {"1", "true", "yes"}
    return False


def _parse_optional_int(value: Any) -> int | None:
    """Parse an optional non-negative integer field (e.g. lsblk FSUSED/FSAVAIL)."""
    if value is None or isinstance(value, bool):
        return None
    if isinstance(value, int):
        return value if value >= 0 else None
    if isinstance(value, str):
        cleaned = value.strip()
        if not cleaned:
            return None
        try:
            parsed = int(cleaned)
        except ValueError:
            return None
        return parsed if parsed >= 0 else None
    return None


def _extract_mountpoints(entry: dict[str, Any]) -> list[str]:
    raw_list = entry.get("mountpoints")
    result: list[str] = []
    if isinstance(raw_list, list):
        for item in raw_list:
            if isinstance(item, str) and item.strip():
                result.append(item.strip())
    elif isinstance(entry.get("mountpoint"), str) and entry["mountpoint"].strip():
        result.append(entry["mountpoint"].strip())
    return result


def _collect_nested_children_info(
    entry: dict[str, Any],
    flat_nested_by_parent: dict[str, list[dict[str, Any]]] | None = None,
    _depth: int = 0,
) -> tuple[list[str], bool]:
    """Recursively collect mountpoints from nested children (crypt/lvm/dm/raid).

    Returns ``(nested_mountpoints, has_active_children)``.
    """
    if _depth > 8:
        return [], False
    nested_mounts: list[str] = []
    direct_children: list[dict[str, Any]] = [
        c for c in (entry.get("children") or []) if isinstance(c, dict)
    ]
    if flat_nested_by_parent:
        entry_path = (entry.get("path") or "").strip()
        entry_kname = (entry.get("kname") or "").strip()
        seen_ids = {id(c) for c in direct_children}
        for key in (entry_path, f"/dev/{entry_kname}" if entry_kname else "", entry_kname):
            if key and key in flat_nested_by_parent:
                for fc in flat_nested_by_parent[key]:
                    if id(fc) not in seen_ids:
                        seen_ids.add(id(fc))
                        direct_children.append(fc)

    has_active_children = len(direct_children) > 0
    for sub in direct_children:
        for mp in _extract_mountpoints(sub):
            if mp not in nested_mounts:
                nested_mounts.append(mp)
        deeper_mounts, deeper_active = _collect_nested_children_info(
            sub, flat_nested_by_parent=flat_nested_by_parent, _depth=_depth + 1
        )
        if deeper_active:
            has_active_children = True
        for mp in deeper_mounts:
            if mp not in nested_mounts:
                nested_mounts.append(mp)
    return nested_mounts, has_active_children


def _detect_block_holders(kname: str) -> list[str]:
    """Inspect /sys/class/block/<kname>/holders for active dm/LVM/LUKS/MD holders."""
    cleaned = (kname or "").strip().removeprefix("/dev/")
    if not cleaned or "/" in cleaned:
        return []
    holders_dir = Path("/sys/class/block") / cleaned / "holders"
    try:
        if not holders_dir.is_dir():
            return []
        return sorted(entry.name for entry in holders_dir.iterdir() if entry.name)
    except OSError:
        return []


def _is_on_live_medium(topology: StorageTopology, path: str) -> bool:
    """Return True if path matches or belongs to ANY detected live-medium disk."""
    candidates: list[str] = list(topology.live_medium_disks)
    if topology.live_medium_disk and topology.live_medium_disk not in candidates:
        candidates.append(topology.live_medium_disk)
    return any(
        is_device_or_partition_of(live_disk, path)
        for live_disk in candidates
        if live_disk
    )


def parse_lsblk_topology(
    lsblk_data: dict[str, Any],
    sector_ranges: dict[str, tuple[int, int]] | None = None,
    firmware_mode: str = "uefi",
    live_medium_disk: str = "",
    esp_windows_probe: Callable[[PartitionInfo], bool] | None = None,
    live_medium_disks: Sequence[str] | None = None,
    holders_probe: Callable[[str], list[str]] | None = None,
) -> StorageTopology:
    """Parse ``lsblk --json`` output into a structured :class:`StorageTopology`.

    This function is pure and deterministic: it does not invoke subprocesses
    or touch block devices directly.
    """
    raw_blockdevices = lsblk_data.get("blockdevices", []) if isinstance(lsblk_data, dict) else []
    blockdevices = raw_blockdevices if isinstance(raw_blockdevices, list) else []
    # Support both tree-mode lsblk JSON (nested `children`) and flat-mode lsblk JSON
    # (top-level `type == "part"` entries linked by `pkname` or partition path prefix).
    flat_children_by_disk: dict[str, list[dict[str, Any]]] = {}
    flat_nested_by_parent: dict[str, list[dict[str, Any]]] = {}
    for entry in blockdevices:
        if not isinstance(entry, dict):
            continue
        entry_type = (entry.get("type") or "").strip().lower()
        if entry_type == "part":
            part_path = entry.get("path") or (f"/dev/{entry['kname']}" if entry.get("kname") else "")
            pkname = (entry.get("pkname") or "").strip()
            if pkname:
                parent_key = pkname if pkname.startswith("/dev/") else f"/dev/{pkname}"
            elif part_path and is_partition_path(part_path):
                parent_key = parent_disk_for_partition(part_path)
            else:
                continue
            flat_children_by_disk.setdefault(parent_key, []).append(entry)
        elif entry_type not in {"disk", "loop", "rom", ""}:
            pkname = (entry.get("pkname") or "").strip()
            if pkname:
                parent_key = pkname if pkname.startswith("/dev/") else f"/dev/{pkname}"
                flat_nested_by_parent.setdefault(parent_key, []).append(entry)

    resolved_live_disks: list[str] = []
    if live_medium_disk and live_medium_disk.strip():
        resolved_live_disks.append(live_medium_disk.strip())
    for ld in live_medium_disks or ():
        if isinstance(ld, str) and ld.strip() and ld.strip() not in resolved_live_disks:
            resolved_live_disks.append(ld.strip())

    disks: list[DiskInfo] = []
    efi_partitions: list[PartitionInfo] = []
    windows_boot: WindowsBootInfo | None = None
    windows_detected = False

    for dev in blockdevices:
        if not isinstance(dev, dict):
            continue
        dev_type = (dev.get("type") or "").strip().lower()
        disk_path = dev.get("path") or (f"/dev/{dev['kname']}" if dev.get("kname") else "")
        if not disk_path:
            continue
        if dev_type == "loop":
            # Skip unpartitioned squashfs/archiso loop mounts unless partitioned
            if (
                not dev.get("pttype")
                and not dev.get("children")
                and disk_path not in flat_children_by_disk
            ):
                continue
        elif dev_type != "disk":
            continue

        disk_size_bytes = _parse_optional_int(dev.get("size")) or 0
        model = (dev.get("model") or "").strip()
        pttype = (dev.get("pttype") or "").strip().lower()
        is_read_only = _parse_bool_flag(dev.get("ro"))
        disk_mounts = _extract_mountpoints(dev)

        raw_children = list(dev.get("children") or [])
        if not raw_children and disk_path in flat_children_by_disk:
            raw_children = flat_children_by_disk[disk_path]
        is_live = any(
            is_device_or_partition_of(ld, disk_path) for ld in resolved_live_disks
        )
        if any(m.startswith("/run/archiso/") for m in disk_mounts):
            is_live = True
            if disk_path not in resolved_live_disks:
                resolved_live_disks.append(disk_path)

        partitions: list[PartitionInfo] = []
        for idx, child in enumerate(raw_children, start=1):
            if not isinstance(child, dict):
                continue
            if (child.get("type") or "part").strip().lower() != "part":
                continue
            part_path = child.get("path") or (
                f"/dev/{child['kname']}" if child.get("kname") else ""
            )
            if not part_path:
                continue

            part_size_bytes = _parse_optional_int(child.get("size")) or 0
            part_num = (
                partition_number_from_path(part_path)
                if is_partition_path(part_path)
                else idx
            )
            parent = (
                parent_disk_for_partition(part_path)
                if is_partition_path(part_path)
                else disk_path
            )

            if sector_ranges and part_path in sector_ranges:
                start_sector, end_sector = sector_ranges[part_path]
            elif child.get("start") is not None:
                parsed_start = _parse_optional_int(child.get("start"))
                if parsed_start is not None:
                    start_sector = parsed_start
                    sectors = part_size_bytes // SECTOR_SIZE
                    end_sector = start_sector + sectors - 1 if sectors > 0 else start_sector
                else:
                    start_sector = 0
                    end_sector = 0
            else:
                start_sector = 0
                end_sector = 0

            fstype = (child.get("fstype") or "").strip()
            parttype = (child.get("parttype") or "").strip().lower()
            partuuid = (child.get("partuuid") or "").strip()
            uuid = (child.get("uuid") or "").strip()
            label = (child.get("label") or "").strip()
            partlabel = (child.get("partlabel") or "").strip()
            mountpoints = _extract_mountpoints(child)
            nested_mounts, has_active_children = _collect_nested_children_info(
                child, flat_nested_by_parent=flat_nested_by_parent
            )
            for mp in nested_mounts:
                if mp not in mountpoints:
                    mountpoints.append(mp)
            is_mounted = len(mountpoints) > 0

            if any(m.startswith("/run/archiso/") for m in mountpoints):
                is_live = True
                if disk_path not in resolved_live_disks:
                    resolved_live_disks.append(disk_path)

            os_role, is_protected, protection_reason = classify_partition_role(
                fstype=fstype,
                parttype=parttype,
                partlabel=partlabel,
                label=label,
            )

            if has_active_children and not is_protected:
                is_protected = True
                protection_reason = "Active nested volume (LUKS/LVM/RAID/DM) — protected"

            if holders_probe is not None:
                kname = (child.get("kname") or part_path.removeprefix("/dev/")).strip()
                holders = holders_probe(kname) if kname else []
                if holders:
                    is_mounted = True
                    is_protected = True
                    holder_note = f"Active device-mapper/storage holder ({', '.join(holders)}) — protected"
                    protection_reason = (
                        f"{protection_reason}; {holder_note}"
                        if protection_reason
                        else holder_note
                    )

            contains_existing_data, existing_os_hint = _infer_partition_contents(
                os_role=os_role,
                fstype=fstype,
            )
            fsused_bytes = _parse_optional_int(child.get("fsused"))
            fsavail_bytes = _parse_optional_int(child.get("fsavail"))

            part_info = PartitionInfo(
                path=part_path,
                parent_disk=parent,
                part_number=part_num,
                start_sector=start_sector,
                end_sector=end_sector,
                size_bytes=part_size_bytes,
                fstype=fstype,
                parttype=parttype,
                partuuid=partuuid,
                uuid=uuid,
                label=label,
                partlabel=partlabel,
                mountpoints=mountpoints,
                is_mounted=is_mounted,
                os_role=os_role,
                is_protected=is_protected,
                protection_reason=protection_reason,
                has_windows_boot_manager=_parse_bool_flag(
                    child.get("has_windows_boot_manager", False)
                ),
                fsused_bytes=fsused_bytes,
                fsavail_bytes=fsavail_bytes,
                contains_existing_data=contains_existing_data,
                existing_os_hint=existing_os_hint,
            )
            partitions.append(part_info)

        if not is_live:
            for part_info in partitions:
                if (
                    not is_read_only
                    and part_info.os_role == "efi"
                    and part_info.fstype.lower() == "vfat"
                    and bool(part_info.uuid.strip())
                ):
                    if esp_windows_probe is not None:
                        part_info.has_windows_boot_manager = bool(
                            esp_windows_probe(part_info)
                        )
                    efi_partitions.append(part_info)
                    if part_info.has_windows_boot_manager and windows_boot is None:
                        windows_boot = WindowsBootInfo(
                            esp_path=part_info.path,
                            esp_disk=disk_path,
                            esp_uuid=part_info.uuid,
                        )
                        windows_detected = True
                if part_info.os_role in {"windows", "msr", "windows_recovery"}:
                    windows_detected = True

        free_regions = compute_free_regions(
            disk_path=disk_path,
            disk_size_bytes=disk_size_bytes,
            partitions=partitions,
            pttype=pttype,
        )

        disks.append(
            DiskInfo(
                path=disk_path,
                size_bytes=disk_size_bytes,
                model=model,
                pttype=pttype,
                is_read_only=is_read_only,
                is_live_medium=is_live,
                partitions=partitions,
                free_regions=free_regions,
            )
        )

    return StorageTopology(
        firmware_mode=(firmware_mode or "bios").strip().lower(),
        live_medium_disk=resolved_live_disks[0] if resolved_live_disks else "",
        disks=disks,
        windows_detected=windows_detected,
        windows_boot=windows_boot,
        efi_partitions=efi_partitions,
        shrink_guidance=DEFAULT_SHRINK_GUIDANCE,
        live_medium_disks=tuple(resolved_live_disks),
    )


def _resolve_block_to_disks(source: str, _depth: int = 0) -> list[str]:
    """Resolve a block device path (partition, dm/Ventoy mapper, loop) to whole disks."""
    if not source or _depth > 4:
        return []
    try:
        real = os.path.realpath(source)
    except OSError:
        return []
    if is_partition_path(real):
        return [parent_disk_for_partition(real)]
    if is_whole_disk_path(real):
        return [real]
    name = os.path.basename(real)
    if name.startswith("dm-") or real.startswith("/dev/mapper/"):
        slaves_dir = Path("/sys/class/block") / name / "slaves"
        disks: list[str] = []
        try:
            for slave in sorted(slaves_dir.iterdir()):
                disks.extend(_resolve_block_to_disks(f"/dev/{slave.name}", _depth + 1))
        except OSError:
            return []
        return disks
    return []


def detect_live_medium_disks() -> list[str]:
    """Detect every whole disk backing the live medium without trusting a single mount path.

    Sources (all consulted, because ``copytoram`` unmounts /run/archiso/bootmnt and
    Ventoy exposes the ISO through a device-mapper node):
    - mounts at /run/archiso/bootmnt and any iso9660/udf mount in /proc/self/mountinfo
    - ``archisodevice=`` on /proc/cmdline
    - ``archisosearchuuid=`` / ``archisosearchlabel=`` resolved with blkid
    """
    sources: list[str] = []
    try:
        for line in Path("/proc/self/mountinfo").read_text(encoding="utf-8").splitlines():
            head, sep, tail = line.partition(" - ")
            if not sep:
                continue
            head_fields = head.split()
            tail_fields = tail.split()
            if len(head_fields) < 5 or len(tail_fields) < 2:
                continue
            mountpoint = head_fields[4]
            if (
                mountpoint.startswith("/run/archiso/bootmnt")
                or tail_fields[0] in ("iso9660", "udf")
            ) and tail_fields[1].startswith("/dev/"):
                sources.append(tail_fields[1])
    except OSError:
        pass
    try:
        cmdline = Path("/proc/cmdline").read_text(encoding="utf-8").split()
    except OSError:
        cmdline = []
    for token in cmdline:
        key, _, value = token.partition("=")
        if key == "archisodevice" and value.startswith("/dev/"):
            sources.append(value)
        elif key in ("archisosearchuuid", "archisosearchlabel") and value:
            flag = "UUID" if key == "archisosearchuuid" else "LABEL"
            try:
                proc = subprocess.run(
                    ["blkid", "-t", f"{flag}={value}", "-o", "device"],
                    capture_output=True, text=True, check=False,
                )
            except OSError:
                continue
            sources.extend(line.strip() for line in proc.stdout.splitlines() if line.strip().startswith("/dev/"))
    disks: list[str] = []
    for source in sources:
        for disk in _resolve_block_to_disks(source):
            if disk not in disks:
                disks.append(disk)
    return disks


def _detect_live_medium_disk() -> str:
    """Return the first detected live-medium whole disk, or "" when none is found."""
    disks = detect_live_medium_disks()
    return disks[0] if disks else ""


def inspect_live_storage_topology(
    esp_windows_probe: Callable[[PartitionInfo], bool] | None = None,
) -> StorageTopology:
    """Inspect live storage topology read-only via ``lsblk`` and sysfs."""
    firmware_mode = "uefi" if Path("/sys/firmware/efi").is_dir() else "bios"
    live_medium_disks = detect_live_medium_disks()
    live_medium_disk = live_medium_disks[0] if live_medium_disks else ""

    proc = subprocess.run(
        [
            "lsblk",
            "--json",
            "--bytes",
            "--output",
            (
                "NAME,PATH,PKNAME,KNAME,TYPE,SIZE,MODEL,RO,PTTYPE,FSTYPE,"
                "PARTTYPE,PARTUUID,UUID,LABEL,PARTLABEL,MOUNTPOINTS,START,"
                "FSUSED,FSAVAIL"
            ),
        ],
        capture_output=True,
        text=True,
        check=True,
    )
    lsblk_data = json.loads(proc.stdout)
    return parse_lsblk_topology(
        lsblk_data=lsblk_data,
        firmware_mode=firmware_mode,
        live_medium_disk=live_medium_disk,
        live_medium_disks=live_medium_disks,
        esp_windows_probe=esp_windows_probe,
        holders_probe=_detect_block_holders,
    )


def verify_storage_fingerprint(
    expected: StorageFingerprint,
    live_topology: StorageTopology,
) -> None:
    """Verify that live storage still matches the pre-validated fingerprint.

    Raises ``RuntimeError`` on ANY device, geometry, UUID, PARTUUID, mount,
    or protection drift between planning and execution.
    """
    disk_map = {d.path: d for d in live_topology.disks}
    part_map: dict[str, tuple[DiskInfo, PartitionInfo]] = {
        p.path: (d, p) for d in live_topology.disks for p in d.partitions
    }

    target_disk = disk_map.get(expected.disk_path)
    if target_disk is None:
        raise RuntimeError(
            f"Storage fingerprint mismatch: Device disappeared — target disk {expected.disk_path} is no longer present."
        )
    if target_disk.is_live_medium or _is_on_live_medium(live_topology, target_disk.path):
        raise RuntimeError(
            f"Storage fingerprint mismatch: target disk {target_disk.path} is now flagged as live medium."
        )
    if target_disk.is_read_only:
        raise RuntimeError(
            f"Storage fingerprint mismatch: target disk {target_disk.path} is now read-only."
        )
    if target_disk.size_bytes != expected.disk_size_bytes:
        raise RuntimeError(
            f"Storage fingerprint mismatch on {target_disk.path}: disk size changed "
            f"({expected.disk_size_bytes} -> {target_disk.size_bytes})."
        )
    if target_disk.pttype.lower() != expected.pttype.lower():
        raise RuntimeError(
            f"Storage fingerprint mismatch on {target_disk.path}: partition table changed "
            f"({expected.pttype} -> {target_disk.pttype})."
        )

    # Verify EFI System Partition identity
    efi_entry = part_map.get(expected.efi_partition_path)
    if efi_entry is None:
        raise RuntimeError(
            f"Storage fingerprint mismatch: Device disappeared — EFI partition {expected.efi_partition_path} disappeared."
        )
    efi_disk, efi_part = efi_entry
    if efi_disk.is_live_medium or _is_on_live_medium(live_topology, efi_part.path):
        raise RuntimeError(
            f"Storage fingerprint mismatch: EFI partition {efi_part.path} is on live medium."
        )
    if efi_disk.is_read_only:
        raise RuntimeError(
            f"Storage fingerprint mismatch: EFI partition {efi_part.path} resides on a read-only disk."
        )
    if efi_part.parttype.lower() != GPT_TYPE_ESP or efi_part.fstype.lower() != "vfat":
        raise RuntimeError(
            f"Storage fingerprint mismatch: {efi_part.path} is no longer a valid FAT32 ESP."
        )
    if not (efi_part.uuid or "").strip() or efi_part.uuid != expected.efi_uuid:
        raise RuntimeError(
            f"Storage fingerprint mismatch on {efi_part.path}: EFI UUID changed "
            f"({expected.efi_uuid} -> {efi_part.uuid})."
        )
    if (efi_part.partuuid or "").lower() != (expected.efi_partuuid or "").lower():
        raise RuntimeError(
            f"Storage fingerprint mismatch on {efi_part.path}: EFI PARTUUID changed "
            f"({expected.efi_partuuid} -> {efi_part.partuuid})."
        )

    # Verify target partition (existing) OR planned free space (alongside)
    disk_parts = {p.path: p for p in target_disk.partitions}
    if expected.expect_target_exists:
        live_part = disk_parts.get(expected.target_partition_path)
        if live_part is None:
            raise RuntimeError(
                f"Storage fingerprint mismatch: Device disappeared — target partition "
                f"{expected.target_partition_path} is no longer present on {target_disk.path}."
            )
        if (live_part.partuuid or "").lower() != (expected.target_partuuid or "").lower():
            raise RuntimeError(
                f"Storage fingerprint mismatch on {live_part.path}: PARTUUID changed "
                f"({expected.target_partuuid} -> {live_part.partuuid})."
            )
        if (
            live_part.start_sector != expected.target_start_sector
            or live_part.end_sector != expected.target_end_sector
            or live_part.size_bytes != expected.target_size_bytes
        ):
            raise RuntimeError(
                f"Storage fingerprint mismatch on {live_part.path}: geometry changed "
                f"({expected.target_start_sector}..{expected.target_end_sector}/{expected.target_size_bytes} -> "
                f"{live_part.start_sector}..{live_part.end_sector}/{live_part.size_bytes})."
            )
        if live_part.is_protected or live_part.os_role in _PROTECTED_ROLES:
            raise RuntimeError(
                f"Storage fingerprint mismatch: {live_part.path} is now classified as protected ({live_part.os_role})."
            )
        if live_part.is_mounted or live_part.mountpoints:
            raise RuntimeError(
                f"Storage fingerprint mismatch: target partition {live_part.path} is now mounted."
            )
    else:
        if expected.target_partition_path in disk_parts:
            raise RuntimeError(
                f"Storage fingerprint mismatch: planned partition path {expected.target_partition_path} "
                f"already exists on {target_disk.path}."
            )
        try:
            live_free = compute_free_regions(
                disk_path=target_disk.path,
                disk_size_bytes=target_disk.size_bytes,
                partitions=target_disk.partitions,
                pttype=target_disk.pttype,
            )
        except ValueError as exc:
            raise RuntimeError(f"Storage fingerprint mismatch: {exc}") from exc

        fits_free = any(
            r.start_sector <= expected.target_start_sector
            and expected.target_end_sector <= r.end_sector
            for r in live_free
        )
        if not fits_free:
            raise RuntimeError(
                f"Storage fingerprint mismatch: planned free region "
                f"{expected.target_start_sector}..{expected.target_end_sector} on {target_disk.path} "
                f"is no longer unallocated."
            )

    all_live_parts = {p.path: p for d in live_topology.disks for p in d.partitions}
    for role_label, p_path, p_uuid, p_start, p_end, p_size in (
        (
            "home",
            expected.home_partition_path,
            expected.home_partuuid,
            expected.home_start_sector,
            expected.home_end_sector,
            expected.home_size_bytes,
        ),
        (
            "swap",
            expected.swap_partition_path,
            expected.swap_partuuid,
            expected.swap_start_sector,
            expected.swap_end_sector,
            expected.swap_size_bytes,
        ),
    ):
        if not p_path:
            continue
        live_aux = all_live_parts.get(p_path)
        if live_aux is None:
            raise RuntimeError(
                f"Storage fingerprint mismatch: Device disappeared — {role_label} partition {p_path} disappeared."
            )
        if (live_aux.partuuid or "").lower() != (p_uuid or "").lower():
            raise RuntimeError(
                f"Storage fingerprint mismatch on {role_label} {p_path}: PARTUUID changed "
                f"({p_uuid} -> {live_aux.partuuid})."
            )
        if (
            live_aux.start_sector != p_start
            or live_aux.end_sector != p_end
            or live_aux.size_bytes != p_size
        ):
            raise RuntimeError(
                f"Storage fingerprint mismatch on {role_label} {p_path}: geometry changed."
            )
        if live_aux.is_protected or live_aux.os_role in _PROTECTED_ROLES:
            raise RuntimeError(
                f"Storage fingerprint mismatch: {role_label} partition {p_path} is now protected ({live_aux.os_role})."
            )
        if live_aux.is_mounted or live_aux.mountpoints:
            raise RuntimeError(
                f"Storage fingerprint mismatch: {role_label} partition {p_path} is now mounted."
            )


def _validate_non_root_partition(
    label: str,
    part_path: str,
    part_map: dict[str, tuple[DiskInfo, PartitionInfo]],
    topology: StorageTopology,
    forbidden_paths: set[str],
    *,
    format_home: bool = False,
) -> tuple[DiskInfo, PartitionInfo]:
    if is_whole_disk_path(part_path):
        raise ValueError(f"{label} target must be a partition path, not a whole disk: {part_path}")
    if not is_partition_path(part_path):
        raise ValueError(f"Invalid {label} partition path: {part_path}")
    if part_path in forbidden_paths:
        raise ValueError(f"{label} partition {part_path} collides with another selected partition.")
    if part_path not in part_map:
        raise ValueError(f"{label} partition {part_path} not found in storage topology.")

    disk, part = part_map[part_path]
    if disk.is_live_medium or _is_on_live_medium(topology, part_path):
        raise ValueError(f"Refusing to use {label} partition on live medium: {part_path}")
    if disk.is_read_only:
        raise ValueError(f"Disk {disk.path} containing {label} partition {part_path} is read-only.")
    if disk.pttype.lower() != "gpt":
        raise ValueError(
            f"Disk {disk.path} containing {label} partition {part_path} is not GPT ({disk.pttype or 'unknown'})."
        )
    if part.is_protected or part.os_role in _PROTECTED_ROLES:
        raise ValueError(
            f"Refusing to use protected {label} partition {part.path} ({part.os_role}): "
            f"{part.protection_reason or 'protected system/OS partition'}"
        )
    if part.is_mounted or part.mountpoints:
        raise ValueError(
            f"Refusing to use mounted {label} partition {part.path} "
            f"(mounted at {', '.join(part.mountpoints) or 'active'})."
        )
    if label == "home" and not format_home:
        home_fs = (part.fstype or "").strip().lower()
        if not home_fs or home_fs == "swap" or part.os_role in {"unformatted", "swap"}:
            raise ValueError(
                f"Refusing to preserve unformatted or swap partition {part.path} as /home "
                f"with format_home=False (fstype={part.fstype or 'none'}, role={part.os_role})."
            )
    if label == "swap" and not (
        part.os_role == "swap"
        or (part.fstype or "").strip().lower() == "swap"
        or (part.parttype or "").strip().lower() == GPT_TYPE_LINUX_SWAP
    ):
        raise ValueError(
            f"Refusing to use {part.path} as swap: partition is not a Linux swap partition "
            f"(role={part.os_role}, fstype={part.fstype or 'none'})."
        )
    return disk, part


def validate_partition_install_plan(
    topology: StorageTopology,
    mode: InstallMode,
    disk_path: str | None = None,
    root_partition: str | None = None,
    efi_partition: str | None = None,
    home_partition: str | None = None,
    format_home: bool = False,
    swap_partition: str | None = None,
    filesystem: FilesystemType = FilesystemType.EXT4,
    include_swap: bool = False,
    memory_bytes: int | None = None,
    free_start_sector: int | None = None,
) -> PartitionInstallPlan:
    """Validate and construct a fail-closed :class:`PartitionInstallPlan`.

    Enforces UEFI firmware, GPT partition table, live-medium exclusion,
    non-overlapping geometry, FAT32 ESP preservation (never formatted),
    protected OS/system partition safeguards, unmounted targets, and
    20 GiB minimum size. Works identically for Linux-only OS/Data
    partition separation and optional multi-OS setups.
    """
    if mode not in {
        InstallMode.UNALLOCATED,
        InstallMode.ALONGSIDE,
        InstallMode.EXISTING_PARTITION,
        InstallMode.MANUAL,
    }:
        raise ValueError(
            f"Unsupported partition-based install mode: {mode.value}. "
            "Use calculate_erase_disk_layout() for erase_disk."
        )

    if (topology.firmware_mode or "").strip().lower() != "uefi":
        raise ValueError(
            "Partition-based UEFI installation requires UEFI firmware mode; "
            f"detected '{topology.firmware_mode}'."
        )

    disk_map: dict[str, DiskInfo] = {d.path: d for d in topology.disks}
    part_map: dict[str, tuple[DiskInfo, PartitionInfo]] = {
        p.path: (d, p) for d in topology.disks for p in d.partitions
    }

    # Resolve and validate FAT32 GPT EFI System Partition (never formatted by default)
    valid_esps: list[PartitionInfo] = []
    for d in topology.disks:
        if d.is_live_medium or _is_on_live_medium(topology, d.path):
            continue
        if d.is_read_only:
            continue
        if d.pttype.lower() != "gpt":
            continue
        for p in d.partitions:
            if (
                p.parttype.lower() == GPT_TYPE_ESP
                and p.fstype.lower() == "vfat"
                and bool((p.uuid or "").strip())
            ):
                valid_esps.append(p)

    if efi_partition is not None:
        if is_whole_disk_path(efi_partition) or not is_partition_path(efi_partition):
            raise ValueError(
                f"EFI target must be a partition path, not a whole disk or invalid path: {efi_partition}"
            )
        if efi_partition not in part_map:
            raise ValueError(f"Specified EFI partition {efi_partition} not found in storage topology.")
        efi_disk, efi_part = part_map[efi_partition]
        if efi_disk.is_live_medium or _is_on_live_medium(topology, efi_partition):
            raise ValueError(f"Refusing to use EFI partition on live medium: {efi_partition}")
        if efi_disk.is_read_only:
            raise ValueError(
                f"Refusing to use EFI partition {efi_partition}: parent disk {efi_disk.path} is read-only."
            )
        if efi_disk.pttype.lower() != "gpt":
            raise ValueError(
                f"EFI partition {efi_partition} resides on a non-GPT disk ({efi_disk.pttype or 'unknown'})."
            )
        if efi_part.parttype.lower() != GPT_TYPE_ESP:
            raise ValueError(
                f"Partition {efi_partition} is not a GPT EFI System Partition (type '{efi_part.parttype}')."
            )
        if efi_part.fstype.lower() != "vfat":
            raise ValueError(
                f"EFI System Partition {efi_partition} must be formatted as FAT32 (vfat), got '{efi_part.fstype}'."
            )
        if not (efi_part.uuid or "").strip():
            raise ValueError(
                f"EFI System Partition {efi_partition} has an empty filesystem UUID and cannot be safely mounted."
            )
    else:
        if len(valid_esps) == 0:
            raise ValueError(
                "No valid FAT32 EFI System Partition found on any non-live GPT disk."
            )
        if len(valid_esps) > 1:
            esp_paths = ", ".join(p.path for p in valid_esps)
            raise ValueError(
                f"Multiple EFI System Partitions detected ({esp_paths}); "
                "specify --efi-partition explicitly."
            )
        efi_part = valid_esps[0]
        efi_disk, _ = part_map[efi_part.path]

    destructive_summary: list[str] = []
    modified_partitions: list[dict[str, Any]] = []
    new_root_start_sector: int | None = None
    new_root_end_sector: int | None = None
    new_swap_start_sector: int | None = None
    new_swap_end_sector: int | None = None
    resolved_swap_path: str | None = swap_partition
    resolved_home_path: str | None = home_partition
    home_part_info: PartitionInfo | None = None
    home_disk_info: DiskInfo | None = None
    swap_part_info: PartitionInfo | None = None
    swap_disk_info: DiskInfo | None = None

    if mode in {InstallMode.UNALLOCATED, InstallMode.ALONGSIDE}:
        if root_partition is not None:
            raise ValueError(
                f"{mode.value} mode allocates new partitions from unallocated free space; "
                "do not pass root_partition (use existing_partition or manual mode instead)."
            )
        if disk_path is None:
            non_live_gpt = [
                d
                for d in topology.disks
                if not d.is_live_medium
                and not _is_on_live_medium(topology, d.path)
                and d.pttype.lower() == "gpt"
            ]
            if len(non_live_gpt) == 1:
                disk_path = non_live_gpt[0].path
            else:
                raise ValueError(f"Target disk_path must be specified for {mode.value} mode.")

        if is_partition_path(disk_path) or not is_whole_disk_path(disk_path):
            raise ValueError(
                f"{mode.value} mode requires a whole disk path, not a partition: {disk_path}"
            )
        if disk_path not in disk_map:
            raise ValueError(f"Target disk {disk_path} not found in storage topology.")

        target_disk = disk_map[disk_path]
        if target_disk.is_live_medium or _is_on_live_medium(topology, target_disk.path):
            raise ValueError(f"Refusing to install onto live medium disk: {target_disk.path}")
        if target_disk.is_read_only:
            raise ValueError(f"Target disk {target_disk.path} is read-only.")
        if target_disk.pttype.lower() != "gpt":
            raise ValueError(
                f"Target disk {target_disk.path} uses '{target_disk.pttype or 'unknown'}' partition table; "
                "GPT partition table is required for partition-based UEFI installation."
            )

        free_regions = compute_free_regions(
            disk_path=target_disk.path,
            disk_size_bytes=target_disk.size_bytes,
            partitions=target_disk.partitions,
            pttype=target_disk.pttype,
        )
        usable_regions = [r for r in free_regions if r.usable_for_install]
        if not usable_regions:
            raise ValueError(
                f"No contiguous unallocated space >= 20 GiB found on {target_disk.path}. "
                f"{topology.shrink_guidance}"
            )

        if free_start_sector is not None:
            aligned_req = align_sector(free_start_sector, ALIGNMENT_SECTORS)
            chosen_region = None
            for region in usable_regions:
                if region.start_sector <= aligned_req <= region.end_sector:
                    rem_bytes = (region.end_sector - aligned_req + 1) * SECTOR_SIZE
                    if rem_bytes >= MINIMUM_DISK_BYTES:
                        chosen_region = region
                        break
            if chosen_region is None:
                raise ValueError(
                    f"Requested free_start_sector ({free_start_sector}) does not fall inside "
                    f"an unallocated region with >= 20 GiB on {target_disk.path}."
                )
            region_start = aligned_req
            region_end = chosen_region.end_sector
        else:
            chosen_region = max(usable_regions, key=lambda r: r.size_bytes)
            region_start = align_sector(chosen_region.start_sector, ALIGNMENT_SECTORS)
            region_end = chosen_region.end_sector

        region_bytes = (region_end - region_start + 1) * SECTOR_SIZE
        next_part_num = max((p.part_number for p in target_disk.partitions), default=0) + 1

        swap_bytes = calculate_swap_size(memory_bytes) if include_swap else 0
        if (
            swap_partition is None
            and swap_bytes > 0
            and region_bytes >= 24 * 1024**3
            and (region_bytes - swap_bytes) >= MINIMUM_DISK_BYTES
        ):
            swap_sectors = swap_bytes // SECTOR_SIZE
            new_swap_start_sector = region_start
            new_swap_end_sector = new_swap_start_sector + swap_sectors - 1
            new_root_start_sector = align_sector(new_swap_end_sector + 1, ALIGNMENT_SECTORS)
            new_root_end_sector = region_end
            resolved_swap_path = _partition_path_for_disk(target_disk.path, next_part_num)
            root_partition_path = _partition_path_for_disk(target_disk.path, next_part_num + 1)
        else:
            new_root_start_sector = region_start
            new_root_end_sector = region_end
            root_partition_path = _partition_path_for_disk(target_disk.path, next_part_num)

        if swap_partition is not None:
            swap_disk_info, swap_part_info = _validate_non_root_partition(
                label="swap",
                part_path=swap_partition,
                part_map=part_map,
                topology=topology,
                forbidden_paths={efi_part.path, root_partition_path},
            )

        if home_partition is not None:
            home_disk_info, home_part_info = _validate_non_root_partition(
                label="home",
                part_path=home_partition,
                part_map=part_map,
                topology=topology,
                forbidden_paths={
                    efi_part.path,
                    root_partition_path,
                    *(({resolved_swap_path} if resolved_swap_path else set())),
                },
                format_home=format_home,
            )

        root_size_bytes = (new_root_end_sector - new_root_start_sector + 1) * SECTOR_SIZE
        fingerprint = StorageFingerprint(
            disk_path=target_disk.path,
            disk_size_bytes=target_disk.size_bytes,
            pttype=target_disk.pttype,
            target_partition_path=root_partition_path,
            target_partuuid="",
            target_start_sector=new_root_start_sector,
            target_end_sector=new_root_end_sector,
            target_size_bytes=root_size_bytes,
            efi_partition_path=efi_part.path,
            efi_uuid=efi_part.uuid,
            efi_partuuid=efi_part.partuuid,
            expect_target_exists=False,
            home_partition_path=home_part_info.path if home_part_info else "",
            home_partuuid=home_part_info.partuuid if home_part_info else "",
            home_start_sector=home_part_info.start_sector if home_part_info else 0,
            home_end_sector=home_part_info.end_sector if home_part_info else 0,
            home_size_bytes=home_part_info.size_bytes if home_part_info else 0,
            swap_partition_path=swap_part_info.path if swap_part_info else "",
            swap_partuuid=swap_part_info.partuuid if swap_part_info else "",
            swap_start_sector=swap_part_info.start_sector if swap_part_info else 0,
            swap_end_sector=swap_part_info.end_sector if swap_part_info else 0,
            swap_size_bytes=swap_part_info.size_bytes if swap_part_info else 0,
        )

        if new_swap_start_sector is not None and new_swap_end_sector is not None:
            new_swap_size_bytes = (new_swap_end_sector - new_swap_start_sector + 1) * SECTOR_SIZE
            swap_gib = new_swap_size_bytes / (1024**3)
            destructive_summary.append(
                f"CREATE and FORMAT new swap partition {resolved_swap_path} "
                f"({swap_gib:.1f} GiB, sectors {new_swap_start_sector}..{new_swap_end_sector}) on {target_disk.path}"
            )
            modified_partitions.append(
                {
                    "path": resolved_swap_path,
                    "disk_path": target_disk.path,
                    "action": "CREATE & FORMAT",
                    "mount_point": "swap",
                    "existing_fstype": "",
                    "new_fstype": "swap",
                    "size_bytes": new_swap_size_bytes,
                    "will_format": True,
                }
            )
        destructive_summary.append(
            f"CREATE and FORMAT new {filesystem.value} root partition {root_partition_path} "
            f"({root_size_bytes / 1024**3:.1f} GiB, sectors {new_root_start_sector}..{new_root_end_sector}) "
            f"at / on {target_disk.path}"
        )
        modified_partitions.append(
            {
                "path": root_partition_path,
                "disk_path": target_disk.path,
                "action": "CREATE & FORMAT",
                "mount_point": "/",
                "existing_fstype": "",
                "new_fstype": filesystem.value,
                "size_bytes": root_size_bytes,
                "will_format": True,
            }
        )
    else:
        # Mode A (EXISTING_PARTITION) and Mode B (MANUAL)
        if not root_partition:
            raise ValueError(f"{mode.value} mode requires root_partition to be specified.")
        if is_whole_disk_path(root_partition):
            raise ValueError(
                f"{mode.value} mode requires a partition path for root, not a whole disk: {root_partition}"
            )
        if not is_partition_path(root_partition):
            raise ValueError(f"Invalid root partition path: {root_partition}")
        if root_partition not in part_map:
            raise ValueError(f"Root partition {root_partition} not found in storage topology.")

        target_disk, root_part = part_map[root_partition]
        if disk_path is not None:
            if not is_whole_disk_path(disk_path):
                raise ValueError(f"Invalid disk_path (must be whole disk): {disk_path}")
            if disk_path != target_disk.path:
                raise ValueError(
                    f"Root partition {root_partition} belongs to {target_disk.path}, not {disk_path}."
                )

        if target_disk.is_live_medium or _is_on_live_medium(topology, root_part.path):
            raise ValueError(f"Refusing to install onto live medium partition: {root_part.path}")
        if target_disk.is_read_only:
            raise ValueError(f"Target disk {target_disk.path} is read-only.")
        if target_disk.pttype.lower() != "gpt":
            raise ValueError(
                f"Target disk {target_disk.path} uses '{target_disk.pttype or 'unknown'}' partition table; "
                "GPT partition table is required for partition-based UEFI installation."
            )

        # Validate target disk partition layout integrity (catches overlaps)
        compute_free_regions(
            disk_path=target_disk.path,
            disk_size_bytes=target_disk.size_bytes,
            partitions=target_disk.partitions,
            pttype=target_disk.pttype,
        )

        if root_part.path == efi_part.path:
            raise ValueError(
                f"Root partition {root_part.path} cannot be the same as EFI System Partition {efi_part.path}."
            )
        if root_part.is_protected or root_part.os_role in _PROTECTED_ROLES:
            raise ValueError(
                f"Refusing to format protected partition {root_part.path} ({root_part.os_role}): "
                f"{root_part.protection_reason or 'protected system/OS partition'}"
            )
        if root_part.is_mounted or root_part.mountpoints:
            raise ValueError(
                f"Refusing to format mounted partition {root_part.path} "
                f"(mounted at {', '.join(root_part.mountpoints) or 'active'})."
            )
        if root_part.size_bytes < MINIMUM_DISK_BYTES:
            raise ValueError(
                f"Root partition {root_part.path} ({root_part.size_bytes / 1024**3:.1f} GiB) "
                "is smaller than the required 20 GiB minimum."
            )

        forbidden = {root_part.path, efi_part.path}
        if home_partition is not None:
            home_disk_info, home_part_info = _validate_non_root_partition(
                label="home",
                part_path=home_partition,
                part_map=part_map,
                topology=topology,
                forbidden_paths=forbidden,
                format_home=format_home,
            )
            forbidden.add(home_partition)

        if swap_partition is not None:
            swap_disk_info, swap_part_info = _validate_non_root_partition(
                label="swap",
                part_path=swap_partition,
                part_map=part_map,
                topology=topology,
                forbidden_paths=forbidden,
            )

        root_partition_path = root_part.path
        fingerprint = StorageFingerprint(
            disk_path=target_disk.path,
            disk_size_bytes=target_disk.size_bytes,
            pttype=target_disk.pttype,
            target_partition_path=root_part.path,
            target_partuuid=root_part.partuuid,
            target_start_sector=root_part.start_sector,
            target_end_sector=root_part.end_sector,
            target_size_bytes=root_part.size_bytes,
            efi_partition_path=efi_part.path,
            efi_uuid=efi_part.uuid,
            efi_partuuid=efi_part.partuuid,
            expect_target_exists=True,
            home_partition_path=home_part_info.path if home_part_info else "",
            home_partuuid=home_part_info.partuuid if home_part_info else "",
            home_start_sector=home_part_info.start_sector if home_part_info else 0,
            home_end_sector=home_part_info.end_sector if home_part_info else 0,
            home_size_bytes=home_part_info.size_bytes if home_part_info else 0,
            swap_partition_path=swap_part_info.path if swap_part_info else "",
            swap_partuuid=swap_part_info.partuuid if swap_part_info else "",
            swap_start_sector=swap_part_info.start_sector if swap_part_info else 0,
            swap_end_sector=swap_part_info.end_sector if swap_part_info else 0,
            swap_size_bytes=swap_part_info.size_bytes if swap_part_info else 0,
        )

        destructive_summary.append(
            f"FORMAT existing partition {root_part.path} ({root_part.size_bytes / 1024**3:.1f} GiB) "
            f"as {filesystem.value} for /"
        )
        modified_partitions.append(
            {
                "path": root_part.path,
                "disk_path": target_disk.path,
                "action": "FORMAT",
                "mount_point": "/",
                "existing_fstype": root_part.fstype,
                "new_fstype": filesystem.value,
                "size_bytes": root_part.size_bytes,
                "will_format": True,
            }
        )

    if resolved_home_path is not None and home_part_info is not None and home_disk_info is not None:
        if format_home:
            destructive_summary.append(
                f"FORMAT partition {resolved_home_path} as {filesystem.value} for /home"
            )
            modified_partitions.append(
                {
                    "path": home_part_info.path,
                    "disk_path": home_disk_info.path,
                    "action": "FORMAT",
                    "mount_point": "/home",
                    "existing_fstype": home_part_info.fstype,
                    "new_fstype": filesystem.value,
                    "size_bytes": home_part_info.size_bytes,
                    "will_format": True,
                }
            )
        else:
            destructive_summary.append(
                f"MOUNT existing partition {resolved_home_path} at /home (PRESERVED — not formatted)"
            )
            modified_partitions.append(
                {
                    "path": home_part_info.path,
                    "disk_path": home_disk_info.path,
                    "action": "MOUNT (PRESERVED)",
                    "mount_point": "/home",
                    "existing_fstype": home_part_info.fstype,
                    "new_fstype": home_part_info.fstype,
                    "size_bytes": home_part_info.size_bytes,
                    "will_format": False,
                }
            )

    if (
        resolved_swap_path is not None
        and new_swap_start_sector is None
        and swap_part_info is not None
        and swap_disk_info is not None
    ):
        destructive_summary.append(f"USE existing swap partition {resolved_swap_path}")
        modified_partitions.append(
            {
                "path": swap_part_info.path,
                "disk_path": swap_disk_info.path,
                "action": "REUSE (PRESERVED)",
                "mount_point": "swap",
                "existing_fstype": swap_part_info.fstype,
                "new_fstype": "swap",
                "size_bytes": swap_part_info.size_bytes,
                "will_format": False,
            }
        )

    destructive_summary.append(
        f"REUSE existing EFI System Partition {efi_part.path} at /boot/efi "
        "(PRESERVED — NEVER formatted)"
    )
    modified_partitions.append(
        {
            "path": efi_part.path,
            "disk_path": efi_disk.path,
            "action": "REUSE (PRESERVED)",
            "mount_point": "/boot/efi",
            "existing_fstype": efi_part.fstype,
            "new_fstype": efi_part.fstype,
            "size_bytes": efi_part.size_bytes,
            "will_format": False,
        }
    )

    touched_paths = {entry["path"] for entry in modified_partitions}
    untouched_partitions: list[dict[str, Any]] = []
    for d in topology.disks:
        if d.is_live_medium or _is_on_live_medium(topology, d.path):
            continue
        for p in d.partitions:
            if p.path not in touched_paths:
                untouched_partitions.append(
                    {
                        "path": p.path,
                        "disk_path": d.path,
                        "os_role": p.os_role,
                        "fstype": p.fstype,
                        "label": p.label or p.partlabel,
                        "size_bytes": p.size_bytes,
                        "status": "UNTOUCHED",
                    }
                )

    if topology.windows_detected or topology.windows_boot is not None:
        destructive_summary.append(
            "PRESERVE Windows NTFS/BitLocker, MSR, WinRE partitions and Windows Boot Manager untouched"
        )
    if untouched_partitions:
        destructive_summary.append(
            f"PRESERVE {len(untouched_partitions)} untouched partition(s) without modification"
        )

    return PartitionInstallPlan(
        mode=mode,
        disk_path=target_disk.path,
        filesystem=filesystem,
        root_partition_path=root_partition_path,
        format_root=True,
        efi_partition_path=efi_part.path,
        efi_uuid=efi_part.uuid,
        efi_mount_point="/boot/efi",
        format_efi=False,
        home_partition_path=resolved_home_path,
        format_home=bool(format_home and resolved_home_path is not None),
        swap_partition_path=resolved_swap_path,
        new_root_start_sector=new_root_start_sector,
        new_root_end_sector=new_root_end_sector,
        new_swap_start_sector=new_swap_start_sector,
        new_swap_end_sector=new_swap_end_sector,
        windows_boot=topology.windows_boot,
        fingerprint=fingerprint,
        destructive_summary=destructive_summary,
        modified_partitions=modified_partitions,
        untouched_partitions=untouched_partitions,
    )


# Backward-compatible alias for earlier callers/tests.
validate_dualboot_plan = validate_partition_install_plan
