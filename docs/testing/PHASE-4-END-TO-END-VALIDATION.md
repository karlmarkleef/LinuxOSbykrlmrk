# Phase 4 End-to-End Storage Validation

**Project:** Mark Linux  
**Version:** `0.0.3_dev`  
**Build:** `021226_11911`  
**Date:** 2026-11-24  

---

## Objective

Validate the complete Phase 4 storage architecture as an integrated system using disposable virtual disks and isolated test environments.

---

## Test Environment Requirements

### Required Software (Linux Build Host)
- `qemu-system-x86_64` with KVM support
- `qemu-utils` (qemu-img)
- `ovmf` (OVMF UEFI firmware)
- `grub-efi-amd64` / `grub-pc`
- `sgdisk` (gdisk)
- `mkfs.fat` / `mkfs.ext4` (dosfstools, e2fsprogs)
- `losetup` (util-linux)
- `lvm2`
- `xorriso`
- `restic`
- `cargo` + Rust toolchain

### Disposable Resources (Created Per Test)
- Raw disk images (qcow2/raw) - 16-32 GB each
- Loop devices via `losetup -f`
- Temporary directories via `tempfile::tempdir()`
- Restic repositories in tmpfs

### Forbidden Resources (Never Use)
- ❌ `marklinux-main` VMDK
- ❌ `marklinux-install-test` VM
- ❌ Arch reference VM
- ❌ Existing VM snapshots
- ❌ Physical disks (`/dev/sda`, `/dev/nvme0n1`, etc.)
- ❌ Host system partitions
- ❌ Windows system partitions (`C:`, EFI partitions)

---

## Integration Workflow Test Plan

### Test Level Definitions

| Level | Description | Example |
|-------|-------------|---------|
| **UNIT TEST** | Single function, mocked deps | `parse_size_string()` |
| **MOCKED INTEGRATION** | Multiple modules, tempdir mocks | `populate_recovery_partition()` |
| **REAL COMMAND TEST** | Actual external commands | `sgdisk -p` on loop device |
| **DISPOSABLE DISK TEST** | Full pipeline on virtual disk | LVM creation on qcow2 |
| **DISPOSABLE VM TEST** | QEMU boot validation | UEFI/BIOS boot |
| **HARDWARE TEST** | Physical hardware | Not in scope |

---

## Test Cases

### 1. LVM Allocation Planning (UNIT + MOCKED INTEGRATION)
```rust
// mark-lvm-allocation tests already cover:
// - disk_too_small_rejected
// - mai_enabled_on_large_disk
// - mai_sizing_for_disk_size
// - recovery_lv_default_is_8_gib
// - vg_reserve_maintained_at_least_15_percent
// - total_allocated_equals_disk_minus_unallocated
```

### 2. Storage Execution Planning (UNIT + MOCKED INTEGRATION)
```rust
// mark-storage-backend tests cover:
// - lvm_layout_includes_all_lvs
// - partition_layout_correct
// - fstab_preview_generated
// - operations_include_all_phases
// - authorization_verification_valid
```

### 3. GPT Partition Layout Validation (REAL COMMAND TEST)
**Target:** Virtual disk image (qcow2, 16GB)
**Commands:**
```bash
# Create test disk
qemu-img create -f raw /tmp/test-disk.img 16G
losetup -f -P /tmp/test-disk.img
# Run sgdisk partition creation
sgdisk -Z /dev/loopX
sgdisk -n 1:0:+100M -t 1:ef00 -c 1:MARK-EFI /dev/loopX
sgdisk -n 2:0:+4G -t 2:8300 -c 2:MARK-RECOVERY /dev/loopX
sgdisk -n 3:0:0 -t 3:8300 -c 3:MARK-PERSISTENCE /dev/loopX
sgdisk -v /dev/loopX  # Verify
sgdisk -p /dev/loopX  # Parse
losetup -d /dev/loopX
```
**Validation:**
- 3 partitions created
- Partition 1: type EF00, label MARK-EFI, ~100MB
- Partition 2: type 8300, label MARK-RECOVERY, ~4GB
- Partition 3: type 8300, label MARK-PERSISTENCE, remaining

### 4. LVM PV/VG/Thin Pool Creation (DISPOSABLE DISK TEST)
**Target:** Virtual disk partitions
**Commands:**
```bash
# On loop device partitions
pvcreate /dev/loopXp2
vgcreate mark-vg /dev/loopXp2
lvcreate -l 100%FREE -T mark-vg/mark-pool
# Create thin LVs
lvcreate -V 120G -T mark-vg/mark-pool -n lv-root
lvcreate -V 50G  -T mark-vg/mark-pool -n lv-home
lvcreate -V 8G   -T mark-vg/mark-pool -n lv-swap
# Thick LVs
lvcreate -L 8G -n lv-recovery mark-vg
lvcreate -L 2G -n lv-mai-data mark-vg
```
**Validation:**
- `vgs` shows mark-vg with correct size
- `lvs` shows all 5 LVs
- Thin pool metadata/data percentages reported

