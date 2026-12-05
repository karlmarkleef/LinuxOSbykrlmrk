# Phase 4 Failure and Recovery Tests

**Project:** Mark Linux  
**Version:** `0.0.3_dev`  
**Build:** `021226_11911`  

---

## Objective

Document and validate failure scenarios and recovery procedures across all Phase 4 components.

---

## Failure Categories

### 1. Storage Layer Failures

| Scenario | Component | Expected Behavior | Test Status |
|----------|-----------|-------------------|-------------|
| Disk too small | mark-lvm-allocation | Reject with `DiskTooSmall` error | ✅ UNIT |
| Invalid device path | mark-storage-backend | Reject with `InvalidDevicePath` | ✅ UNIT |
| Partition layout failure | mark-storage-backend | Rollback on `DiskOperationError` | ⏳ NEEDS LINUX |
| LVM PV create failure | mark-storage-backend | Rollback partial operations | ⏳ NEEDS LINUX |
| VG create failure | mark-storage-backend | Cleanup PV, return error | ⏳ NEEDS LINUX |
| Thin pool create failure | mark-storage-backend | Cleanup VG/PV, return error | ⏳ NEEDS LINUX |
| LV create failure | mark-storage-backend | Cleanup pool/VG/PV | ⏳ NEEDS LINUX |
| Filesystem format failure | mark-recovery-usb/filesystem | Abort, return error | ⏳ NEEDS LINUX |
| GRUB install failure | mark-recovery-usb/bootloader | Cleanup mounts, return error | ⏳ NEEDS LINUX |

### 2. Thin Pool Failures

| Scenario | Component | Expected Behavior | Test Status |
|----------|-----------|-------------------|-------------|
| Data usage > 90% | mark-thin-pool-monitor | `SnapshotPressure::Critical`, pause non-essential | ✅ UNIT |
| Metadata usage > 90% | mark-thin-pool-monitor | `ThinPoolHealth::Critical`, block snapshots | ✅ UNIT |
| Pool exhaustion | mark-thin-pool-monitor | `ProtectionMode::BlockAll`, alert | ✅ UNIT |
| dmeventd crash | mark-thin-pool-monitor | Systemd restart, re-read policy | ⏳ NEEDS LINUX |
| Reserve below minimum | mark-thin-pool-monitor | `reserve_maintained_check` fails | ✅ UNIT |

### 3. Snapshot Failures

| Scenario | Component | Expected Behavior | Test Status |
|----------|-----------|-------------------|-------------|
| Snapshot creation timeout | mark-snapshot-manager | Return `SnapshotTimeout` error | ✅ UNIT |
| Snapshot metadata corrupt | mark-snapshot-manager | `InvalidSnapshotId`, skip in list | ✅ UNIT |
| Origin LV missing | mark-snapshot-manager | `OriginLvNotFound`, fail gracefully | ✅ UNIT |
| Thin pool full during snapshot | mark-snapshot-manager | `ThinPoolExhausted`, retry with backoff | ✅ UNIT |
| MAI checkpoint failure | mark-snapshot-manager | `MaiCheckpointFailed`, return partial | ✅ UNIT |

### 4. Rollback Failures

| Scenario | Component | Expected Behavior | Test Status |
|----------|-----------|-------------------|-------------|
| Invalid snapshot ID | mark-rollback-orchestrator | `InvalidSnapshotId` error | ✅ UNIT |
| Missing authorization token | mark-rollback-orchestrator | `AuthorizationRequired` error | ✅ UNIT |
| Token/plan mismatch | mark-rollback-orchestrator | `AuthorizationMismatch` error | ✅ UNIT |
| Device mismatch | mark-rollback-orchestrator | `DeviceMismatch` error | ✅ UNIT |
| Rollback interrupted | mark-rollback-orchestrator | State machine → `ROLLED_BACK`, journal | ✅ UNIT |
| Snapshot merge failure | mark-rollback-orchestrator | `MergeFailed`, remain in `EXECUTING` | ⏳ NEEDS LINUX |
| Origin LV corrupted | mark-rollback-orchestrator | `OriginCorrupted`, abort with details | ⏳ NEEDS LINUX |

### 5. Recovery Environment Failures

| Scenario | Component | Expected Behavior | Test Status |
|----------|-----------|-------------------|-------------|
| Missing root LV | mark-recovery | `LvNotFound`, offer manual recovery | ✅ UNIT |
| Missing recovery LV | mark-recovery | `RecoveryLvMissing`, fail gracefully | ✅ UNIT |
| Thin pool metadata warning | mark-recovery | `PoolMetadataWarning`, show details | ✅ UNIT |
| Thin pool data warning | mark-recovery | `PoolDataWarning`, show details | ✅ UNIT |
| Corrupted initramfs | mark-recovery-usb | Validation fails, rebuild | ⏳ NEEDS LINUX |
| Missing kernel | mark-recovery-usb | Validation fails, report missing | ⏳ NEEDS LINUX |
| GRUB config missing | mark-recovery-usb | Validation fails, report missing | ⏳ NEEDS LINUX |

