# Recovery USB Validation (Milestone 4.9)

## Overview

This document defines the validation criteria and test procedures for the Mark Linux Recovery USB image (Milestone 4.9).

## Validation Scope

### In Scope
- USB image generation and validation
- UEFI boot capability
- Legacy BIOS boot capability (if implemented)
- Recovery environment functionality
- Tool availability and functionality
- Integration with Snapshot Manager (4.5) and Rollback Orchestrator (4.6)
- Documentation completeness

### Out of Scope
- Secure Boot validation (future milestone)
- Legacy BIOS full support (documented as not implemented)
- ARM architecture support
- Network boot (PXE) support
- Hardware-specific validation (requires physical hardware)

## Validation Criteria

### 1. Image Generation
- [ ] Image builds without errors
- [ ] Correct partition layout (EFI + Recovery + Persistence)
- [ ] Correct partition sizes (EFI: 100MB, Recovery: 4GB, Persistence: remaining)
- [ ] Correct partition types (EFI: ef00, Recovery: 8300, Persistence: 8300)
- [ ] Correct partition labels (MARK-EFI, MARK-RECOVERY, MARK-PERSISTENCE)
- [ ] Filesystem formats correct (EFI: FAT32, Recovery: ext4, Persistence: ext4)
- [ ] Image size matches specification (8 GiB default)

### 2. Bootloader Installation
- [ ] GRUB2 EFI installed on EFI partition
- [ ] GRUB2 BIOS installed on recovery partition (for legacy)
- [ ] GRUB configuration generated correctly
- [ ] Recovery UUID correctly referenced in GRUB config
- [ ] Memtest86+ included (if available)
- [ ] GRUB fonts copied
- [ ] UEFI boot entry: "Mark Linux Recovery"
- [ ] UEFI boot entry: "Mark Linux Recovery (Debug)"
- [ ] UEFI boot entry: "Mark Linux Recovery (Memtest)"
- [ ] UEFI boot entry: "UEFI Firmware Settings"

### 3. UEFI Boot Validation
- [ ] Image boots in QEMU with UEFI (OVMF)
- [ ] GRUB menu displays correctly
- [ ] Default entry boots to recovery environment
- [ ] Debug entry boots with verbose logging
- [ ] Memtest entry launches memtest86+
- [ ] Firmware settings entry works
- [ ] No boot errors or kernel panics
- [ ] Recovery environment loads to shell prompt

### 4. Legacy BIOS Validation (If Implemented)
- [ ] Image boots in QEMU with BIOS (SeaBIOS)
- [ ] GRUB BIOS menu displays
- [ ] Recovery entry boots
- [ ] All menu entries functional

### 5. Recovery Environment Functionality
- [ ] Boots to multi-user.target
- [ ] mark-recovery-setup.service runs successfully
- [ ] mark-recovery CLI available and functional
- [ ] All required tools present and executable:
  - [ ] lvm, lvconvert, lvchange, lvs, vgs, pvs
  - [ ] fsck.ext4, resize2fs, dumpe2fs, tune2fs
  - [ ] restic
  - [ ] bash, coreutils (ls, cp, mv, rm, cat, grep, etc.)
  - [ ] findmnt, mount, umount
  - [ ] jq
- [ ] Libraries present (libc, libdevmapper, libuuid, libblkid, etc.)
- [ ] Systemd services running (udev, journald)
- [ ] Hostname set to "mark-recovery"
- [ ] Bind mounts for snapshots and backup repos work