### 5. ZRAM + Disk Swap Configuration (MOCKED INTEGRATION)
**mark-swap tests cover:**
- `calculate_swap_plan_small_ram`
- `calculate_swap_plan_medium_ram`
- `calculate_swap_plan_large_ram`
- `zram_config_generation`
- `disk_swap_fstab_entry`

### 6. Thin Pool Monitoring (UNIT + MOCKED INTEGRATION)
**mark-thin-pool-monitor tests cover:**
- `thin_pool_health_from_levels`
- `snapshot_pressure_from_health`
- `reserve_calculation`
- `dmeventd_service_generation`
- `monitoring_policy_defaults`

### 7. Snapshot Creation (REAL COMMAND TEST)
```bash
# On disposable LVM
lvcreate -s -n snap-001 /dev/mark-vg/lv-root
lvcreate -s -n snap-002 /dev/mark-vg/lv-home
```
**Validation:**
- `lvs -a` shows snapshots
- Origin LV marked as active
- Snapshot size = 0 initially

### 8. Snapshot Listing & Inspection (REAL COMMAND TEST)
```bash
mark-recovery snapshot list --json
mark-recovery snapshot info <SNAP_ID> --json
```
**Validation:**
- JSON output valid
- Snapshot metadata correct (timestamp, origin, size)

### 9. Rollback Planning & Execution (MOCKED INTEGRATION + REAL COMMAND TEST)
**mark-rollback-orchestrator tests cover:**
- `valid_transitions`
- `invalid_transition`
- `cancellation`
- `journal_creation`
- `record_transition`

**Real command test on disposable disk:**
```bash
# Create rollback operation
mark-recovery rollback plan <SNAP_ID> --reason "test" --auth-token <TOKEN>
mark-recovery rollback execute <OP_ID> --auth-token <TOKEN> --reason "test"
```
**Validation:**
- State machine transitions correctly
- Journal records all transitions
- Rollback refusal for invalid targets

### 10. Recovery LV Detection (REAL COMMAND TEST)
```bash
mark-recovery system detect --json
```
**Validation:**
- Detects mark-vg
- Finds lv-recovery
- Reports thin pool status

### 11. Recovery CLI Diagnostics (MOCKED INTEGRATION)
**mark-recovery tests cover:**
- `diagnose pool`
- `diagnose vg`
- `diagnose journal`

### 12. Restic Repository Initialization (REAL COMMAND TEST)
```bash
# Temporary repo in tmpfs
mkdir /tmp/restic-repo
export RESTIC_REPOSITORY=/tmp/restic-repo
export RESTIC_PASSWORD=testpass
restic init
```
**Validation:**
- Repository initialized
- Config file present
- `restic snapshots` shows empty

### 13. Restic Backup (REAL COMMAND TEST)
```bash
# Create test data
mkdir /tmp/test-source
echo "test data" > /tmp/test-source/file.txt
dd if=/dev/zero of=/tmp/test-source/large.bin bs=1M count=10

# Backup
restic backup /tmp/test-source --tag test
```
**Validation:**
- Snapshot created
- `restic snapshots` shows 1 snapshot
- Size reported correctly

### 14. Restic Snapshot Listing (REAL COMMAND TEST)
```bash
restic snapshots --json
```
**Validation:**
- JSON array with snapshot metadata
- ID, time, tags, paths correct

### 15. Restic Restore to Isolated Destination (REAL COMMAND TEST)
```bash
mkdir /tmp/restore-target
restic restore latest --target /tmp/restore-target
```
**Validation:**
- Files restored to `/tmp/restore-target`
- Content matches source
- Permissions preserved

### 16. Restic Restore Verification (REAL COMMAND TEST)
```bash
diff -r /tmp/test-source /tmp/restore-target/test-source
restic verify
```
**Validation:**
- No differences
- `restic check` passes

### 17. Recovery USB Image Structural Validation (REAL COMMAND TEST)
```bash
# Build image
cargo run --package mark-recovery-usb -- build

# Validate
cargo run --package mark-recovery-usb -- validate
```
**Validation:**
- Image file exists
- 3 partitions (EF00, 8300, 8300)
- EFI partition has BOOTX64.EFI
- Recovery partition has kernel, initramfs, mark-recovery CLI
- GRUB config present

### 18. Recovery USB QEMU Boot (DISPOSABLE VM TEST)
```bash
# UEFI
qemu-system-x86_64 \
  -enable-kvm -m 2G \
  -drive file=mark-recovery.img,format=raw,if=virtio \
  -bios /usr/share/ovmf/OVMF.fd \
  -display vnc=:0 -daemonize

# BIOS
qemu-system-x86_64 \
  -enable-kvm -m 2G \
  -drive file=mark-recovery.img,format=raw,if=virtio \
  -display vnc=:1 -daemonize
```
**Validation:**
- QEMU process starts
- VNC connection shows GRUB menu
- (Manual) Select "Mark Linux Recovery" → boots to recovery shell

