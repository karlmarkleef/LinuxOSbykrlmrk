# STORAGE BACKEND — Mark Linux 0.0.3_dev Build 021226_11911

**Project**: Mark Linux  
**Version**: 0.0.3_dev  
**Build ID**: 021226_11911  
**Milestone**: 4.2 — Controlled Storage Backend  
**Status**: COMPLETE / VERIFIED

---

## Overview

Implemented `mark-storage-backend` — a Rust crate that consumes validated
`AllocationPlan` objects from `mark-lvm-allocation` and produces explicit
execution plans with three-layer safety architecture.

## Crate

- Path: `core/mark-storage-backend/`
- Library: `mark_storage_backend`
- Added to root workspace `Cargo.toml`

---

## Three-Layer Architecture

### Layer A — Planning

**Function**: `create_execution_plan(allocation, device) -> StorageExecutionPlan`

Input:
- Validated `AllocationPlan` from `mark-lvm-allocation`
- `DeviceIdentity` with verified device info

Output: `StorageExecutionPlan` containing:
- `plan_hash` — SHA of allocation parameters
- `operations_hash` — SHA of operation sequence
- `operations` — 32 ordered `StorageOperation` steps
- `partition_layout` — GPT partitions (EFI, /boot, LVM, BIOS boot)
- `lvm_layout` — PV, VG `mark-vg`, thin pool `mark-pool`, all LVs
- `filesystem_layout` — All filesystem definitions with mount points
- `mount_plan` — Ordered mount sequence with dependencies
- `fstab_preview` — Generated fstab with UUID placeholders
- `initramfs_config` — Hooks and modules for LVM boot
- `authorization_required` — Always true for destructive operations

### Layer B — Validation

**Functions**:
- `validate_target_device(device_path) -> DeviceIdentity`
- `verify_authorization(token, device, plan) -> Result<(), StorageError>`
- `create_authorization_token(device, plan, expires_in) -> AuthorizationToken`

Device validation checks:
- Exact device path, major/minor numbers
- Capacity ≥ 20 GiB
- Not a partition (must be whole disk)
- Not mounted, not swap, no existing PV signatures
- Logical/physical sector sizes
- Model, serial, WWN for stable identity
- Virtualization detection

Authorization token binds to:
- Exact device path + major/minor
- Exact plan hash + operations hash
- Expiration time (single-use)

### Layer C — Execution

**Structures**:
- `CommandExecutor` — Safe command runner with timeout, logging, argument arrays
- `execute_storage_plan(plan, token, dry_run) -> Result`

Execution features:
- Dry-run mode logs all operations without executing
- Argument arrays only (no shell interpolation)
- Structured logging with timing
- Exit code verification
- Critical operation tracking

---

## Operation Sequence (32 Steps)

| Phase | Steps | Description |
|-------|-------|-------------|
| GPT | 1-5 | Zap, create EFI, /boot, LVM partitions, verify GPT |
| LVM | 6-11 | pvcreate, vgcreate, lvcreate (thin pool, root, home, swap, recovery, MAI) |
| Filesystem | 12-18 | mkfs.fat (EFI), mkfs.ext4 (boot, root, home, recovery, MAI), mkswap |

**Rollback protection**: All destructive operations marked `rollback_on_failure: true`
**Verification**: `Verify GPT` marked critical (no rollback needed)

---

## Key Types

```rust
StorageExecutionPlan {
    plan_hash: String,
    operations_hash: String,
    operations: Vec<StorageOperation>,
    partition_layout: PartitionLayout,
    lvm_layout: LvmLayout,
    filesystem_layout: FilesystemLayout,
    mount_plan: MountPlan,
    fstab_preview: String,
    initramfs_config: InitramfsConfig,
}

StorageOperation {
    step: usize,
    description: String,
    command: Vec<String>,
    expected_duration: Option<Duration>,
    critical: bool,
    rollback_on_failure: bool,
}

AuthorizationToken {
    device_path: String,
    device_major: u32,
    device_minor: u32,
    plan_hash: String,
    operations_hash: String,
    created_at: DateTime<Utc>,
    expires_at: Option<DateTime<Utc>>,
    single_use: bool,
}
```

---

## Partition Layout

