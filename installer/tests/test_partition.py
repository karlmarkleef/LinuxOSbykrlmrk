from __future__ import annotations

import copy
import json
import pathlib
import sys
import unittest
from typing import Any

ROOT = pathlib.Path(__file__).resolve().parents[2]
CORE = ROOT / "installer/core"
sys.path.insert(0, str(CORE))

from partition import (  # noqa: E402
    ALIGNMENT_SECTORS,
    BootloaderType,
    DEFAULT_SHRINK_GUIDANCE,
    DiskInfo,
    DualBootPlan,
    FilesystemType,
    FreeSpaceRegion,
    GPT_TYPE_BIOS_BOOT,
    GPT_TYPE_ESP,
    GPT_TYPE_LINUX_FS,
    GPT_TYPE_LINUX_ROOT_X86_64,
    GPT_TYPE_LINUX_SWAP,
    GPT_TYPE_MS_BASIC_DATA,
    GPT_TYPE_MSR,
    GPT_TYPE_WIN_RECOVERY,
    InstallMode,
    MINIMUM_DISK_BYTES,
    PART_DEVICE_PATTERN,
    PartitionInfo,
    PartitionInstallPlan,
    SECTOR_SIZE,
    StorageFingerprint,
    StorageTopology,
    WindowsBootInfo,
    align_sector,
    calculate_erase_disk_layout,
    calculate_swap_size,
    classify_partition_role,
    compute_free_regions,
    is_partition_path,
    is_whole_disk_path,
    parent_disk_for_partition,
    parse_lsblk_topology,
    partition_number_from_path,
    validate_dualboot_plan,
    validate_partition_install_plan,
    validate_target_disk,
    verify_storage_fingerprint,
)

GIB = 1024**3
MIB = 1024**2


def _make_lsblk_part(
    path: str,
    start_sector: int,
    size_bytes: int,
    fstype: str = "",
    parttype: str = "",
    partuuid: str = "",
    uuid: str = "",
    label: str = "",
    partlabel: str = "",
    mountpoints: list[str | None] | None = None,
    has_windows_boot_manager: bool = False,
    fsused: int | str | None = None,
    fsavail: int | str | None = None,
) -> dict[str, Any]:
    return {
        "path": path,
        "kname": path.removeprefix("/dev/"),
        "type": "part",
        "start": start_sector,
        "size": size_bytes,
        "fstype": fstype or None,
        "parttype": parttype or None,
        "partuuid": partuuid or None,
        "uuid": uuid or None,
        "label": label or None,
        "partlabel": partlabel or None,
        "mountpoints": mountpoints if mountpoints is not None else [None],
        "has_windows_boot_manager": has_windows_boot_manager,
        "fsused": fsused,
        "fsavail": fsavail,
    }


def _make_lsblk_disk(
    path: str,
    size_bytes: int,
    pttype: str = "gpt",
    children: list[dict[str, Any]] | None = None,
    ro: bool = False,
    model: str = "VirtualDisk",
) -> dict[str, Any]:
    return {
        "path": path,
        "kname": path.removeprefix("/dev/"),
        "type": "disk",
        "size": size_bytes,
        "model": model,
        "ro": ro,
        "pttype": pttype or None,
        "mountpoints": [None],
        "children": children or [],
    }


def _topology_windows_plus_unallocated() -> dict[str, Any]:
    """Topology 1: Single 120 GiB GPT disk with Windows (ESP + MSR + NTFS + WinRE) + ~40 GiB unallocated."""
    esp_start = 2048
    esp_size = 512 * MIB
    msr_start = esp_start + esp_size // SECTOR_SIZE
    msr_size = 16 * MIB
    ntfs_start = msr_start + msr_size // SECTOR_SIZE
    ntfs_size = 70 * GIB
    winre_start = ntfs_start + ntfs_size // SECTOR_SIZE
    winre_size = 1 * GIB
    return {
        "blockdevices": [
            _make_lsblk_disk(
                "/dev/nvme0n1",
                120 * GIB,
                pttype="gpt",
                children=[
                    _make_lsblk_part(
                        "/dev/nvme0n1p1",
                        esp_start,
                        esp_size,
                        fstype="vfat",
                        parttype=GPT_TYPE_ESP,
                        partuuid="11111111-1111-1111-1111-111111111111",
                        uuid="ABCD-1234",
                        partlabel="EFI system partition",
                        has_windows_boot_manager=True,
                    ),
                    _make_lsblk_part(
                        "/dev/nvme0n1p2",
                        msr_start,
                        msr_size,
                        fstype="",
                        parttype=GPT_TYPE_MSR,
                        partuuid="22222222-2222-2222-2222-222222222222",
                        partlabel="Microsoft reserved partition",
                    ),
                    _make_lsblk_part(
                        "/dev/nvme0n1p3",
                        ntfs_start,
                        ntfs_size,
                        fstype="ntfs",
                        parttype=GPT_TYPE_MS_BASIC_DATA,
                        partuuid="33333333-3333-3333-3333-333333333333",
                        uuid="WIN-NTFS-001",
                        label="Windows",
                    ),
                    _make_lsblk_part(
                        "/dev/nvme0n1p4",
                        winre_start,
                        winre_size,
                        fstype="ntfs",
                        parttype=GPT_TYPE_WIN_RECOVERY,
                        partuuid="44444444-4444-4444-4444-444444444444",
                        label="Recovery",
                    ),
                ],
            )
        ]
    }


