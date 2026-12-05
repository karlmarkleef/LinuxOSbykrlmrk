# LVM ALLOCATION — Mark Linux 0.0.3_dev Build 021226_11911

**Project**: Mark Linux  
**Version**: 0.0.3_dev  
**Build ID**: 021226_11911  
**Milestone**: 4.1 — LVM Allocation Engine  
**Status**: COMPLETE / VERIFIED

---

## Overview

Implemented `mark-lvm-allocation` — a Rust crate that calculates dynamic LVM Thin
layouts for Mark Linux installations. Pure calculation (dry-run preview); no
block device is touched.

## Crate

- Path: `core/mark-lvm-allocation/`
- Library: `mark_lvm_allocation`
- Added to root workspace `Cargo.toml`

## Approved LVM Structure

| Component | Value |
|-----------|-------|
| Volume Group | `mark-vg` |
| Thin Pool | `mark-pool` |
| Root LV | `lv-root` (thin, 120 GiB virtual) |
| Home LV | `lv-home` (thick) |
| Swap LV | `lv-swap` (thick) |
| Recovery LV | `lv-recovery` (8 GiB default, 4 GiB min) |
| MAI Data LV | `lv-mai-data` (optional, size by disk) |

## Allocation Priority

1. EFI (FAT32, 512 MiB)
2. /boot (separate ext4, 1 GiB)
3. Recovery LV
4. Swap (disk swap)
5. MAI LV (optional)
6. Thin Pool (data + metadata)
7. Home
8. VG reserve (15–20%)

## Allocation Strategy

- **Dynamic Allocation**: Calculates usable extents from actual disk size
- **LVM Metadata Overhead**: Accounts for thin pool metadata (~1% of data, min 4 MiB)
- **GPT Reserved Sectors**: Accounts for primary + backup GPT headers (67 sectors)
- **VG Reserve**: Maintains 15–20% reserve (rounded up to ensure ≥15%)
- **Root Thin LV**: 120 GiB virtual by default, adaptively reduced for small disks
- **Recovery LV**: 8 GiB default, 4 GiB minimum on constrained disks
- **MAI LV**: Disabled (<256 GiB), 16 GiB (256 GiB), 32 GiB (512 GiB), 64 GiB (1 TiB+)
- **Integer Overflow Protection**: All arithmetic uses checked operations
- **No Negative/Zero Allocations**: All sizes validated positive
- **Reserve Protection**: Never silently consumes VG reserve
- **Preview Before Execution**: Returns `AllocationPlan` for inspection

## Device Path Validation

Accepts whole disk paths only:
- `/dev/sdX` (single letter, e.g. `/dev/sda`)
- `/dev/vdX` (single letter, e.g. `/dev/vda`)
- `/dev/nvmeXnY` (no `pN` suffix)
- `/dev/mmcblkX` (no `pN` suffix)

Rejects: partitions (`/dev/sda1`, `/dev/nvme0n1p1`), invalid paths

## Tests (27 total, all pass)

| Test | Description |
|------|-------------|
| valid_device_paths_accepted | Whole disk paths accepted |
| invalid_device_paths_rejected | Partitions and invalid paths rejected |
| disk_too_small_rejected | Disks below 20 GiB minimum rejected |
| mai_disabled_on_small_disk | MAI disabled on <256 GiB disks |
| mai_enabled_on_medium_disk | MAI 16 GiB on 256 GiB disk |
| mai_enabled_on_large_disk | MAI 64 GiB on 1 TiB+ disk |
| root_virtual_size_is_120_gib_by_default | Default root virtual size |
| recovery_lv_default_is_8_gib | Default recovery LV size |
| recovery_lv_can_be_reduced_to_4_gib | Minimum recovery LV on constrained disks |
| vg_reserve_maintained_at_least_15_percent | Reserve ≥15% |
| reserve_never_silently_consumed | Small disks fail safely |
| no_negative_or_zero_allocations | All sizes positive |
| swap_sizing_for_ram | ZRAM + disk swap sizing |
| mai_sizing_for_disk_size | MAI tier selection |
| thin_pool_data_and_metadata_calculated | Thin pool sizing |
| custom_root_virtual_size_accepted | Custom root size accepted |
| root_virtual_size_below_minimum_rejected | Undersized root rejected |
| recovery_size_below_minimum_rejected | Undersized recovery rejected |
| extreme_values_do_not_overflow | Large disks don't overflow |
| plan_format_contains_key_fields | Plan output contains LV names |
| disk_size_gib_display | Human-readable size |
| swap_zram_not_counted_as_disk_allocation | ZRAM separate from disk |
| mai_lv_size_bytes_matches_sizing | MAI size constants |
| hibernate_disabled_swap_is_reasonable | No hibernate swap over-provisioning |
| plan_warnings_for_small_home | Warnings for constrained disks |
| total_allocated_equals_disk_minus_unallocated | Allocation accounting |

## Integration

Depends on: `mark-system-backend` (declared for future command execution)
Used by: `mark-storage-backend` (Milestone 4.2)

## Verification

- `cargo fmt --check` — clean
- `cargo check` — compiles (Windows + WSL Linux)
- `cargo clippy` — no errors (only pre-existing workspace warnings)
- `cargo test` — 27/27 pass (Windows + WSL Linux)

## Next Milestone

4.2 — Storage Backend: Controlled LVM/storage operations with dry-run mode, GPT creation, PV/VG/thin pool/LV creation, ext4 formatting, fstab generation, initramfs LVM integration.