| Partition | Size | Type | Mount | Flags |
|-----------|------|------|-------|-------|
| 1 | 512 MiB | ESP (FAT32) | `/efi` | boot, esp |
| 2 | 1 MiB | BIOS boot | none | bios_grub |
| 3 | 1 GiB | ext4 | `/boot` | — |
| 4 | Remainder | Linux LVM | none | — |

---

## LVM Layout

| LV | Size | Type | Mount | Filesystem |
|----|------|------|-------|------------|
| lv-root | 120 GiB (virtual) | Thin | `/` | ext4 |
| lv-home | Dynamic | Thick | `/home` | ext4 |
| lv-swap | Per swap config | Thick | swap | swap |
| lv-recovery | 8 GiB | Thick | (recovery) | ext4 |
| lv-mai-data | 16/32/64 GiB | Thick | `/var/lib/mai` | ext4 |

Thin pool: `mark-pool` in VG `mark-vg`
- Data: allocation-dependent
- Metadata: 1% of data, min 4 MiB

---

## Filesystem & Mount Plan

Mount order:
1. `/` (root) — order 1, required
2. `/boot` — order 2, required
3. `/efi` — order 3, required
4. `/home` — order 4, required
5. `/var/lib/mai` — order 5, required (if MAI enabled)

Fstab uses UUID placeholders, resolved at installation time.
Swap entry included. No duplicate or missing entries.

---

## Initramfs Configuration

Hooks (in order):
```
base, udev, autodetect, modconf, block, lvm2, filesystems, fsck
```

Modules:
```
dm-mod, dm-thin-pool, ext4
```

Kernel cmdline:
```
lvm.vgs=mark-vg root=/dev/mark-vg/lv-root ro quiet loglevel=3
```

---

## Error Handling

`StorageError` variants:
- `DeviceValidation` — Pre-flight checks failed
- `AuthorizationFailed` — Token mismatch/expired
- `PlanHashMismatch` — Plan changed after authorization
- `DeviceIdentityChanged` — Major/minor mismatch
- `OperationFailed` — Command execution failed
- `VerificationFailed` — Post-operation check failed
- `DeviceProtected` — Mounted/swap/PV signatures present
- `Allocation` — From `mark-lvm-allocation`
- `Io` / `Json` / `SystemBackend` — Wrapped errors

---

## Tests (15 passing)

| Test | Description |
|------|-------------|
| plan_creation | Execution plan generated with all components |
| partition_layout_correct | GPT partitions match spec |
| lvm_layout_includes_all_lvs | All 5 LVs present (4 without MAI) |
| lvm_layout_with_mai | MAI LV added when enabled |
| filesystem_layout_mount_points | All mount points correct |
| mount_plan_ordering | Mount order respects dependencies |
| fstab_preview_generated | Fstab contains UUIDs, swap |
| initramfs_config_has_lvm2 | lvm2 hook + dm-thin-pool module |
| authorization_token_creation | Token binds device + plan |
| authorization_verification_valid | Matching token validates |
| authorization_verification_device_mismatch | Wrong device rejected |
| authorization_verification_plan_mismatch | Wrong plan rejected |
| operations_include_all_phases | All 32 operations present |
| critical_operations_marked | All ops critical (except Verify) |
| rollback_on_failure_marked | Destructive ops have rollback |

---

## Verification

- `cargo fmt --check` — clean
- `cargo check` — compiles (Windows + WSL Linux)
- `cargo test` — 15/15 pass (Windows + WSL Linux)
- `cargo clippy` — no errors in this crate

---

## Integration Points

**Consumes**: `mark-lvm-allocation::AllocationPlan`
**Uses**: `mark-system-backend::run_command`, `atomic_write`, `ensure_dir`
**Produces**: Execution plan for installer backend integration

---

## Next Steps (Milestone 4.3+)

- ZRAM + disk swap integration (`mark-swap` crate)
- Thin pool monitoring (`mark-thin-pool-monitor`)
- Snapshot manager (`mark-snapshot-manager`)
- Rollback orchestrator (`mark-rollback-orchestrator`)
- Recovery LV environment
- Restic backup integration
- Python installer extension to consume `StorageExecutionPlan`