---

## Safety Checklist (Per Test)

Before every operation:
- [ ] Target is newly created disposable image
- [ ] Backing file path verified (`/tmp/test-*.img`)
- [ ] No protected VM references the image
- [ ] No physical disk involved
- [ ] Loop device verified (`losetup -l`)
- [ ] Device identity confirmed (`lsblk -no NAME,SIZE,MODEL,SERIAL`)

If identity uncertain → **STOP**

---

## Test Matrix

| # | Component | Test Level | Status |
|---|-----------|------------|--------|
| 1 | LVM Allocation Planning | UNIT | ✅ 27 tests |
| 2 | Storage Execution Planning | UNIT | ✅ 15 tests |
| 3 | GPT Partition Layout | REAL COMMAND | ⏳ Needs Linux |
| 4 | LVM PV/VG/Thin Pool | DISPOSABLE DISK | ⏳ Needs Linux |
| 5 | ZRAM + Disk Swap | MOCKED INTEGRATION | ✅ 17 tests |
| 6 | Thin Pool Monitoring | MOCKED INTEGRATION | ✅ 19 tests |
| 7 | Snapshot Creation | REAL COMMAND | ⏳ Needs Linux |
| 8 | Snapshot Listing/Inspection | MOCKED INTEGRATION | ✅ 8 tests |
| 9 | Rollback Plan/Execute | MOCKED + REAL | ⏳ Partial |
| 10 | Recovery LV Detection | MOCKED | ✅ 33 tests |
| 11 | Recovery Diagnostics | MOCKED | ✅ 33 tests |
| 12 | Restic Repo Init | REAL COMMAND | ⏳ Needs Linux |
| 14 | Restic Backup | REAL COMMAND | ⏳ Needs Linux |
| 15 | Restic Snapshot List | REAL COMMAND | ⏳ Needs Linux |
| 16 | Restic Restore | REAL COMMAND | ⏳ Needs Linux |
| 17 | Recovery USB Validation | REAL COMMAND | ⏳ Needs Linux |
| 18 | QEMU UEFI/BIOS Boot | DISPOSABLE VM | ⏳ Needs Linux |

---

## Reproduction Commands

### Full Integration Test Suite (Linux Host)
```bash
# 1. Setup disposable disk
qemu-img create -f raw /tmp/e2e-test.img 16G
LOOP=$(losetup -f -P --show /tmp/e2e-test.img)

# 2. Run GPT partition test
sgdisk -Z $LOOP
sgdisk -n 1:0:+100M -t 1:ef00 -c 1:MARK-EFI $LOOP
sgdisk -n 2:0:+4G -t 2:8300 -c 2:MARK-RECOVERY $LOOP
sgdisk -n 3:0:0 -t 3:8300 -c 3:MARK-PERSISTENCE $LOOP
sgdisk -v $LOOP && sgdisk -p $LOOP

# 3. Run LVM test
pvcreate ${LOOP}p2
vgcreate mark-vg ${LOOP}p2
lvcreate -l 100%FREE -T mark-vg/mark-pool
lvcreate -V 120G -T mark-vg/mark-pool -n lv-root
lvcreate -V 50G -T mark-vg/mark-pool -n lv-home
lvcreate -V 8G -T mark-vg/mark-pool -n lv-swap
lvcreate -L 8G -n lv-recovery mark-vg
lvcreate -L 2G -n lv-mai-data mark-vg

# 4. Run snapshot test
lvcreate -s -n snap-test /dev/mark-vg/lv-root

# 5. Run recovery USB build
cargo run --package mark-recovery-usb -- build

# 6. Run validation
cargo run --package mark-recovery-usb -- validate

# 7. Run QEMU UEFI test
cargo run --package mark-recovery-usb -- validate --qemu_uefi_test

# 8. Run QEMU BIOS test
cargo run --package mark-recovery-usb -- validate --qemu_bios_test

# 9. Cleanup
losetup -d $LOOP
rm /tmp/e2e-test.img
```

---

## Expected Results

| Test | Expected Result |
|------|-----------------|
| GPT Partition | 3 partitions, correct types/sizes |
| LVM Creation | 1 VG, 1 thin pool, 5 LVs |
| Snapshot | Created, listed, inspectable |
| Rollback | Planned, executed, journaled |
| Recovery Detect | Finds VG, thin pool, recovery LV |
| Restic | Init → Backup → List → Restore → Verify |
| USB Image | Valid structure, checksums match |
| QEMU UEFI | GRUB menu displayed |
| QEMU BIOS | GRUB menu displayed |

---

## Failure Recovery

If any test fails:
1. Document exact command and error
2. Clean up disposable resources
3. Analyze root cause
4. Fix implementation or test
5. Re-run from clean state

Never debug on the disposable image — recreate it.