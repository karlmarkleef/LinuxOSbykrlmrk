# PARTITION LAYOUT — Mark Linux 0.0.3_dev Build 021226_11911

**Project**: Mark Linux  
**Version**: 0.0.3_dev  
**Build ID**: 021226_11911  
**Milestone**: 4.2 — Controlled Storage Backend  
**Status**: COMPLETE / VERIFIED

---

## GPT Partition Layout

The approved partition layout for Mark Linux installations:

| # | Name | Size | Type GUID | Filesystem | Mount | Flags |
|---|------|------|-----------|------------|-------|-------|
| 1 | MarkLinux-ESP | 512 MiB | c12a7328-f81f-11d2-ba4b-00a0c93ec93b | vfat | `/efi` | boot, esp |
| 2 | MarkLinux-BIOS | 1 MiB | 21686148-6449-6e6f-744e-656564454649 | bios-boot | none | bios_grub |
| 3 | MarkLinux-Boot | 1 GiB | 4f68bce3-e8cd-4db1-96e7-f311fe641777 | ext4 | `/boot` | — |
| 4 | MarkLinux-LVM | Remainder | e6d6d379-f507-44c2-a23c-238f2a3df928 | lvm | none | — |

---

## Alignment & Geometry

- **Sector size**: 512 bytes
- **Alignment boundary**: 1 MiB (2048 sectors)
- **GPT header sectors**: 34 (primary) + 33 (backup) = 67 reserved sectors
- **ESP start**: Aligned to 1 MiB after GPT header
- **All partition starts**: Aligned to 1 MiB boundary

---

## Partition Calculations

From `AllocationPlan`:
- `efi_size_bytes` = 512 MiB (fixed)
- `boot_size_bytes` = 1 GiB (fixed)
- LVM partition = remaining space after GPT backup sectors

Sector math:
```
total_sectors = disk_size_bytes / 512
usable_end = total_sectors - 33 - 1
esp_start = align_up(34, 2048) = 2048
esp_end = esp_start + (512*1024*1024/512) - 1 = 1050623
bios_start = align_up(esp_end + 1, 2048) = 1050624
bios_end = bios_start + (1*1024*1024/512) - 1 = 1052671
boot_start = align_up(bios_end + 1, 2048) = 1052672
boot_end = boot_start + (1*1024*1024*1024/512) - 1 = 3149823
lvm_start = align_up(boot_end + 1, 2048) = 3149824
lvm_end = usable_end
```

---

## Partition Type GUIDs

| Partition | Type GUID | Purpose |
|-----------|-----------|---------|
| ESP | c12a7328-f81f-11d2-ba4b-00a0c93ec93b | EFI System Partition |
| BIOS Boot | 21686148-6449-6e6f-744e-656564454649 | GRUB i386-pc |
| Linux Root | 4f68bce3-e8cd-4db1-96e7-f311fe641777 | Legacy (not used) |
| Linux Swap | 0657fd6d-a4ab-43c4-84e5-0933c84b4f49 | Legacy (not used) |
| Linux LVM | e6d6d379-f507-44c2-a23c-238f2a3df928 | LVM Physical Volume |

---

## sgdisk Command Generation

`StorageExecutionPlan` generates exact `sgdisk` commands:

```bash
# 1. Zap existing partition table
sgdisk --zap-all /dev/sdX

# 2. Create EFI partition
sgdisk -n 1:2048:1050623 \
       -t 1:c12a7328-f81f-11d2-ba4b-00a0c93ec93b \
       -c 1:MarkLinux-ESP \
       /dev/sdX

# 3. Create BIOS boot partition
sgdisk -n 2:1050624:1052671 \
       -t 2:21686148-6449-6e6f-744e-656564454649 \
       -c 2:MarkLinux-BIOS \
       /dev/sdX

# 4. Create /boot partition
sgdisk -n 3:1052672:3149823 \
       -t 3:4f68bce3-e8cd-4db1-96e7-f311fe641777 \
       -c 3:MarkLinux-Boot \
       /dev/sdX

# 5. Create LVM partition (remainder)
sgdisk -n 4:3149824:0 \
       -t 4:e6d6d379-f507-44c2-a23c-238f2a3df928 \
       -c 4:MarkLinux-LVM \
       /dev/sdX

# 6. Verify GPT
sgdisk -v /dev/sdX
```

Note: `0` as end sector means "last available sector".

---

## Partition Verification

After creation, each partition is verified:

1. `sgdisk -v` — GPT integrity check
2. `blkid` — Filesystem UUID and type confirmation
3. `lsblk -f` — Partition layout matches plan
4. `partprobe` + `udevadm settle` — Kernel recognizes partitions

---

## GRUB Compatibility

- **UEFI**: GRUB x86_64-efi installed to ESP (`/efi/EFI/MarkLinux/grubx64.efi`)
- **Legacy BIOS**: GRUB i386-pc installed to BIOS boot partition + MBR gap
- **Kernel/initramfs**: Stored on separate ext4 `/boot` partition (partition 3)
- **No thin-LV dependency** for boot — kernel and initramfs readable without LVM activation

---

## Partition Flags

| Partition | Flags | Purpose |
|-----------|-------|---------|
| ESP | `boot`, `esp` | UEFI bootable, EFI System Partition |
| BIOS Boot | `bios_grub` | GRUB BIOS boot partition |
| /boot | (none) | Regular data partition |
| LVM | (none) | LVM physical volume |

---

## Integration with AllocationPlan

Partition layout is derived from `AllocationPlan` fields:
- `efi_size_bytes` → Partition 1 size
- `boot_size_bytes` → Partition 3 size
- LVM partition gets all remaining space

The `AllocationPlan` guarantees sufficient space for all partitions
before layout is generated (validated in Milestone 4.1).

---

## Safety

- Partitions created only after device validation + authorization
- `sgdisk --zap-all` removes existing partitions (with confirmation)
- GPT backup header preserved at end of disk
- No partition created on device with existing mounts/PV/swap

---

## Testing

Verified by `mark-storage-backend` tests:
- `partition_layout_correct` — All 4 partitions present with correct attributes
- `operations_include_all_phases` — GPT creation commands in plan
- `lvm_layout_includes_all_lvs` — LVM partition exists for PV