### 6. Backup/Restore Failures

| Scenario | Component | Expected Behavior | Test Status |
|----------|-----------|-------------------|-------------|
| Repository unavailable | mark-backup | `RepositoryUnavailable`, retry | ✅ UNIT |
| Wrong credentials | mark-backup | `InvalidCredentials`, no data leak | ✅ UNIT |
| Restore target not empty | mark-backup | `TargetNotEmpty`, require `--force` | ✅ UNIT |
| Restore target is system disk | mark-backup | `ProtectedTarget`, reject | ✅ UNIT |
| Snapshot not found | mark-backup | `SnapshotNotFound`, list available | ✅ UNIT |
| Restore verification fails | mark-backup | `VerificationFailed`, report diffs | ✅ UNIT |
| Repository locked | mark-backup | `RepositoryLocked`, wait/retry | ✅ UNIT |

### 7. Recovery USB Failures

| Scenario | Component | Expected Behavior | Test Status |
|----------|-----------|-------------------|-------------|
| Image build fails mid-way | mark-recovery-usb | Cleanup partial, report step | ⏳ NEEDS LINUX |
| Checksum mismatch | mark-recovery-usb | `ValidationError`, don't boot | ✅ UNIT |
| Compressed image corrupt | mark-recovery-usb | `ValidationError`, don't boot | ✅ UNIT |
| GPG signature invalid | mark-recovery-usb | `ValidationError`, warn user | ✅ UNIT |
| QEMU UEFI boot fails | mark-recovery-usb | `ValidationError`, log output | ⏳ NEEDS LINUX |
| QEMU BIOS boot fails | mark-recovery-usb | `ValidationError`, log output | ⏳ NEEDS LINUX |
| USB write to wrong device | mark-recovery-usb | `InvalidArguments`, reject | ✅ UNIT |
| USB write without confirmation | mark-recovery-usb | `InvalidArguments`, require `--force` | ✅ UNIT |

---

## Recovery Procedures

### 1. Partial Build Failure Recovery
```bash
# If build_image() fails at any step:
# 1. Check which step failed (logs)
# 2. Cleanup: losetup -d, umount, rm temp files
# 3. Remove partial image: rm build/recovery-usb/*.img*
# 4. Fix root cause
# 5. Re-run: cargo run --package mark-recovery-usb -- build
```

### 2. LVM Operation Rollback
```bash
# On any LVM operation failure:
# 1. Check operations journal (mark-storage-backend)
# 2. Reverse operations in LIFO order:
#    - lvremove (thin LVs first)
#    - lvremove (thick LVs)
#    - lvremove (thin pool)
#    - vgremove
#    - pvremove
# 3. Verify: lsblk, vgs, lvs show clean state
```

### 3. Thin Pool Recovery
```bash
# Data usage > 95%:
# 1. mark-recovery diagnose pool --json
# 2. Remove old snapshots: mark-recovery snapshot delete <old>
# 3. Extend pool if possible: lvextend -L +10G mark-vg/mark-pool
# 4. Monitor: watch -n 5 'lvs -o pool_lv,data_percent'

# Metadata usage > 95%:
# 1. Immediate: lvconvert --repair mark-vg/mark-pool
# 2. If fails: restore from backup
```

### 4. Snapshot Recovery
```bash
# Corrupted snapshot:
# 1. mark-recovery snapshot list --json
# 2. Identify healthy snapshots
# 3. Delete corrupted: mark-recovery snapshot delete <BAD_ID>
# 3. Create new: mark-recovery snapshot create --name recovery

# Missing origin LV:
# 1. Check LVM: lvs -a
# 2. If origin exists but not activated: lvchange -ay mark-vg/lv-root
# 3. If origin missing: restore from backup
```

### 5. Rollback Recovery
```bash
# Interrupted rollback:
# 1. Check journal: mark-recovery rollback journal --json
# 2. Find operation in EXECUTING state
# 3. If merge incomplete: lvconvert --merge mark-vg/snap-XXX
# 4. If merge complete: mark operation COMMITTED in journal
# 5. Resume: mark-recovery rollback resume <OP_ID>
```

### 6. Backup/Restore Recovery
```bash
# Failed backup:
# 1. Check restic: restic snapshots --json
# 2. If partial: restic unlock (if locked)
# 3. Retry: mark-recovery backup run --tag retry

# Failed restore:
# 1. Verify target empty: ls -la /restore/target
# 2. Check restic: restic check --read-data
# 3. Retry: mark-recovery backup restore <SNAP_ID> --target /restore/target
```