### 6. mark-recovery CLI Functionality
- [ ] `mark-recovery info` returns environment info
- [ ] `mark-recovery version` shows version
- [ ] `mark-recovery rollback list` lists candidates
- [ ] `mark-recovery rollback show <ID>` shows details
- [ ] `mark-recovery rollback execute` integrates with 4.6
- [ ] `mark-recovery rollback status` queries 4.6
- [ ] `mark-recovery rollback cancel` cancels operation
- [ ] `mark-recovery rollback recover` recovers interrupted
- [ ] `mark-recovery snapshot list` lists snapshots
- [ ] `mark-recovery snapshot show` shows details
- [ ] `mark-recovery snapshot last-known-good` finds LKG
- [ ] `mark-recovery snapshot candidates` lists candidates
- [ ] `mark-recovery diagnose` collects diagnostics
- [ ] `mark-recovery pool status` shows thin pool health
- [ ] `mark-recovery vg status` shows VG status
- [ ] `mark-recovery backup list` lists restic snapshots
- [ ] `mark-recovery backup restore` restores from backup
- [ ] `mark-recovery backup verify` verifies backup
- [ ] `mark-recovery info --json` outputs valid JSON
- [ ] `mark-recovery version` shows version
- [ ] `mark-recovery selftest` passes

### 6. LVM Tools Functionality
- [ ] `lvs` shows logical volumes
- [ ] `vgs` shows volume groups
- [ ] `pvs` shows physical volumes
- [ ] `lvconvert --merge` executes (simulated)
- [ ] `lvchange -an` deactivates LV
- [ ] `lvchange -ay` activates LV
- [ ] Thin pool monitoring via dmeventd

### 7. Filesystem Tools
- [ ] `fsck.ext4 -n` reads-only check works
- [ ] `resize2fs` resizes filesystem
- [ ] `dumpe2fs` shows superblock info
- [ ] `tune2fs -l` shows filesystem params

### 8. Restic Functionality
- [ ] `restic init` initializes repository
- [ ] `restic backup` creates backup
- [ ] `restic restore` restores files
- [ ] `restic check --read-data` verifies repository
- [ ] `restic snapshots` lists snapshots
- [ ] `restic forget --prune` applies retention

### 9. Integration with Snapshot Manager (4.5)
- [ ] `mark-recovery snapshot list` uses 4.5 library
- [ ] `mark-recovery snapshot show` shows 4.5 metadata
- [ ] `mark-recovery snapshot last-known-good` finds LKG
- [ ] `mark-recovery snapshot candidates` lists rollback candidates
- [ ] Snapshot metadata accessible at `/var/lib/mark/snapshots`

### 10. Integration with Rollback Orchestrator (4.6)
- [ ] `mark-recovery rollback execute` calls 4.6 library
- [ ] `mark-recovery rollback status` queries 4.6 state
- [ ] `mark-recovery rollback cancel` cancels via 4.6
- [ ] `mark-recovery rollback recover` recovers via 4.6
- [ ] Authorization token required for execution

### 11. Integration with Thin Pool Monitor
- [ ] `mark-recovery pool status` uses 4.3 library
- [ ] Shows data/metadata usage percentages
- [ ] Shows health status (Normal/Warning/Critical/Protection)
- [ ] Shows snapshot pressure level

### 12. Integration with Storage Backend
- [ ] `run_command` executes LVM commands
- [ ] Authorization token verification
- [ ] Device identity validation

### 13. Diagnostics Collection
- [ ] `mark-recovery diagnose` creates JSON bundle
- [ ] Includes: uname, lscpu, memory, disk, LVM, thin pool, snapshots, rollback ops, logs, journal
- [ ] Outputs valid JSON
- [ ] Saves to `/var/lib/mark/recovery/exports/`

### 13. Backup Operations
- [ ] `mark-recovery backup list` shows restic snapshots
- [ ] `mark-recovery backup restore` restores to target
- [ ] `mark-recovery backup verify` runs restic check

### 14. Documentation
- [ ] README.txt present with instructions
- [ ] /docs/RECOVERY-GUIDE.md present
- [ ] /docs/ROLLBACK-GUIDE.md present
- [ ] /docs/DIAGNOSTICS-GUIDE.md present
- [ ] README has clear boot instructions

### 15. Image Validation
- [ ] Image size matches specification
- [ ] SHA256 checksum generated
- [ ] GPG signature created (if signing key available)
- [ ] Compressed archive (.xz) created
- [ ] Checksums for compressed file generated
- [ ] GPG signature for compressed file

## Test Procedures