def _topology_windows_plus_existing_linux() -> dict[str, Any]:
    """Topology 2: Single 160 GiB GPT disk with Windows + existing ext4 root + ext4 home + swap."""
    data = _topology_windows_plus_unallocated()
    disk = data["blockdevices"][0]
    disk["size"] = 160 * GIB
    winre = disk["children"][-1]
    linux_root_start = align_sector(winre["start"] + winre["size"] // SECTOR_SIZE)
    linux_root_size = 40 * GIB
    linux_home_start = align_sector(linux_root_start + linux_root_size // SECTOR_SIZE)
    linux_home_size = 30 * GIB
    swap_start = align_sector(linux_home_start + linux_home_size // SECTOR_SIZE)
    swap_size = 4 * GIB
    disk["children"].extend(
        [
            _make_lsblk_part(
                "/dev/nvme0n1p5",
                linux_root_start,
                linux_root_size,
                fstype="ext4",
                parttype=GPT_TYPE_LINUX_ROOT_X86_64,
                partuuid="55555555-5555-5555-5555-555555555555",
                uuid="LINUX-ROOT-UUID",
                label="OldLinux",
            ),
            _make_lsblk_part(
                "/dev/nvme0n1p6",
                linux_home_start,
                linux_home_size,
                fstype="ext4",
                parttype=GPT_TYPE_LINUX_FS,
                partuuid="66666666-6666-6666-6666-666666666666",
                uuid="LINUX-HOME-UUID",
                label="Home",
            ),
            _make_lsblk_part(
                "/dev/nvme0n1p7",
                swap_start,
                swap_size,
                fstype="swap",
                parttype=GPT_TYPE_LINUX_SWAP,
                partuuid="77777777-7777-7777-7777-777777777777",
                uuid="LINUX-SWAP-UUID",
            ),
        ]
    )
    return data


def _topology_two_disks() -> dict[str, Any]:
    """Topology 3: Disk 1 has Windows + ESP; Disk 2 has existing Linux partition + free space."""
    data = _topology_windows_plus_unallocated()
    data["blockdevices"].append(
        _make_lsblk_disk(
            "/dev/sda",
            100 * GIB,
            pttype="gpt",
            children=[
                _make_lsblk_part(
                    "/dev/sda1",
                    2048,
                    40 * GIB,
                    fstype="btrfs",
                    parttype=GPT_TYPE_LINUX_FS,
                    partuuid="88888888-8888-8888-8888-888888888888",
                    uuid="DISK2-LINUX-UUID",
                ),
            ],
        )
    )
    return data


class PartitionPlanningTests(unittest.TestCase):
    def test_align_sector(self) -> None:
        self.assertEqual(align_sector(0), 0)
        self.assertEqual(align_sector(1), 2048)
        self.assertEqual(align_sector(2047), 2048)
        self.assertEqual(align_sector(2048), 2048)
        self.assertEqual(align_sector(2049), 4096)

    def test_validate_target_disk_accepts_valid_devices(self) -> None:
        for path in ("/dev/sda", "/dev/sdb", "/dev/vda", "/dev/nvme0n1", "/dev/mmcblk0"):
            with self.subTest(path=path):
                validate_target_disk(path, 50 * 1024**3)

    def test_validate_target_disk_rejects_partitions_and_invalid_names(self) -> None:
        for bad in ("/dev/sda1", "/dev/nvme0n1p1", "/dev/mapper/root", "sda", "/dev/../sdb"):
            with self.subTest(path=bad):
                with self.assertRaises(ValueError):
                    validate_target_disk(bad, 50 * 1024**3)

    def test_validate_target_disk_rejects_read_only_and_small_disks(self) -> None:
        with self.assertRaises(ValueError):
            validate_target_disk("/dev/sda", 50 * 1024**3, is_read_only=True)

        with self.assertRaises(ValueError):
            validate_target_disk("/dev/sda", 15 * 1024**3)  # < 20 GiB

    def test_validate_target_disk_rejects_mounted_devices(self) -> None:
        active = {"/dev/sda1", "/dev/sr0"}
        with self.assertRaises(ValueError):
            validate_target_disk("/dev/sda", 50 * 1024**3, active_mount_devices=active)

        # Unrelated disk passes
        validate_target_disk("/dev/sdb", 50 * 1024**3, active_mount_devices=active)

    def test_validate_target_disk_does_not_confuse_similarly_named_disk(self) -> None:
        validate_target_disk(
            "/dev/sda",
            50 * 1024**3,
            active_mount_devices={"/dev/sdaa1"},
        )

    def test_calculate_swap_size(self) -> None:
        # Low memory: <= 4 GiB -> 4 GiB swap
        self.assertEqual(calculate_swap_size(2 * 1024**3), 4 * 1024**3)
        self.assertEqual(calculate_swap_size(4 * 1024**3), 4 * 1024**3)
        # Moderate memory: 4-8 GiB -> 2 GiB swap
        self.assertEqual(calculate_swap_size(6 * 1024**3), 2 * 1024**3)
        self.assertEqual(calculate_swap_size(8 * 1024**3), 2 * 1024**3)
        # High memory: > 8 GiB -> 0 bytes
        self.assertEqual(calculate_swap_size(16 * 1024**3), 0)

    def test_calculate_erase_disk_layout_ext4_with_swap(self) -> None:
        disk_size = 100 * 1024**3  # 100 GiB
        memory = 4 * 1024**3  # 4 GiB RAM -> 4 GiB swap
        plan = calculate_erase_disk_layout(
            disk_path="/dev/sda",
            disk_size_bytes=disk_size,
            memory_bytes=memory,
            filesystem=FilesystemType.EXT4,
            bootloader=BootloaderType.SYSTEMD_BOOT,
            include_bios_boot=False,
        )
        self.assertEqual(plan.device_path, "/dev/sda")
        self.assertEqual(plan.partition_table, "gpt")
        self.assertEqual(plan.filesystem, FilesystemType.EXT4)
        self.assertEqual(len(plan.partitions), 3)

        # Partition 1: ESP
        esp = plan.partitions[0]
        self.assertEqual(esp.number, 1)
        self.assertEqual(esp.type_guid, GPT_TYPE_ESP)
        self.assertEqual(esp.filesystem, "vfat")
        self.assertEqual(esp.mount_point, "/boot")
        self.assertEqual(esp.size_bytes, 512 * 1024 * 1024)
        self.assertIn("esp", esp.flags)

        # Partition 2: Swap
        swap = plan.partitions[1]
        self.assertEqual(swap.number, 2)
        self.assertEqual(swap.type_guid, GPT_TYPE_LINUX_SWAP)
        self.assertEqual(swap.filesystem, "swap")
        self.assertEqual(swap.size_bytes, 4 * 1024**3)

        # Partition 3: Root
        root = plan.partitions[2]
        self.assertEqual(root.number, 3)
        self.assertEqual(root.type_guid, GPT_TYPE_LINUX_ROOT_X86_64)
        self.assertEqual(root.filesystem, "ext4")
        self.assertEqual(root.mount_point, "/")
        self.assertGreater(root.size_bytes, 90 * 1024**3)

        # Verify alignment
        for part in plan.partitions:
            self.assertEqual(part.start_sector % 2048, 0)

    def test_calculate_erase_disk_layout_btrfs_no_swap(self) -> None:
        disk_size = 64 * 1024**3
        plan = calculate_erase_disk_layout(
            disk_path="/dev/nvme0n1",
            disk_size_bytes=disk_size,
            memory_bytes=16 * 1024**3,  # > 8 GiB -> 0 swap
            filesystem=FilesystemType.BTRFS,
            bootloader=BootloaderType.GRUB,
            include_bios_boot=False,
        )
        self.assertEqual(plan.device_path, "/dev/nvme0n1")
        self.assertEqual(plan.filesystem, FilesystemType.BTRFS)
        self.assertEqual(plan.bootloader, BootloaderType.GRUB)
        self.assertEqual(len(plan.partitions), 2)  # ESP + Root

        esp = plan.partitions[0]
        self.assertEqual(esp.filesystem, "vfat")
        root = plan.partitions[1]
        self.assertEqual(root.filesystem, "btrfs")

        data = plan.to_dict()
        self.assertEqual(data["filesystem"], "btrfs")
        self.assertEqual(data["bootloader"], "grub")
        self.assertEqual(len(data["partitions"]), 2)

    def test_calculate_layout_can_include_bios_boot_partition(self) -> None:
        plan = calculate_erase_disk_layout(
            "/dev/vda",
            64 * 1024**3,
            memory_bytes=16 * 1024**3,
            bootloader=BootloaderType.GRUB,
            include_swap=False,
            include_bios_boot=True,
        )
        self.assertEqual(plan.partitions[1].type_guid, GPT_TYPE_BIOS_BOOT)
        self.assertEqual(plan.partitions[1].filesystem, "bios-boot")
        self.assertIn("bios_grub", plan.partitions[1].flags)


class DualBootDeviceAndRoleTests(unittest.TestCase):
    def test_install_mode_includes_existing_partition(self) -> None:
        self.assertEqual(InstallMode.ERASE_DISK.value, "erase_disk")
        self.assertEqual(InstallMode.UNALLOCATED.value, "unallocated")
        self.assertEqual(InstallMode.ALONGSIDE.value, "alongside")
        self.assertEqual(InstallMode.EXISTING_PARTITION.value, "existing_partition")
        self.assertEqual(InstallMode.MANUAL.value, "manual")

    def test_canonical_and_backward_compat_aliases(self) -> None:
        self.assertIs(DualBootPlan, PartitionInstallPlan)
        self.assertIs(validate_dualboot_plan, validate_partition_install_plan)
        self.assertNotIn("diskmgmt.msc", DEFAULT_SHRINK_GUIDANCE)
        self.assertNotIn("C:", DEFAULT_SHRINK_GUIDANCE)
        self.assertIn("20 GiB", DEFAULT_SHRINK_GUIDANCE)

    def test_device_classifiers_and_extractors(self) -> None:
        for disk in ("/dev/sda", "/dev/vdb", "/dev/xvda", "/dev/nvme0n1", "/dev/mmcblk0", "/dev/loop0"):
            with self.subTest(disk=disk):
                self.assertTrue(is_whole_disk_path(disk))
                self.assertFalse(is_partition_path(disk))

        cases = [
            ("/dev/sda1", "/dev/sda", 1),
            ("/dev/vda12", "/dev/vda", 12),
            ("/dev/xvdb3", "/dev/xvdb", 3),
            ("/dev/nvme0n1p5", "/dev/nvme0n1", 5),
            ("/dev/mmcblk0p2", "/dev/mmcblk0", 2),
            ("/dev/loop0p4", "/dev/loop0", 4),
        ]
        for part, expected_parent, expected_num in cases:
            with self.subTest(part=part):
                self.assertTrue(is_partition_path(part))
                self.assertIsNotNone(PART_DEVICE_PATTERN.fullmatch(part))
                self.assertFalse(is_whole_disk_path(part))
                self.assertEqual(parent_disk_for_partition(part), expected_parent)
                self.assertEqual(partition_number_from_path(part), expected_num)

        for bad in ("/dev/sda", "/dev/nvme0n1", "/dev/nvme0n11", "/dev/sd1", "sda1", "/dev/mapper/vg-root"):
            with self.subTest(bad=bad):
                self.assertFalse(is_partition_path(bad))
                with self.assertRaises(ValueError):
                    parent_disk_for_partition(bad)
                with self.assertRaises(ValueError):
                    partition_number_from_path(bad)

    def test_classify_partition_role(self) -> None:
        role, protected, reason = classify_partition_role("vfat", GPT_TYPE_ESP)
        self.assertEqual(role, "efi")
        self.assertTrue(protected)
        self.assertIn("EFI", reason)

        role, protected, _ = classify_partition_role("", GPT_TYPE_MSR)
        self.assertEqual(role, "msr")
        self.assertTrue(protected)

        role, protected, _ = classify_partition_role("ntfs", GPT_TYPE_WIN_RECOVERY)
        self.assertEqual(role, "windows_recovery")
        self.assertTrue(protected)

        for fs in ("ntfs", "ntfs3", "BitLocker"):
            role, protected, _ = classify_partition_role(fs, GPT_TYPE_MS_BASIC_DATA)
            self.assertEqual(role, "windows")
            self.assertTrue(protected)

        for ldm_guid in (
            "5808c8aa-7e8f-42e0-85d2-e1e90434cfb3",
            "af9b60a0-1431-4f62-bc68-3311714a69ad",
            "e75caf8f-f680-4cee-afa3-b001e56efc2d",
        ):
            role, protected, _ = classify_partition_role("", ldm_guid)
            self.assertEqual(role, "windows")
            self.assertTrue(protected)

        for fs in ("ext4", "btrfs", "xfs", "f2fs"):
            role, protected, reason = classify_partition_role(fs, GPT_TYPE_LINUX_FS)
            self.assertEqual(role, "linux")
            self.assertFalse(protected)
            self.assertEqual(reason, "")

        # Generic GPT partlabel must not misclassify an ordinary Linux partition as data
        role, protected, _ = classify_partition_role(
            "ext4", GPT_TYPE_LINUX_FS, partlabel="Basic data partition"
        )
        self.assertEqual(role, "linux")
        self.assertFalse(protected)

        # Data filesystems & data-labeled Linux filesystems
        for fs, lbl, plbl in (
            ("exfat", "", ""),
            ("vfat", "", ""),
            ("ext4", "Data", ""),
            ("btrfs", "", "Backup_2026"),
            ("xfs", "Media", ""),
            ("f2fs", "Games", ""),
            ("ext4", "SharedStorage", ""),
            ("ext4", "Archive", ""),
        ):
            with self.subTest(fs=fs, lbl=lbl, plbl=plbl):
                role, protected, reason = classify_partition_role(
                    fs, GPT_TYPE_MS_BASIC_DATA, partlabel=plbl, label=lbl
                )
                self.assertEqual(role, "data")
                self.assertFalse(protected)
                self.assertEqual(reason, "")

        role, protected, _ = classify_partition_role("swap", GPT_TYPE_LINUX_SWAP)
        self.assertEqual(role, "swap")
        self.assertFalse(protected)

        role, protected, _ = classify_partition_role("", GPT_TYPE_MS_BASIC_DATA)
        self.assertEqual(role, "unformatted")
        self.assertFalse(protected)

        role, protected, _ = classify_partition_role("udf", GPT_TYPE_MS_BASIC_DATA)
        self.assertEqual(role, "other")
        self.assertFalse(protected)


class DualBootTopologyTests(unittest.TestCase):
    # Topology 1: Single disk Windows + ESP + unallocated free space
    def test_topology_1_alongside_windows_unallocated_space(self) -> None:
        topo = parse_lsblk_topology(_topology_windows_plus_unallocated(), firmware_mode="uefi")
        self.assertTrue(topo.windows_detected)
        self.assertIsNotNone(topo.windows_boot)
        assert topo.windows_boot is not None
        self.assertEqual(topo.windows_boot.esp_path, "/dev/nvme0n1p1")
        self.assertEqual(topo.windows_boot.bootmgfw_relpath, "/EFI/Microsoft/Boot/bootmgfw.efi")
        self.assertEqual(len(topo.efi_partitions), 1)
        self.assertEqual(len(topo.disks[0].free_regions), 1)
        self.assertTrue(topo.disks[0].free_regions[0].usable_for_install)

        plan = validate_dualboot_plan(
            topology=topo,
            mode=InstallMode.ALONGSIDE,
            disk_path="/dev/nvme0n1",
            filesystem=FilesystemType.EXT4,
            include_swap=True,
            memory_bytes=4 * GIB,
        )
        self.assertEqual(plan.mode, InstallMode.ALONGSIDE)
        self.assertEqual(plan.disk_path, "/dev/nvme0n1")
        self.assertEqual(plan.efi_partition_path, "/dev/nvme0n1p1")
        self.assertEqual(plan.efi_mount_point, "/boot/efi")
        self.assertFalse(plan.format_efi)
        self.assertEqual(plan.swap_partition_path, "/dev/nvme0n1p5")
        self.assertEqual(plan.root_partition_path, "/dev/nvme0n1p6")
        self.assertIsNotNone(plan.new_swap_start_sector)
        self.assertIsNotNone(plan.new_root_start_sector)
        assert plan.new_root_start_sector is not None
        assert plan.new_swap_start_sector is not None
        self.assertEqual(plan.new_swap_start_sector % ALIGNMENT_SECTORS, 0)
        self.assertEqual(plan.new_root_start_sector % ALIGNMENT_SECTORS, 0)
        self.assertFalse(plan.fingerprint.expect_target_exists)
        verify_storage_fingerprint(plan.fingerprint, topo)

        # Ensure full JSON serialization works cleanly
        serialized = json.dumps({"topology": topo.to_dict(), "plan": plan.to_dict()})
        self.assertIn("nvme0n1p1", serialized)

    def test_topology_1_no_free_space_returns_windows_shrink_guidance(self) -> None:
        data = _topology_windows_plus_unallocated()
        # Expand NTFS so < 20 GiB remains unallocated
        data["blockdevices"][0]["children"][2]["size"] = 105 * GIB
        winre = data["blockdevices"][0]["children"][3]
        ntfs = data["blockdevices"][0]["children"][2]
        winre["start"] = ntfs["start"] + ntfs["size"] // SECTOR_SIZE
        topo = parse_lsblk_topology(data, firmware_mode="uefi")

        with self.assertRaises(ValueError) as ctx:
            validate_dualboot_plan(
                topology=topo,
                mode=InstallMode.ALONGSIDE,
                disk_path="/dev/nvme0n1",
            )
        self.assertIn("does not automatically shrink", str(ctx.exception))
        self.assertIn("20 GiB", str(ctx.exception))
        self.assertNotIn("diskmgmt.msc", str(ctx.exception))

    # Topology 2: Single disk Windows + ESP + existing Linux partition
    def test_topology_2_existing_partition_and_manual_mode(self) -> None:
        topo = parse_lsblk_topology(_topology_windows_plus_existing_linux(), firmware_mode="uefi")

        plan_existing = validate_dualboot_plan(
            topology=topo,
            mode=InstallMode.EXISTING_PARTITION,
            root_partition="/dev/nvme0n1p5",
            filesystem=FilesystemType.BTRFS,
        )
        self.assertEqual(plan_existing.mode, InstallMode.EXISTING_PARTITION)
        self.assertEqual(plan_existing.root_partition_path, "/dev/nvme0n1p5")
        self.assertTrue(plan_existing.format_root)
        self.assertEqual(plan_existing.efi_partition_path, "/dev/nvme0n1p1")
        self.assertFalse(plan_existing.format_efi)
        self.assertIsNone(plan_existing.new_root_start_sector)
        self.assertTrue(plan_existing.fingerprint.expect_target_exists)
        verify_storage_fingerprint(plan_existing.fingerprint, topo)

        plan_manual = validate_dualboot_plan(
            topology=topo,
            mode=InstallMode.MANUAL,
            root_partition="/dev/nvme0n1p5",
            efi_partition="/dev/nvme0n1p1",
            home_partition="/dev/nvme0n1p6",
            format_home=False,
            swap_partition="/dev/nvme0n1p7",
            filesystem=FilesystemType.EXT4,
        )
        self.assertEqual(plan_manual.home_partition_path, "/dev/nvme0n1p6")
        self.assertFalse(plan_manual.format_home)
        self.assertEqual(plan_manual.swap_partition_path, "/dev/nvme0n1p7")
        self.assertFalse(plan_manual.format_efi)
        verify_storage_fingerprint(plan_manual.fingerprint, topo)

    # Topology 3: Two disks — Windows on disk 1 + Linux on disk 2
    def test_topology_3_two_disks_reuses_disk1_esp_for_disk2_root(self) -> None:
        topo = parse_lsblk_topology(_topology_two_disks(), firmware_mode="uefi")

        # Existing partition on disk 2
        plan_p = validate_dualboot_plan(
            topology=topo,
            mode=InstallMode.EXISTING_PARTITION,
            root_partition="/dev/sda1",
        )
        self.assertEqual(plan_p.disk_path, "/dev/sda")
        self.assertEqual(plan_p.root_partition_path, "/dev/sda1")
        self.assertEqual(plan_p.efi_partition_path, "/dev/nvme0n1p1")
        self.assertFalse(plan_p.format_efi)
        self.assertIsNotNone(plan_p.windows_boot)
        verify_storage_fingerprint(plan_p.fingerprint, topo)

        # Alongside free space on disk 2
        plan_a = validate_dualboot_plan(
            topology=topo,
            mode=InstallMode.ALONGSIDE,
            disk_path="/dev/sda",
        )
        self.assertEqual(plan_a.disk_path, "/dev/sda")
        self.assertEqual(plan_a.root_partition_path, "/dev/sda2")
        self.assertEqual(plan_a.efi_partition_path, "/dev/nvme0n1p1")
        self.assertFalse(plan_a.format_efi)
        verify_storage_fingerprint(plan_a.fingerprint, topo)

    # Topology 4: No EFI System Partition
    def test_topology_4_no_efi_partition_rejected(self) -> None:
        data = _topology_windows_plus_existing_linux()
        # Remove ESP
        data["blockdevices"][0]["children"] = [
            c for c in data["blockdevices"][0]["children"] if c["path"] != "/dev/nvme0n1p1"
        ]
        topo = parse_lsblk_topology(data, firmware_mode="uefi")
        self.assertEqual(len(topo.efi_partitions), 0)

        with self.assertRaises(ValueError) as ctx:
            validate_dualboot_plan(
                topology=topo,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/nvme0n1p5",
            )
        self.assertIn("No valid FAT32 EFI System Partition", str(ctx.exception))

    # Topology 5: MBR (dos) disk and overlapping/invalid GPT partition layout
    def test_topology_5_mbr_disk_rejected(self) -> None:
        data = _topology_two_disks()
        data["blockdevices"][1]["pttype"] = "dos"
        topo = parse_lsblk_topology(data, firmware_mode="uefi")

        with self.assertRaises(ValueError) as ctx:
            validate_dualboot_plan(
                topology=topo,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/sda1",
            )
        self.assertIn("GPT partition table is required", str(ctx.exception))

    def test_topology_5_overlapping_partitions_rejected(self) -> None:
        data = _topology_windows_plus_existing_linux()
        # Overlap p6 into p5
        p5 = data["blockdevices"][0]["children"][4]
        p6 = data["blockdevices"][0]["children"][5]
        p6["start"] = p5["start"] + 1000

        with self.assertRaises(ValueError) as ctx:
            parse_lsblk_topology(data, firmware_mode="uefi")
        self.assertIn("Overlapping partitions", str(ctx.exception))

    # Topology 6: Multiple EFIs — ambiguous vs explicit
    def test_topology_6_multiple_efis_ambiguous_vs_explicit(self) -> None:
        data = _topology_two_disks()
        # Add a second ESP on disk 2
        disk2 = data["blockdevices"][1]
        disk2["children"].insert(
            0,
            _make_lsblk_part(
                "/dev/sda2",
                2048,
                512 * MIB,
                fstype="vfat",
                parttype=GPT_TYPE_ESP,
                partuuid="99999999-9999-9999-9999-999999999999",
                uuid="EF22-5678",
            ),
        )
        # Shift /dev/sda1 after /dev/sda2
        disk2["children"][1]["start"] = align_sector(2048 + (512 * MIB) // SECTOR_SIZE)
        topo = parse_lsblk_topology(data, firmware_mode="uefi")
        self.assertEqual(len(topo.efi_partitions), 2)

        # Ambiguous when efi_partition is omitted
        with self.assertRaises(ValueError) as ctx:
            validate_dualboot_plan(
                topology=topo,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/sda1",
            )
        self.assertIn("Multiple EFI System Partitions", str(ctx.exception))

        # Succeeds when efi_partition is explicitly chosen
        plan = validate_dualboot_plan(
            topology=topo,
            mode=InstallMode.EXISTING_PARTITION,
            root_partition="/dev/sda1",
            efi_partition="/dev/nvme0n1p1",
        )
        self.assertEqual(plan.efi_partition_path, "/dev/nvme0n1p1")
        self.assertFalse(plan.format_efi)

    # Topology 7: Mounted target partition
    def test_topology_7_mounted_target_partition_rejected(self) -> None:
        data = _topology_windows_plus_existing_linux()
        data["blockdevices"][0]["children"][4]["mountpoints"] = ["/mnt/existing"]
        topo = parse_lsblk_topology(data, firmware_mode="uefi")

        with self.assertRaises(ValueError) as ctx:
            validate_dualboot_plan(
                topology=topo,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/nvme0n1p5",
            )
        self.assertIn("mounted partition", str(ctx.exception))

    # Topology 8: Undersized target partition (< 20 GiB)
    def test_topology_8_undersized_target_partition_rejected(self) -> None:
        data = _topology_windows_plus_existing_linux()
        data["blockdevices"][0]["children"][4]["size"] = 12 * GIB
        topo = parse_lsblk_topology(data, firmware_mode="uefi")

        with self.assertRaises(ValueError) as ctx:
            validate_dualboot_plan(
                topology=topo,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/nvme0n1p5",
            )
        self.assertIn("20 GiB minimum", str(ctx.exception))

    # Topology 9: Fingerprint drift / identity change
    def test_topology_9_fingerprint_drift_raises_runtime_error(self) -> None:
        base_data = _topology_windows_plus_existing_linux()
        topo = parse_lsblk_topology(base_data, firmware_mode="uefi")
        plan = validate_dualboot_plan(
            topology=topo,
            mode=InstallMode.EXISTING_PARTITION,
            root_partition="/dev/nvme0n1p5",
        )
        # Matching topology passes
        verify_storage_fingerprint(plan.fingerprint, topo)

        # 1. Target PARTUUID drift
        mut = copy.deepcopy(base_data)
        mut["blockdevices"][0]["children"][4]["partuuid"] = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"
        with self.assertRaises(RuntimeError):
            verify_storage_fingerprint(plan.fingerprint, parse_lsblk_topology(mut))

        # 2. Target geometry/size drift
        mut = copy.deepcopy(base_data)
        mut["blockdevices"][0]["children"][4]["size"] = 35 * GIB
        with self.assertRaises(RuntimeError):
            verify_storage_fingerprint(plan.fingerprint, parse_lsblk_topology(mut))

        # 3. EFI UUID drift
        mut = copy.deepcopy(base_data)
        mut["blockdevices"][0]["children"][0]["uuid"] = "DEAD-BEEF"
        with self.assertRaises(RuntimeError):
            verify_storage_fingerprint(plan.fingerprint, parse_lsblk_topology(mut))

        # 4. Target became mounted
        mut = copy.deepcopy(base_data)
        mut["blockdevices"][0]["children"][4]["mountpoints"] = ["/media/root"]
        with self.assertRaises(RuntimeError):
            verify_storage_fingerprint(plan.fingerprint, parse_lsblk_topology(mut))

        # 5. Mode 1 ALONGSIDE free space consumed before execution
        alongside_data = _topology_windows_plus_unallocated()
        alongside_topo = parse_lsblk_topology(alongside_data, firmware_mode="uefi")
        alongside_plan = validate_dualboot_plan(
            topology=alongside_topo,
            mode=InstallMode.ALONGSIDE,
            disk_path="/dev/nvme0n1",
        )
        verify_storage_fingerprint(alongside_plan.fingerprint, alongside_topo)

        # Consume part of the free space with a new partition
        mut_a = copy.deepcopy(alongside_data)
        assert alongside_plan.new_root_start_sector is not None
        mut_a["blockdevices"][0]["children"].append(
            _make_lsblk_part(
                "/dev/nvme0n1p5",
                alongside_plan.new_root_start_sector,
                10 * GIB,
                fstype="ext4",
                parttype=GPT_TYPE_LINUX_FS,
            )
        )
        with self.assertRaises(RuntimeError):
            verify_storage_fingerprint(
                alongside_plan.fingerprint, parse_lsblk_topology(mut_a)
            )

    def test_protected_partitions_rejected_as_targets(self) -> None:
        topo = parse_lsblk_topology(_topology_windows_plus_existing_linux(), firmware_mode="uefi")

        # ESP, MSR, NTFS, WinRE must all be refused as root
        for protected_part in (
            "/dev/nvme0n1p1",  # ESP
            "/dev/nvme0n1p2",  # MSR
            "/dev/nvme0n1p3",  # Windows NTFS
            "/dev/nvme0n1p4",  # WinRE
        ):
            with self.subTest(part=protected_part):
                with self.assertRaises(ValueError):
                    validate_dualboot_plan(
                        topology=topo,
                        mode=InstallMode.EXISTING_PARTITION,
                        root_partition=protected_part,
                    )

        # NTFS must also be refused as /home
        with self.assertRaises(ValueError):
            validate_dualboot_plan(
                topology=topo,
                mode=InstallMode.MANUAL,
                root_partition="/dev/nvme0n1p5",
                home_partition="/dev/nvme0n1p3",
            )

    def test_disk_vs_partition_confusion_rejected(self) -> None:
        topo = parse_lsblk_topology(_topology_windows_plus_existing_linux(), firmware_mode="uefi")

        # Whole disk passed as root_partition
        with self.assertRaises(ValueError):
            validate_dualboot_plan(
                topology=topo,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/nvme0n1",
            )

        # Whole disk passed as efi_partition
        with self.assertRaises(ValueError):
            validate_dualboot_plan(
                topology=topo,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/nvme0n1p5",
                efi_partition="/dev/nvme0n1",
            )

        # Partition passed as disk_path in ALONGSIDE
        with self.assertRaises(ValueError):
            validate_dualboot_plan(
                topology=topo,
                mode=InstallMode.ALONGSIDE,
                disk_path="/dev/nvme0n1p5",
            )

    def test_bios_mode_and_live_medium_rejected(self) -> None:
        data = _topology_windows_plus_existing_linux()
        bios_topo = parse_lsblk_topology(data, firmware_mode="bios")
        with self.assertRaises(ValueError) as ctx:
            validate_dualboot_plan(
                topology=bios_topo,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/nvme0n1p5",
            )
        self.assertIn("UEFI", str(ctx.exception))

        # Live medium disk rejected
        live_topo = parse_lsblk_topology(
            data, firmware_mode="uefi", live_medium_disk="/dev/nvme0n1"
        )
        with self.assertRaises(ValueError):
            validate_dualboot_plan(
                topology=live_topo,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/nvme0n1p5",
            )


def _topology_linux_only_os_data() -> dict[str, Any]:
    """Single 200 GiB GPT disk: ESP + Data + OS target + Home + Swap + ~30 GiB unallocated (NO Windows)."""
    esp_start = 2048
    esp_size = 512 * MIB
    data_start = align_sector(esp_start + esp_size // SECTOR_SIZE)
    data_size = 80 * GIB
    os_start = align_sector(data_start + data_size // SECTOR_SIZE)
    os_size = 45 * GIB
    home_start = align_sector(os_start + os_size // SECTOR_SIZE)
    home_size = 35 * GIB
    swap_start = align_sector(home_start + home_size // SECTOR_SIZE)
    swap_size = 4 * GIB
    return {
        "blockdevices": [
            _make_lsblk_disk(
                "/dev/nvme0n1",
                200 * GIB,
                pttype="gpt",
                children=[
                    _make_lsblk_part(
                        "/dev/nvme0n1p1",
                        esp_start,
                        esp_size,
                        fstype="vfat",
                        parttype=GPT_TYPE_ESP,
                        partuuid="aaaa1111-1111-1111-1111-111111111111",
                        uuid="EF00-1111",
                        partlabel="EFI",
                        fsused=48 * MIB,
                        fsavail=460 * MIB,
                    ),
                    _make_lsblk_part(
                        "/dev/nvme0n1p2",
                        data_start,
                        data_size,
                        fstype="ext4",
                        parttype=GPT_TYPE_LINUX_FS,
                        partuuid="aaaa2222-2222-2222-2222-222222222222",
                        uuid="DATA-UUID-001",
                        label="Data",
                        fsused=42 * GIB,
                        fsavail=36 * GIB,
                    ),
                    _make_lsblk_part(
                        "/dev/nvme0n1p3",
                        os_start,
                        os_size,
                        fstype="ext4",
                        parttype=GPT_TYPE_LINUX_ROOT_X86_64,
                        partuuid="aaaa3333-3333-3333-3333-333333333333",
                        uuid="OS-UUID-001",
                        label="MarkLinuxOS",
                        fsused=None,
                        fsavail=None,
                    ),
                    _make_lsblk_part(
                        "/dev/nvme0n1p4",
                        home_start,
                        home_size,
                        fstype="btrfs",
                        parttype=GPT_TYPE_LINUX_FS,
                        partuuid="aaaa4444-4444-4444-4444-444444444444",
                        uuid="HOME-UUID-001",
                        label="Home",
                        fsused=str(12 * GIB),
                        fsavail=str(23 * GIB),
                    ),
                    _make_lsblk_part(
                        "/dev/nvme0n1p5",
                        swap_start,
                        swap_size,
                        fstype="swap",
                        parttype=GPT_TYPE_LINUX_SWAP,
                        partuuid="aaaa5555-5555-5555-5555-555555555555",
                        uuid="SWAP-UUID-001",
                    ),
                ],
            )
        ]
    }


def _topology_multidisk_linux_only_os_data() -> dict[str, Any]:
    """Two GPT disks with NO Windows: Disk 0 has ESP + SharedData + Backup; Disk 1 has Media + Target + free space."""
    esp_start = 2048
    esp_size = 512 * MIB
    shared_start = align_sector(esp_start + esp_size // SECTOR_SIZE)
    shared_size = 80 * GIB
    backup_start = align_sector(shared_start + shared_size // SECTOR_SIZE)
    backup_size = 40 * GIB

    media_start = 2048
    media_size = 60 * GIB
    target_start = align_sector(media_start + media_size // SECTOR_SIZE)
    target_size = 40 * GIB

    return {
        "blockdevices": [
            _make_lsblk_disk(
                "/dev/nvme0n1",
                140 * GIB,
                pttype="gpt",
                children=[
                    _make_lsblk_part(
                        "/dev/nvme0n1p1",
                        esp_start,
                        esp_size,
                        fstype="vfat",
                        parttype=GPT_TYPE_ESP,
                        partuuid="bbbb1111-1111-1111-1111-111111111111",
                        uuid="EF00-2222",
                        partlabel="ESP",
                    ),
                    _make_lsblk_part(
                        "/dev/nvme0n1p2",
                        shared_start,
                        shared_size,
                        fstype="exfat",
                        parttype=GPT_TYPE_MS_BASIC_DATA,
                        partuuid="bbbb2222-2222-2222-2222-222222222222",
                        uuid="EXFAT-DATA-1",
                        label="SharedData",
                    ),
                    _make_lsblk_part(
                        "/dev/nvme0n1p3",
                        backup_start,
                        backup_size,
                        fstype="ext4",
                        parttype=GPT_TYPE_LINUX_FS,
                        partuuid="bbbb3333-3333-3333-3333-333333333333",
                        uuid="BACKUP-EXT4-1",
                        label="Backup",
                    ),
                ],
            ),
            _make_lsblk_disk(
                "/dev/sda",
                140 * GIB,
                pttype="gpt",
                children=[
                    _make_lsblk_part(
                        "/dev/sda1",
                        media_start,
                        media_size,
                        fstype="xfs",
                        parttype=GPT_TYPE_LINUX_FS,
                        partuuid="cccc1111-1111-1111-1111-111111111111",
                        uuid="MEDIA-XFS-1",
                        label="Media",
                    ),
                    _make_lsblk_part(
                        "/dev/sda2",
                        target_start,
                        target_size,
                        fstype="",
                        parttype=GPT_TYPE_LINUX_FS,
                        partuuid="cccc2222-2222-2222-2222-222222222222",
                    ),
                ],
            ),
        ]
    }


class DedicatedPartitionSeparationTests(unittest.TestCase):
    def test_linux_only_telemetry_and_data_classification(self) -> None:
        topo = parse_lsblk_topology(_topology_linux_only_os_data(), firmware_mode="uefi")
        self.assertFalse(topo.windows_detected)
        self.assertIsNone(topo.windows_boot)
        self.assertEqual(len(topo.efi_partitions), 1)

        parts = {p.path: p for p in topo.disks[0].partitions}
        esp = parts["/dev/nvme0n1p1"]
        data_part = parts["/dev/nvme0n1p2"]
        os_part = parts["/dev/nvme0n1p3"]
        home_part = parts["/dev/nvme0n1p4"]
        swap_part = parts["/dev/nvme0n1p5"]

        # FSUSED / FSAVAIL parsing (int, str, and None)
        self.assertEqual(esp.fsused_bytes, 48 * MIB)
        self.assertEqual(esp.fsavail_bytes, 460 * MIB)
        self.assertEqual(data_part.fsused_bytes, 42 * GIB)
        self.assertEqual(data_part.fsavail_bytes, 36 * GIB)
        self.assertIsNone(os_part.fsused_bytes)
        self.assertIsNone(os_part.fsavail_bytes)
        self.assertEqual(home_part.fsused_bytes, 12 * GIB)
        self.assertEqual(home_part.fsavail_bytes, 23 * GIB)

        # Data & OS hint classification
        self.assertEqual(esp.os_role, "efi")
        self.assertTrue(esp.contains_existing_data)
        self.assertEqual(esp.existing_os_hint, "EFI Boot Files")

        self.assertEqual(data_part.os_role, "data")
        self.assertFalse(data_part.is_protected)
        self.assertTrue(data_part.contains_existing_data)
        self.assertEqual(data_part.existing_os_hint, "Existing Data Partition")

        self.assertEqual(os_part.os_role, "linux")
        self.assertTrue(os_part.contains_existing_data)
        self.assertEqual(os_part.existing_os_hint, "Existing Linux / Data Partition")

        self.assertEqual(swap_part.os_role, "swap")
        self.assertFalse(swap_part.contains_existing_data)
        self.assertEqual(swap_part.existing_os_hint, "")

        # Verify to_dict exposes all new telemetry fields
        d = data_part.to_dict()
        self.assertEqual(d["fsused_bytes"], 42 * GIB)
        self.assertEqual(d["fsavail_bytes"], 36 * GIB)
        self.assertTrue(d["contains_existing_data"])
        self.assertEqual(d["existing_os_hint"], "Existing Data Partition")

    def test_linux_only_mode_a_existing_partition_accounting(self) -> None:
        topo = parse_lsblk_topology(_topology_linux_only_os_data(), firmware_mode="uefi")
        plan = validate_partition_install_plan(
            topology=topo,
            mode=InstallMode.EXISTING_PARTITION,
            root_partition="/dev/nvme0n1p3",
            filesystem=FilesystemType.EXT4,
        )
        self.assertIsInstance(plan, PartitionInstallPlan)
        self.assertIsNone(plan.windows_boot)
        self.assertEqual(plan.efi_partition_path, "/dev/nvme0n1p1")
        self.assertFalse(plan.format_efi)

        mod_by_path = {m["path"]: m for m in plan.modified_partitions}
        self.assertEqual(set(mod_by_path.keys()), {"/dev/nvme0n1p3", "/dev/nvme0n1p1"})
        self.assertEqual(mod_by_path["/dev/nvme0n1p3"]["action"], "FORMAT")
        self.assertTrue(mod_by_path["/dev/nvme0n1p3"]["will_format"])
        self.assertEqual(mod_by_path["/dev/nvme0n1p3"]["mount_point"], "/")
        self.assertEqual(mod_by_path["/dev/nvme0n1p1"]["action"], "REUSE (PRESERVED)")
        self.assertFalse(mod_by_path["/dev/nvme0n1p1"]["will_format"])

        untouched_by_path = {u["path"]: u for u in plan.untouched_partitions}
        self.assertEqual(
            set(untouched_by_path.keys()),
            {"/dev/nvme0n1p2", "/dev/nvme0n1p4", "/dev/nvme0n1p5"},
        )
        for u in plan.untouched_partitions:
            self.assertEqual(u["status"], "UNTOUCHED")
        self.assertEqual(untouched_by_path["/dev/nvme0n1p2"]["os_role"], "data")
        verify_storage_fingerprint(plan.fingerprint, topo)

    def test_linux_only_mode_b_manual_with_preserved_home_and_swap(self) -> None:
        topo = parse_lsblk_topology(_topology_linux_only_os_data(), firmware_mode="uefi")
        plan = validate_partition_install_plan(
            topology=topo,
            mode=InstallMode.MANUAL,
            root_partition="/dev/nvme0n1p3",
            efi_partition="/dev/nvme0n1p1",
            home_partition="/dev/nvme0n1p4",
            format_home=False,
            swap_partition="/dev/nvme0n1p5",
            filesystem=FilesystemType.BTRFS,
        )
        mod_by_path = {m["path"]: m for m in plan.modified_partitions}
        self.assertEqual(
            set(mod_by_path.keys()),
            {"/dev/nvme0n1p3", "/dev/nvme0n1p4", "/dev/nvme0n1p5", "/dev/nvme0n1p1"},
        )
        self.assertTrue(mod_by_path["/dev/nvme0n1p3"]["will_format"])
        self.assertEqual(mod_by_path["/dev/nvme0n1p4"]["action"], "MOUNT (PRESERVED)")
        self.assertFalse(mod_by_path["/dev/nvme0n1p4"]["will_format"])
        self.assertEqual(mod_by_path["/dev/nvme0n1p5"]["action"], "REUSE (PRESERVED)")
        self.assertFalse(mod_by_path["/dev/nvme0n1p5"]["will_format"])
        self.assertFalse(mod_by_path["/dev/nvme0n1p1"]["will_format"])

        # Data partition p2 MUST be untouched
        self.assertEqual([u["path"] for u in plan.untouched_partitions], ["/dev/nvme0n1p2"])
        self.assertEqual(plan.untouched_partitions[0]["label"], "Data")
        verify_storage_fingerprint(plan.fingerprint, topo)

        # Home PARTUUID drift must be caught
        mut = copy.deepcopy(_topology_linux_only_os_data())
        mut["blockdevices"][0]["children"][3]["partuuid"] = "99999999-9999-9999-9999-999999999999"
        with self.assertRaises(RuntimeError):
            verify_storage_fingerprint(plan.fingerprint, parse_lsblk_topology(mut))

    def test_linux_only_mode_c_unallocated_and_alongside_equivalence(self) -> None:
        topo = parse_lsblk_topology(_topology_linux_only_os_data(), firmware_mode="uefi")
        plan_u = validate_partition_install_plan(
            topology=topo,
            mode=InstallMode.UNALLOCATED,
            disk_path="/dev/nvme0n1",
            filesystem=FilesystemType.EXT4,
            include_swap=True,
            memory_bytes=4 * GIB,
        )
        plan_a = validate_partition_install_plan(
            topology=topo,
            mode=InstallMode.ALONGSIDE,
            disk_path="/dev/nvme0n1",
            filesystem=FilesystemType.EXT4,
            include_swap=True,
            memory_bytes=4 * GIB,
        )
        self.assertEqual(plan_u.mode, InstallMode.UNALLOCATED)
        self.assertEqual(plan_a.mode, InstallMode.ALONGSIDE)
        self.assertEqual(plan_u.root_partition_path, "/dev/nvme0n1p7")
        self.assertEqual(plan_u.swap_partition_path, "/dev/nvme0n1p6")
        self.assertEqual(plan_u.root_partition_path, plan_a.root_partition_path)
        self.assertEqual(plan_u.new_root_start_sector, plan_a.new_root_start_sector)
        self.assertEqual(plan_u.new_root_end_sector, plan_a.new_root_end_sector)
        self.assertEqual(plan_u.modified_partitions, plan_a.modified_partitions)
        self.assertEqual(plan_u.untouched_partitions, plan_a.untouched_partitions)

        # All 4 existing non-ESP partitions (Data, OS, Home, Swap) are untouched!
        self.assertEqual(
            {u["path"] for u in plan_u.untouched_partitions},
            {"/dev/nvme0n1p2", "/dev/nvme0n1p3", "/dev/nvme0n1p4", "/dev/nvme0n1p5"},
        )
        # Modified entries: new swap (CREATE & FORMAT), new root (CREATE & FORMAT), ESP (REUSE)
        mod_actions = {m["path"]: (m["action"], m["will_format"]) for m in plan_u.modified_partitions}
        self.assertEqual(
            mod_actions,
            {
                "/dev/nvme0n1p6": ("CREATE & FORMAT", True),
                "/dev/nvme0n1p7": ("CREATE & FORMAT", True),
                "/dev/nvme0n1p1": ("REUSE (PRESERVED)", False),
            },
        )
        verify_storage_fingerprint(plan_u.fingerprint, topo)

        # JSON serialization includes modified_partitions and untouched_partitions
        plan_dict = plan_u.to_dict()
        self.assertIn("modified_partitions", plan_dict)
        self.assertIn("untouched_partitions", plan_dict)
        serialized = json.dumps(plan_dict)
        self.assertIn("CREATE & FORMAT", serialized)
        self.assertIn("UNTOUCHED", serialized)

    def test_multidisk_linux_only_os_data_separation(self) -> None:
        topo = parse_lsblk_topology(_topology_multidisk_linux_only_os_data(), firmware_mode="uefi")
        self.assertFalse(topo.windows_detected)
        self.assertIsNone(topo.windows_boot)
        self.assertEqual(len(topo.efi_partitions), 1)

        # Check unformatted Linux partition on disk 2 has contains_existing_data=False
        disk2_parts = {p.path: p for p in topo.disks[1].partitions}
        self.assertEqual(disk2_parts["/dev/sda1"].os_role, "data")
        self.assertTrue(disk2_parts["/dev/sda1"].contains_existing_data)
        self.assertEqual(disk2_parts["/dev/sda2"].os_role, "linux")
        self.assertFalse(disk2_parts["/dev/sda2"].contains_existing_data)
        self.assertEqual(disk2_parts["/dev/sda2"].existing_os_hint, "")

        # Mode A: Install into /dev/sda2 (Disk 1), reusing ESP on /dev/nvme0n1p1 (Disk 0)
        plan_a = validate_partition_install_plan(
            topology=topo,
            mode=InstallMode.EXISTING_PARTITION,
            root_partition="/dev/sda2",
            filesystem=FilesystemType.EXT4,
        )
        self.assertEqual(plan_a.disk_path, "/dev/sda")
        self.assertEqual(plan_a.efi_partition_path, "/dev/nvme0n1p1")
        self.assertFalse(plan_a.format_efi)

        # Every data partition across BOTH disks is untouched
        untouched_paths = {u["path"] for u in plan_a.untouched_partitions}
        self.assertEqual(untouched_paths, {"/dev/nvme0n1p2", "/dev/nvme0n1p3", "/dev/sda1"})
        for m in plan_a.modified_partitions:
            if m["will_format"]:
                self.assertNotIn(m["path"], untouched_paths)
        verify_storage_fingerprint(plan_a.fingerprint, topo)

        # Mode C: Install into unallocated space on Disk 1 (/dev/sda)
        plan_c = validate_partition_install_plan(
            topology=topo,
            mode=InstallMode.UNALLOCATED,
            disk_path="/dev/sda",
            filesystem=FilesystemType.BTRFS,
        )
        self.assertEqual(plan_c.root_partition_path, "/dev/sda3")
        self.assertEqual(plan_c.efi_partition_path, "/dev/nvme0n1p1")
        self.assertEqual(
            {u["path"] for u in plan_c.untouched_partitions},
            {"/dev/nvme0n1p2", "/dev/nvme0n1p3", "/dev/sda1", "/dev/sda2"},
        )
        verify_storage_fingerprint(plan_c.fingerprint, topo)

    def test_linux_only_no_free_space_gives_os_neutral_shrink_guidance(self) -> None:
        data = _topology_linux_only_os_data()
        # Shrink disk so no >= 20 GiB unallocated space exists
        data["blockdevices"][0]["size"] = 166 * GIB
        topo = parse_lsblk_topology(data, firmware_mode="uefi")
        self.assertFalse(topo.windows_detected)

        with self.assertRaises(ValueError) as ctx:
            validate_partition_install_plan(
                topology=topo,
                mode=InstallMode.UNALLOCATED,
                disk_path="/dev/nvme0n1",
            )
        msg = str(ctx.exception)
        self.assertIn("GParted", msg)
        self.assertIn("20 GiB", msg)
        self.assertNotIn("diskmgmt.msc", msg)
        self.assertNotIn("C:", msg)

    def test_flat_lsblk_json_without_children_attaches_partitions_via_pkname(self) -> None:
        # util-linux lsblk --json omits `children` when NAME is not in --output;
        # parse_lsblk_topology must still attach top-level type=="part" entries.
        nested = _topology_linux_only_os_data()
        disk = dict(nested["blockdevices"][0])
        children = disk.pop("children")
        flat_devices = [disk]
        for child in children:
            c = dict(child)
            c["pkname"] = "nvme0n1"
            flat_devices.append(c)

        topo = parse_lsblk_topology({"blockdevices": flat_devices}, firmware_mode="uefi")
        self.assertEqual(len(topo.disks), 1)
        self.assertEqual(len(topo.disks[0].partitions), len(children))
        self.assertEqual(len(topo.efi_partitions), 1)
        self.assertEqual(topo.efi_partitions[0].path, "/dev/nvme0n1p1")


class LiveMediumDetectionTests(unittest.TestCase):
    """Regression: copytoram/Ventoy must not make the live USB look like a normal target."""

    def _detect(self, mountinfo: str, cmdline: str, slaves: dict[str, list[str]] | None = None,
                blkid: str = "") -> list[str]:
        import partition as part
        from unittest.mock import patch
        import pathlib as _pl
        real_read = _pl.Path.read_text
        real_iter = _pl.Path.iterdir

        def fake_read(self_path, *a, **k):
            if str(self_path) == "/proc/self/mountinfo":
                return mountinfo
            if str(self_path) == "/proc/cmdline":
                return cmdline
            return real_read(self_path, *a, **k)

        def fake_iter(self_path):
            key = str(self_path)
            if key.startswith("/sys/class/block/") and key.endswith("/slaves"):
                name = key.split("/")[4]
                return iter([_pl.Path(n) for n in (slaves or {}).get(name, [])])
            return real_iter(self_path)

        class _Proc:
            stdout = blkid

        with patch.object(_pl.Path, "read_text", fake_read), \
             patch.object(_pl.Path, "iterdir", fake_iter), \
             patch.object(part.os.path, "realpath", side_effect=lambda p: {"/dev/mapper/ventoy": "/dev/dm-0"}.get(p, p)), \
             patch.object(part.subprocess, "run", return_value=_Proc()):
            return part.detect_live_medium_disks()

    def test_standard_archiso_bootmnt_partition(self) -> None:
        mi = "40 25 8:17 / /run/archiso/bootmnt ro - iso9660 /dev/sdb1 ro\n"
        self.assertEqual(self._detect(mi, "quiet"), ["/dev/sdb"])

    def test_bootmnt_unmounted_uses_archisodevice_cmdline(self) -> None:
        self.assertEqual(self._detect("", "archisobasedir=marklinux archisodevice=/dev/sdc2"), ["/dev/sdc"])

    def test_bootmnt_unmounted_uses_archisosearchuuid(self) -> None:
        got = self._detect("", "archisosearchuuid=2026-12-23-03-53-20-00", blkid="/dev/nvme2n1p1\n")
        self.assertEqual(got, ["/dev/nvme2n1"])

    def test_ventoy_device_mapper_resolves_to_usb_disk(self) -> None:
        mi = "41 25 254:0 / /run/archiso/bootmnt ro - iso9660 /dev/mapper/ventoy ro\n"
        got = self._detect(mi, "quiet", slaves={"dm-0": ["sda1"]})
        self.assertEqual(got, ["/dev/sda"])

    def test_no_live_medium_found_returns_empty(self) -> None:
        self.assertEqual(self._detect("", "quiet"), [])


class Scenario1To12PartitionSafetyTests(unittest.TestCase):
    """Comprehensive regression tests covering Scenarios 1-5 and 10-12 in partition.py."""

    def test_scenario_01_empty_and_malformed_lsblk_handled_safely(self) -> None:
        for payload in (
            {},
            {"blockdevices": []},
            {"blockdevices": None},
            {"blockdevices": ["not-a-dict", None, {"type": "disk"}, {"type": "disk", "path": "/dev/sda", "size": "bad"}]},
        ):
            with self.subTest(payload=payload):
                topo = parse_lsblk_topology(payload, firmware_mode="uefi")
                self.assertEqual(topo.firmware_mode, "uefi")
                self.assertEqual(topo.efi_partitions, [])
                self.assertFalse(topo.windows_detected)

    def test_scenario_01_multiple_live_medium_disks_excluded(self) -> None:
        data = _topology_two_disks()
        # Add a third disk that also acts as a live medium with its own ESP
        data["blockdevices"].append(
            _make_lsblk_disk(
                "/dev/sdb",
                32 * GIB,
                pttype="gpt",
                children=[
                    _make_lsblk_part(
                        "/dev/sdb1",
                        2048,
                        512 * MIB,
                        fstype="vfat",
                        parttype=GPT_TYPE_ESP,
                        partuuid="live-esp-pu",
                        uuid="LIVE-ESP1",
                    ),
                ],
            )
        )
        # Mark BOTH /dev/sda and /dev/sdb as live medium disks
        topo = parse_lsblk_topology(
            data,
            firmware_mode="uefi",
            live_medium_disks=("/dev/sdb", "/dev/sda"),
        )
        self.assertEqual(topo.live_medium_disk, "/dev/sdb")
        self.assertEqual(topo.live_medium_disks, ("/dev/sdb", "/dev/sda"))
        by_path = {d.path: d for d in topo.disks}
        self.assertFalse(by_path["/dev/nvme0n1"].is_live_medium)
        self.assertTrue(by_path["/dev/sda"].is_live_medium)
        self.assertTrue(by_path["/dev/sdb"].is_live_medium)
        # Live medium ESPs must be excluded
        self.assertEqual([e.path for e in topo.efi_partitions], ["/dev/nvme0n1p1"])

        # Targeting the SECOND live medium disk (/dev/sda) must be rejected
        with self.assertRaisesRegex(ValueError, "live medium"):
            validate_partition_install_plan(
                topology=topo,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/sda1",
            )
        with self.assertRaisesRegex(ValueError, "live medium"):
            validate_partition_install_plan(
                topology=topo,
                mode=InstallMode.UNALLOCATED,
                disk_path="/dev/sda",
            )

    def test_scenario_02_three_disk_mixed_gpt_mbr_data_and_three_way_split(self) -> None:
        data = {
            "blockdevices": [
                # Disk 1: GPT with ESP + Data
                _make_lsblk_disk(
                    "/dev/nvme0n1",
                    120 * GIB,
                    pttype="gpt",
                    children=[
                        _make_lsblk_part(
                            "/dev/nvme0n1p1", 2048, 512 * MIB,
                            fstype="vfat", parttype=GPT_TYPE_ESP,
                            partuuid="d1-esp-pu", uuid="D1-ESP-1",
                        ),
                        _make_lsblk_part(
                            "/dev/nvme0n1p2", align_sector(2048 + (512 * MIB) // SECTOR_SIZE), 80 * GIB,
                            fstype="ext4", parttype=GPT_TYPE_LINUX_FS,
                            partuuid="d1-data-pu", uuid="D1-DATA-1", label="Archive",
                        ),
                    ],
                ),
                # Disk 2: Legacy MBR disk (must be ignored for ESP and rejected if targeted)
                _make_lsblk_disk(
                    "/dev/sda",
                    100 * GIB,
                    pttype="dos",
                    children=[
                        _make_lsblk_part(
                            "/dev/sda1", 2048, 60 * GIB,
                            fstype="ext4", parttype="0x83",
                            partuuid="d2-mbr-pu", uuid="D2-MBR-1",
                        ),
                    ],
                ),
                # Disk 3: GPT dedicated OS root disk
                _make_lsblk_disk(
                    "/dev/sdb",
                    100 * GIB,
                    pttype="gpt",
                    children=[
                        _make_lsblk_part(
                            "/dev/sdb1", 2048, 50 * GIB,
                            fstype="ext4", parttype=GPT_TYPE_LINUX_ROOT_X86_64,
                            partuuid="d3-root-pu", uuid="D3-ROOT-1",
                        ),
                    ],
                ),
                # Disk 4: GPT dedicated /home disk
                _make_lsblk_disk(
                    "/dev/sdc",
                    100 * GIB,
                    pttype="gpt",
                    children=[
                        _make_lsblk_part(
                            "/dev/sdc1", 2048, 80 * GIB,
                            fstype="btrfs", parttype=GPT_TYPE_LINUX_FS,
                            partuuid="d4-home-pu", uuid="D4-HOME-1", label="Home",
                        ),
                    ],
                ),
            ]
        }
        topo = parse_lsblk_topology(data, firmware_mode="uefi")
        self.assertEqual([e.path for e in topo.efi_partitions], ["/dev/nvme0n1p1"])
        # 3-way split: root on /dev/sdb1, /home on /dev/sdc1, ESP on /dev/nvme0n1p1
        plan = validate_partition_install_plan(
            topology=topo,
            mode=InstallMode.MANUAL,
            root_partition="/dev/sdb1",
            home_partition="/dev/sdc1",
            format_home=False,
            efi_partition="/dev/nvme0n1p1",
        )
        self.assertEqual(plan.disk_path, "/dev/sdb")
        self.assertEqual(plan.root_partition_path, "/dev/sdb1")
        self.assertEqual(plan.home_partition_path, "/dev/sdc1")
        self.assertEqual(plan.efi_partition_path, "/dev/nvme0n1p1")
        self.assertFalse(plan.format_home)
        self.assertFalse(plan.format_efi)
        untouched = {u["path"] for u in plan.untouched_partitions}
        self.assertEqual(untouched, {"/dev/nvme0n1p2", "/dev/sda1"})
        verify_storage_fingerprint(plan.fingerprint, topo)

        # MBR disk still rejected
        with self.assertRaisesRegex(ValueError, "GPT"):
            validate_partition_install_plan(
                topology=topo,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/sda1",
            )

    def test_scenario_03_non_contiguous_high_partnums_and_loop_flat_lsblk(self) -> None:
        p1_start = 2048
        p1_size = 512 * MIB
        p3_start = align_sector(p1_start + p1_size // SECTOR_SIZE)
        p3_size = 30 * GIB
        p7_start = align_sector(p3_start + p3_size // SECTOR_SIZE)
        p7_size = 30 * GIB
        p12_start = align_sector(p7_start + p7_size // SECTOR_SIZE)
        p12_size = 25 * GIB
        data = {
            "blockdevices": [
                _make_lsblk_disk(
                    "/dev/nvme0n1",
                    150 * GIB,
                    pttype="gpt",
                    children=[
                        _make_lsblk_part("/dev/nvme0n1p1", p1_start, p1_size, fstype="vfat", parttype=GPT_TYPE_ESP, partuuid="pu-1", uuid="ESP-1"),
                        _make_lsblk_part("/dev/nvme0n1p3", p3_start, p3_size, fstype="ext4", parttype=GPT_TYPE_LINUX_FS, partuuid="pu-3", uuid="U-3"),
                        _make_lsblk_part("/dev/nvme0n1p7", p7_start, p7_size, fstype="ext4", parttype=GPT_TYPE_LINUX_FS, partuuid="pu-7", uuid="U-7"),
                        _make_lsblk_part("/dev/nvme0n1p12", p12_start, p12_size, fstype="ext4", parttype=GPT_TYPE_LINUX_FS, partuuid="pu-12", uuid="U-12"),
                    ],
                ),
            ]
        }
        topo = parse_lsblk_topology(data, firmware_mode="uefi")
        part_nums = [p.part_number for p in topo.disks[0].partitions]
        self.assertEqual(part_nums, [1, 3, 7, 12])

        plan_existing = validate_partition_install_plan(
            topology=topo,
            mode=InstallMode.EXISTING_PARTITION,
            root_partition="/dev/nvme0n1p12",
        )
        self.assertEqual(plan_existing.root_partition_path, "/dev/nvme0n1p12")

        plan_unalloc = validate_partition_install_plan(
            topology=topo,
            mode=InstallMode.UNALLOCATED,
            disk_path="/dev/nvme0n1",
        )
        self.assertEqual(plan_unalloc.root_partition_path, "/dev/nvme0n1p13")

        # Flat-mode lsblk loop device without pttype/children on parent entry
        flat_loop = {
            "blockdevices": [
                {"path": "/dev/loop0", "kname": "loop0", "type": "loop", "size": 60 * GIB, "ro": False, "mountpoints": [None]},
                {
                    "path": "/dev/loop0p1", "kname": "loop0p1", "pkname": "loop0", "type": "part",
                    "start": 2048, "size": 30 * GIB, "fstype": "ext4", "parttype": GPT_TYPE_LINUX_FS,
                    "partuuid": "loop-pu-1", "uuid": "LOOP-U-1", "mountpoints": [None],
                },
            ]
        }
        loop_topo = parse_lsblk_topology(flat_loop, firmware_mode="uefi")
        self.assertEqual(len(loop_topo.disks), 1)
        self.assertEqual(loop_topo.disks[0].path, "/dev/loop0")
        self.assertEqual([p.path for p in loop_topo.disks[0].partitions], ["/dev/loop0p1"])

    def test_scenario_04_special_filesystems_protected(self) -> None:
        cases = [
            ("crypto_LUKS", "encrypted"),
            ("LVM2_member", "lvm"),
            ("linux_raid_member", "raid"),
            ("zfs_member", "zfs"),
            ("ReFS", "windows"),
            ("hfsplus", "macos"),
            ("apfs", "macos"),
        ]
        for fstype, expected_role in cases:
            with self.subTest(fstype=fstype):
                role, is_protected, reason = classify_partition_role(fstype, GPT_TYPE_LINUX_FS)
                self.assertEqual(role, expected_role)
                self.assertTrue(is_protected)
                self.assertTrue(len(reason) > 0)

                data = _topology_windows_plus_existing_linux()
                data["blockdevices"][0]["children"][4]["fstype"] = fstype
                topo = parse_lsblk_topology(data, firmware_mode="uefi")
                with self.assertRaisesRegex(ValueError, "protected"):
                    validate_partition_install_plan(
                        topology=topo,
                        mode=InstallMode.EXISTING_PARTITION,
                        root_partition="/dev/nvme0n1p5",
                    )

    def test_scenario_04_active_nested_crypt_lvm_child_and_sysfs_holders_mark_parent_mounted_protected(self) -> None:
        data = _topology_windows_plus_existing_linux()
        # Partition p5 has fstype=ext4 (or crypto_LUKS) with mounted nested crypt->lvm child
        p5 = data["blockdevices"][0]["children"][4]
        p5["fstype"] = "crypto_LUKS"
        p5["mountpoints"] = [None]
        p5["children"] = [
            {
                "path": "/dev/mapper/cryptroot",
                "kname": "dm-0",
                "type": "crypt",
                "mountpoints": [None],
                "children": [
                    {
                        "path": "/dev/mapper/vg0-root",
                        "kname": "dm-1",
                        "type": "lvm",
                        "mountpoints": ["/mnt/existing-lvm"],
                    }
                ],
            }
        ]
        topo = parse_lsblk_topology(data, firmware_mode="uefi")
        part5 = next(p for p in topo.disks[0].partitions if p.path == "/dev/nvme0n1p5")
        self.assertTrue(part5.is_mounted)
        self.assertIn("/mnt/existing-lvm", part5.mountpoints)
        self.assertTrue(part5.is_protected)

        # Even if fstype was somehow ext4, a mounted nested child marks it mounted & protected
        data2 = _topology_windows_plus_existing_linux()
        data2["blockdevices"][0]["children"][4]["children"] = [
            {"path": "/dev/mapper/vg-data", "type": "lvm", "mountpoints": ["/srv/data"]}
        ]
        topo2 = parse_lsblk_topology(data2, firmware_mode="uefi")
        part5_b = next(p for p in topo2.disks[0].partitions if p.path == "/dev/nvme0n1p5")
        self.assertTrue(part5_b.is_mounted)
        self.assertIn("/srv/data", part5_b.mountpoints)
        self.assertTrue(part5_b.is_protected)
        with self.assertRaises(ValueError):
            validate_partition_install_plan(
                topology=topo2,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/nvme0n1p5",
            )

        # Sysfs holders probe flags active dm holder as mounted and protected
        data3 = _topology_windows_plus_existing_linux()
        topo3 = parse_lsblk_topology(
            data3,
            firmware_mode="uefi",
            holders_probe=lambda kname: ["dm-0"] if kname == "nvme0n1p5" else [],
        )
        part5_c = next(p for p in topo3.disks[0].partitions if p.path == "/dev/nvme0n1p5")
        self.assertTrue(part5_c.is_mounted)
        self.assertTrue(part5_c.is_protected)
        self.assertIn("dm-0", part5_c.protection_reason)
        with self.assertRaises(ValueError):
            validate_partition_install_plan(
                topology=topo3,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/nvme0n1p5",
            )

    def test_scenario_05_esp_guards_live_readonly_non_vfat_empty_uuid(self) -> None:
        # 1. Read-only disk ESP excluded and rejected explicitly
        data_ro = _topology_two_disks()
        data_ro["blockdevices"][0]["ro"] = True
        topo_ro = parse_lsblk_topology(data_ro, firmware_mode="uefi")
        self.assertEqual(topo_ro.efi_partitions, [])
        with self.assertRaisesRegex(ValueError, "read-only"):
            validate_partition_install_plan(
                topology=topo_ro,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/sda1",
                efi_partition="/dev/nvme0n1p1",
            )

        # 2. Non-vfat ESP excluded and rejected
        data_badfs = _topology_windows_plus_existing_linux()
        data_badfs["blockdevices"][0]["children"][0]["fstype"] = "ext4"
        topo_badfs = parse_lsblk_topology(data_badfs, firmware_mode="uefi")
        self.assertEqual(topo_badfs.efi_partitions, [])
        with self.assertRaisesRegex(ValueError, "FAT32"):
            validate_partition_install_plan(
                topology=topo_badfs,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/nvme0n1p5",
                efi_partition="/dev/nvme0n1p1",
            )

        # 3. Empty-UUID ESP excluded and rejected
        data_nouuid = _topology_windows_plus_existing_linux()
        data_nouuid["blockdevices"][0]["children"][0]["uuid"] = ""
        topo_nouuid = parse_lsblk_topology(data_nouuid, firmware_mode="uefi")
        self.assertEqual(topo_nouuid.efi_partitions, [])
        with self.assertRaisesRegex(ValueError, "empty filesystem UUID"):
            validate_partition_install_plan(
                topology=topo_nouuid,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/nvme0n1p5",
                efi_partition="/dev/nvme0n1p1",
            )

    def test_scenario_10_exact_20gib_boundary(self) -> None:
        # Exact 20 GiB - 512 bytes rejected
        data_under = _topology_windows_plus_existing_linux()
        data_under["blockdevices"][0]["children"][4]["size"] = MINIMUM_DISK_BYTES - SECTOR_SIZE
        topo_under = parse_lsblk_topology(data_under, firmware_mode="uefi")
        with self.assertRaisesRegex(ValueError, "20 GiB minimum"):
            validate_partition_install_plan(
                topology=topo_under,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/nvme0n1p5",
            )

        # Exact 20 GiB accepted
        data_exact = _topology_windows_plus_existing_linux()
        data_exact["blockdevices"][0]["children"][4]["size"] = MINIMUM_DISK_BYTES
        topo_exact = parse_lsblk_topology(data_exact, firmware_mode="uefi")
        plan = validate_partition_install_plan(
            topology=topo_exact,
            mode=InstallMode.EXISTING_PARTITION,
            root_partition="/dev/nvme0n1p5",
        )
        self.assertEqual(plan.root_partition_path, "/dev/nvme0n1p5")

    def test_scenario_11_invalid_selections_rejected(self) -> None:
        topo = parse_lsblk_topology(_topology_windows_plus_existing_linux(), firmware_mode="uefi")

        # Non-existent partition
        with self.assertRaisesRegex(ValueError, "not found"):
            validate_partition_install_plan(
                topology=topo,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/nvme0n1p99",
            )

        # root == efi
        with self.assertRaisesRegex(ValueError, "cannot be the same as EFI"):
            validate_partition_install_plan(
                topology=topo,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/nvme0n1p1",
                efi_partition="/dev/nvme0n1p1",
            )

        # Unformatted /home with format_home=False rejected; format_home=True allowed
        data_unfmt = _topology_windows_plus_existing_linux()
        data_unfmt["blockdevices"][0]["children"][5]["fstype"] = ""
        topo_unfmt = parse_lsblk_topology(data_unfmt, firmware_mode="uefi")
        with self.assertRaisesRegex(ValueError, "unformatted or swap"):
            validate_partition_install_plan(
                topology=topo_unfmt,
                mode=InstallMode.MANUAL,
                root_partition="/dev/nvme0n1p5",
                home_partition="/dev/nvme0n1p6",
                format_home=False,
            )
        plan_fmt = validate_partition_install_plan(
            topology=topo_unfmt,
            mode=InstallMode.MANUAL,
            root_partition="/dev/nvme0n1p5",
            home_partition="/dev/nvme0n1p6",
            format_home=True,
        )
        self.assertTrue(plan_fmt.format_home)

        # Swap partition as /home with format_home=False rejected
        with self.assertRaisesRegex(ValueError, "unformatted or swap"):
            validate_partition_install_plan(
                topology=topo,
                mode=InstallMode.MANUAL,
                root_partition="/dev/nvme0n1p5",
                home_partition="/dev/nvme0n1p7",
                format_home=False,
            )

        # Read-only target disk rejected
        data_ro_target = _topology_two_disks()
        data_ro_target["blockdevices"][1]["ro"] = True
        topo_ro_target = parse_lsblk_topology(data_ro_target, firmware_mode="uefi")
        with self.assertRaisesRegex(ValueError, "read-only"):
            validate_partition_install_plan(
                topology=topo_ro_target,
                mode=InstallMode.EXISTING_PARTITION,
                root_partition="/dev/sda1",
            )

    def test_scenario_12_vanished_devices_and_empty_vs_nonempty_partuuid_mismatch(self) -> None:
        base_data = _topology_windows_plus_existing_linux()
        topo = parse_lsblk_topology(base_data, firmware_mode="uefi")
        plan = validate_partition_install_plan(
            topology=topo,
            mode=InstallMode.MANUAL,
            root_partition="/dev/nvme0n1p5",
            efi_partition="/dev/nvme0n1p1",
            home_partition="/dev/nvme0n1p6",
            format_home=False,
            swap_partition="/dev/nvme0n1p7",
        )

        # Vanished disk -> "Device disappeared"
        with self.assertRaisesRegex(RuntimeError, "Device disappeared"):
            verify_storage_fingerprint(plan.fingerprint, parse_lsblk_topology({"blockdevices": []}))

        # Vanished root partition -> "Device disappeared"
        mut_no_root = copy.deepcopy(base_data)
        mut_no_root["blockdevices"][0]["children"] = [
            c for c in mut_no_root["blockdevices"][0]["children"] if c["path"] != "/dev/nvme0n1p5"
        ]
        with self.assertRaisesRegex(RuntimeError, "Device disappeared"):
            verify_storage_fingerprint(plan.fingerprint, parse_lsblk_topology(mut_no_root))

        # Vanished EFI partition -> "Device disappeared"
        mut_no_efi = copy.deepcopy(base_data)
        mut_no_efi["blockdevices"][0]["children"] = [
            c for c in mut_no_efi["blockdevices"][0]["children"] if c["path"] != "/dev/nvme0n1p1"
        ]
        with self.assertRaisesRegex(RuntimeError, "Device disappeared"):
            verify_storage_fingerprint(plan.fingerprint, parse_lsblk_topology(mut_no_efi))

        # Expected non-empty PARTUUID vs actual empty PARTUUID (root & home) MUST NOT be skipped
        mut_empty_root_pu = copy.deepcopy(base_data)
        mut_empty_root_pu["blockdevices"][0]["children"][4]["partuuid"] = ""
        with self.assertRaisesRegex(RuntimeError, "PARTUUID changed"):
            verify_storage_fingerprint(plan.fingerprint, parse_lsblk_topology(mut_empty_root_pu))

        mut_empty_home_pu = copy.deepcopy(base_data)
        mut_empty_home_pu["blockdevices"][0]["children"][5]["partuuid"] = ""
        with self.assertRaisesRegex(RuntimeError, "PARTUUID changed"):
            verify_storage_fingerprint(plan.fingerprint, parse_lsblk_topology(mut_empty_home_pu))

        # Expected empty PARTUUID vs actual non-empty PARTUUID on home MUST NOT be skipped
        base_empty_home = copy.deepcopy(base_data)
        base_empty_home["blockdevices"][0]["children"][5]["partuuid"] = ""
        topo_eh = parse_lsblk_topology(base_empty_home, firmware_mode="uefi")
        plan_eh = validate_partition_install_plan(
            topology=topo_eh,
            mode=InstallMode.MANUAL,
            root_partition="/dev/nvme0n1p5",
            home_partition="/dev/nvme0n1p6",
            format_home=False,
        )
        with self.assertRaisesRegex(RuntimeError, "PARTUUID changed"):
            verify_storage_fingerprint(plan_eh.fingerprint, topo)


if __name__ == "__main__":
    unittest.main()