### 7. Recovery USB Recovery
```bash
# Image validation fails:
# 1. cargo run --package mark-recovery-usb -- validate
# 2. Check specific error:
#    - Partition: sgdisk -v /path/to/image.img
#    - EFI: mount EFI partition, check BOOTX64.EFI
#    - Recovery: mount recovery partition, check kernel/initramfs
# 3. Rebuild: cargo run --package mark-recovery-usb -- build

# QEMU boot fails:
# 1. Check OVMF: ls /usr/share/ovmf/OVMF.fd
# 2. Check KVM: ls /dev/kvm
# 3. Check image: qemu-img info image.img
# 4. Try manual: qemu-system-x86_64 -drive file=image.img,format=raw -bios /usr/share/ovmf/OVMF.fd
```

---

## Test Scenarios for Validation

### Scenario 1: Complete Thin Pool Exhaustion
```bash
# Setup: 16GB disk, 4GB recovery, fill pool to 98%
# Expected: 
# - mark-thin-pool-monitor: Critical pressure
# - mark-snapshot-manager: Reject new snapshots
# - mark-recovery: Show critical warning
# - mark-recovery-usb: Image still boots (recovery LV separate)
```

### Scenario 2: Snapshot Chain Corruption
```bash
# Setup: Create 3 snapshots, corrupt middle one
# Expected:
# - mark-recovery snapshot list: Shows 2 healthy, 1 corrupt
# - mark-recovery rollback: Refuses corrupt snapshot
# - mark-recovery backup: Still works (independent)
```

### Scenario 3: Rollback During Power Loss
```bash
# Setup: Start rollback, kill process mid-merge
# Expected:
# - Journal shows EXECUTING state
# - On restart: State machine detects incomplete
# - User can: resume, cancel, or force rollback
```

### Scenario 4: Recovery USB with Missing Tools
```bash
# Setup: Build image, manually remove restic from image
# Expected:
# - validation.rs: Warns "Tool not found: usr/bin/restic"
# - Image still boots (non-critical)
# - mark-recovery backup: Fails gracefully with "restic not found"
```

### Scenario 5: USB Written to Wrong Device (Safety)
```bash
# Setup: Attempt write-usb to /dev/sda (system disk)
# Expected:
# - lsblk shows system disk info
# - Error: "USB writing requires explicit confirmation"
# - With --force: Still warns, requires triple confirmation
```

### Scenario 6: Network Backup Repository Failure
```bash
# Setup: Configure NAS repo, disconnect network
# Expected:
# - mark-backup: "Repository unavailable" error
# - No credential leakage
# - Local backup still works
```

---

## Expected Test Results Matrix

| Failure Scenario | Detection | Recovery | Data Loss Risk |
|------------------|-----------|----------|----------------|
| Disk too small | Pre-check | Reject | None |
| LVM partial failure | Operation journal | Auto-rollback | None |
| Thin pool critical | Monitor alert | User intervention | Possible |
| Snapshot corrupt | Validation | Delete + recreate | Single snapshot |
| Rollback interrupted | State machine | Resume/cancel | None |
| Missing root LV | Detection | Manual/backup | Possible |
| Backup repo down | Connection check | Retry/local | None |
| USB image corrupt | Validation | Rebuild | None |
| USB write wrong device | Safety checks | Blocked | None |

---

## Verification Commands

```bash
# Run all failure scenario tests (on Linux)
cargo test --package mark-lvm-allocation -- disk_too_small_rejected
cargo test --package mark-storage-backend -- rollback_on_failure_marked
cargo test --package mark-thin-pool-monitor -- protection_mode_blocks_snapshots
cargo test --package mark-snapshot-manager -- snapshot_protected
cargo test --package mark-rollback-orchestrator -- invalid_transition
cargo test --package mark-recovery -- integration_mock_rollback_execution_flow
cargo test --package mark-backup -- integration_mock_backup_restore_flow
cargo test --package mark-recovery-usb -- test_validate_partitions_logic
cargo test --package mark-recovery-usb -- test_recovery_usb_error_display
```

---

## Known Gaps

1. **No real disk failure injection** - Requires Linux with dm-flakey or similar
2. **No power loss simulation** - Requires VM with controlled shutdown
3. **No network partition testing** - Requires network namespace isolation
4. **No hardware failure testing** - Requires physical test lab
5. **No multi-disk LVM testing** - Current tests use single disk

---

## Recommendations

1. **CI Integration** - Add Linux runner for real command tests
2. **Failure Injection Framework** - Build dm-flakey integration
3. **Chaos Testing** - Random failure injection in staging
4. **Hardware Lab** - Acquire test hardware for HARDWARE VALIDATED status
5. **Documentation** - Keep failure procedures updated with code changes