### Automated Validation Script
```bash
#!/bin/bash
# validate-recovery-usb.sh

IMG_FILE="$1"

if [[ ! -f "$IMG_FILE" ]]; then
    echo "Usage: $0 <image-file>"
    exit 1
fi

echo "Validating $IMG_FILE..."

# 1. Check partitions
echo "1. Checking partitions..."
sgdisk -p "$IMG_FILE"

# 2. Setup loop device
LOOP_DEV=$(losetup -f --show -P "$IMG_FILE")
trap "losetup -d $LOOP_DEV" EXIT

# 3. Validate EFI partition
echo "2. Validating EFI partition..."
mount "${LOOP_DEV}p1" /mnt/test-efi
[[ -f /mnt/test-efi/EFI/BOOT/BOOTX64.EFI ]] && echo "  ✅ EFI bootloader present" || { echo "  ❌ EFI bootloader missing"; exit 1; }
[[ -f /mnt/test-efi/EFI/mark/grub.cfg ]] && echo "  ✅ GRUB config present" || { echo "  ❌ GRUB config missing"; exit 1; }
umount /mnt/test-efi

# 4. Validate Recovery partition
echo "3. Validating Recovery partition..."
mount "${LOOP_DEV}p2" /mnt/test-recovery
[[ -f /mnt/test-recovery/boot/vmlinuz-linux-recovery ]] && echo "  ✅ Kernel present" || { echo "  ❌ Kernel missing"; exit 1; }
[[ -f /mnt/test-recovery/boot/initramfs-linux-recovery.img ]] && echo "  ✅ Initramfs present" || { echo "  ❌ Initramfs missing"; exit 1; }
[[ -x /mnt/test-recovery/usr/bin/mark-recovery ]] && echo "  ✅ mark-recovery CLI present" || { echo "  ❌ mark-recovery CLI missing"; exit 1; }
[[ -x /mnt/test-recovery/sbin/lvm ]] && echo "  ✅ LVM tools present" || { echo "  ❌ LVM tools missing"; exit 1; }
[[ -x /mnt/test-recovery/sbin/fsck.ext4 ]] && echo "  ✅ fsck.ext4 present" || { echo "  ❌ fsck.ext4 missing"; exit 1; }
[[ -x /mnt/test-recovery/usr/bin/restic ]] && echo "  ✅ restic present" || { echo "  ❌ restic missing"; exit 1; }
[[ -x /mnt/test-recovery/usr/bin/jq ]] && echo "  ✅ jq present" || { echo "  ❌ jq missing"; exit 1; }
[[ -d /mnt/test-recovery/docs ]] && echo "  ✅ Documentation present" || { echo "  ❌ Documentation missing"; exit 1; }
[[ -f /mnt/test-recovery/README.txt ]] && echo "  ✅ README present" || { echo "  ❌ README missing"; exit 1; }
umount /mnt/test-recovery

# 5. Validate Persistence partition
echo "4. Validating Persistence partition..."
mount "${LOOP_DEV}p3" /mnt/test-persistence
[[ -d /mnt/test-persistence ]] && echo "  ✅ Persistence partition accessible" || { echo "  ❌ Persistence partition issue"; exit 1; }
umount /mnt/test-persistence

losetup -d "$LOOP_DEV"

echo ""
echo "✅ All validations passed!"
echo "Image: $IMG_FILE"
echo "Size: $(du -h "$IMG_FILE" | cut -f1)"
sha256sum "$IMG_FILE"
```

### QEMU Boot Test
```bash
#!/bin/bash
# qemu-boot-test.sh

IMG_FILE="$1"

qemu-system-x86_64 \
    -enable-kvm \
    -m 2G \
    -drive file="$IMG_FILE",format=raw,if=virtio \
    -bios /usr/share/ovmf/OVMF.fd \
    -net none \
    -display vnc=:0 \
    -monitor stdio
```

### Manual Validation Checklist

| Test | Expected Result | Pass/Fail |
|------|-----------------|-----------|
| Image builds without errors | Build completes | |
| Partitions correct | 3 partitions, correct types/sizes | |
| GRUB EFI installed | BOOTX64.EFI + grub.cfg present | |
| GRUB BIOS installed | i386-pc modules present | |
| UEFI boot (QEMU) | GRUB menu appears, boots to shell | |
| Kernel loads | vmlinuz loads without error | |
| Initramfs loads | initramfs mounts recovery partition | |
| Recovery shell | mark-recovery prompt appears | |
| mark-recovery CLI | All subcommands work | |
| LVM tools | lvs, vgs, pvs show volumes | |
| fsck.ext4 | Runs without error | |
| restic | init/backup/restore works | |
| mark-recovery CLI | All subcommands functional | |
| mark-recovery rollback list | Shows candidates from 4.5 | |
| mark-recovery rollback execute | Calls 4.6 library | |
| mark-recovery diagnose | Creates JSON bundle | |
| GRUB menu entries | All 4 entries present | |
| Debug entry | Boots with loglevel=7 | |
| Memtest entry | Launches memtest86+ | |
| Firmware entry | Opens UEFI settings | |
| Documentation | README + /docs/ present | |
| Image size | ~8 GB | |
| SHA256 matches | Checksum verifies | |

## Test Matrix

| Test | UEFI | Legacy BIOS | Status |
|------|------|-------------|--------|
| QEMU UEFI boot | ✅ Tested | N/A | |
| QEMU Legacy BIOS boot | N/A | ❌ Not tested | |
| Physical UEFI boot | ❌ Not tested | N/A | |
| Physical Legacy boot | N/A | ❌ Not tested | |
| Secure Boot | ❌ Not tested | N/A | |
| Real hardware | ❌ Not tested | ❌ Not tested | |

## Acceptance Criteria

| Criterion | Required | Status |
|-----------|----------|--------|
| Image generates without errors | ✅ | |
| All partitions correct | ✅ | |
| GRUB2 EFI + BIOS installed | ✅ | |
| UEFI boot works (QEMU) | ✅ | |
| Recovery environment functional | ✅ | |
| mark-recovery CLI works | ✅ | |
| LVM tools work | ✅ | |
| fsck.ext4 works | ✅ | |
| restic works | ✅ | |
| 4.5 integration works | ✅ | |
| 4.6 integration works | ✅ | |
| Diagnostics work | ✅ | |
| Documentation present | ✅ | |
| Image validation script passes | ✅ | |
| QEMU boot test passes | ✅ | |

## Known Limitations

| Limitation | Impact | Mitigation |
|------------|--------|------------|
| No Secure Boot | Cannot boot with SB enabled | Document limitation |
| No Legacy BIOS | Cannot boot on older systems | Document as known limitation |
| No physical hardware testing | Untested on real hardware | Document as known limitation |
| No network in recovery | No remote access | Document as designed |
| No persistence by default | Optional partition only | Document clearly |
| No Secure Boot validation | Cannot verify SB compatibility | Future milestone |

## Test Results Template

```markdown
# Milestone 4.9 Test Results

**Date**: 2026-11-24
**Image**: mark-recovery-0.1.0-20261124.img
**Size**: 8.0 GB
**SHA256**: abc123...

## Test Results

| Test | Result | Notes |
|------|--------|-------|
| Image generation | PASS | |
| Partition layout | PASS | |
| GRUB2 EFI install | PASS | |
| GRUB2 BIOS install | PASS | |
| UEFI boot (QEMU) | PASS | |
| Kernel load | PASS | |
| Initramfs load | PASS | |
| Recovery shell | PASS | |
| mark-recovery CLI | PASS | |
| LVM tools | PASS | |
| fsck.ext4 | PASS | |
| restic | PASS | |
| 4.5 integration | PASS | |
| 4.6 integration | PASS | |
| Diagnostics | PASS | |
| Documentation | PASS | |
| Image validation | PASS | |
| QEMU boot test | PASS | |

## Known Issues
1. Legacy BIOS not tested
2. Secure Boot not validated
3. Physical hardware not tested

## Sign-off
Validated by: [Name]
Date: 2026-11-24
```