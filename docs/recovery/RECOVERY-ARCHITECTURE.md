# Recovery LV Architecture (Milestone 4.7)

## Overview

The Recovery LV provides an independent recovery environment for Mark Linux, separate from the main root filesystem. It enables system recovery, rollback operations, and diagnostics when the main system is unbootable.

## Approved Specification

| Parameter | Value |
|-----------|-------|
| VG | mark-vg |
| LV | lv-recovery |
| Filesystem | ext4 |
| Default Size | 8 GiB |
| Minimum Constrained Size | 4 GiB |

## Architecture

### Volume Layout

```
mark-vg
├── lv-root (thin)          # Main root filesystem
├── lv-home (thin)          # User data
├── lv-swap (thin)          # Swap
├── lv-mai-data (thick)     # MAI data (separate from root)
├── lv-recovery (thick)     # Recovery environment (THIS LV)
└── mark-pool (thin pool)   # Thin pool for thin LVs
```

### Recovery Environment Contents

```
lv-recovery (ext4, 8 GiB)
├── /boot/                    # Recovery kernel + initramfs
├── /recovery/                # Recovery scripts and tools
│   ├── rollback.sh           # Rollback execution script
│   ├── diagnose.sh           # Diagnostic collection
│   ├── backup-restore.sh     # Restic backup/restore
│   └── export-metadata.sh    # Export recovery metadata
├── /tools/                   # Static binaries
│   ├── lvm2                  # LVM tools
│   ├── e2fsprogs             # ext4 tools (fsck, resize2fs)
│   ├── cryptsetup            # LUKS support (future)
│   ├── restic                # Backup tool
│   ├── jq                    # JSON processing
│   └── bash                  # Shell
├── /lib/                     # Required libraries
├── /etc/                     # Minimal config
│   ├── fstab                 # Recovery mount points
│   ├── lvm.conf              # LVM config
│   └── resolv.conf           # DNS (minimal)
└── /var/lib/mark/recovery/   # Recovery state
    ├── operations/           # Rollback operation state
    ├── journal/              # Operation journal
    └── exports/              # Exported recovery metadata
```

## Requirements

### Independence from Main System
- Recovery LV is **thick provisioned** (not thin)
- Separate ext4 filesystem from root
- No dependency on root LV being healthy
- Separate kernel/initramfs in `/boot` partition

### Minimal systemd Environment
- systemd init with minimal unit set
- `systemd-udevd` for device management
- `systemd-journald` for logging
- No graphical target, no network target by default

### LVM2 Support
- Full `lvm2` package with `lvconvert`, `lvchange`, `lvs`, `vgs`
- `dmeventd` for thin pool monitoring
- LVM config optimized for recovery (`/etc/lvm/lvm.conf`)

### ext4 Diagnostic Tools
- `fsck.ext4` for filesystem verification
- `resize2fs` for filesystem resize
- `tune2fs` for filesystem parameter tuning
- `dumpe2fs` for superblock inspection

### Mark Recovery Interface
- CLI tool: `mark-recovery` with subcommands
- Integration with Snapshot Manager (4.5) via library
- Integration with Rollback Orchestrator (4.6) via library
- JSON output for automation

### Snapshot Inventory
- List all snapshots from `/var/lib/mark/snapshots/`
- Filter by kind, state, health, time
- Show rollback candidates

### LastKnownGood Discovery
- Auto-detect LastKnownGood snapshot
- Verify health and consistency
- Show promotion path

### Recovery Health Status
- Thin pool health and pressure
- VG reserve status
- Snapshot health summary
- Disk space availability

### MAI Data Separation
- Verify MAI data LV exists and is thick
- Exclude MAI data from root rollback
- MAI checkpoint status integration

### Recovery Logs & Diagnostic Export
- Structured logging to `/var/log/mark/recovery/`
- `mark-recovery export-diagnostics` → JSON bundle
- Includes: journal, snapshot inventory, thin pool status, VG status, fsck results

## Boot Integration

### Current Status: NOT YET IMPLEMENTED
> **Warning**: Independent bootability has NOT been implemented or validated.
> Recovery LV currently requires manual boot via external media or manual GRUB entry.

### Future Boot Integration (Post 4.7)
- GRUB2 menu entry for "Mark Linux Recovery"
- Separate initramfs with recovery modules
- Kernel command line: `recovery=1`
- Automatic recovery environment detection

## Implementation Plan

### Phase 1: LV Creation & Filesystem (Current)
- [ ] Create `lv-recovery` as thick LV in `mark-vg`
- [ ] Format as ext4 with label `MARK-RECOVERY`
- [ ] Mount at `/mnt/recovery` during build
- [ ] Install base recovery filesystem structure

### Phase 2: Tool Installation
- [ ] Static LVM2 build
- [ ] Static e2fsprogs (fsck.ext4, resize2fs, dumpe2fs)
- [ ] Static restic binary
- [ ] Minimal bash + coreutils
- [ ] Required shared libraries

### Phase 3: Recovery Scripts
- [ ] `rollback.sh` - Execute rollback via 4.6 library
- [ ] `diagnose.sh` - Collect diagnostics
- [ ] `backup-restore.sh` - Restic integration
- [ ] `export-metadata.sh` - Export recovery metadata

### Phase 4: Boot Integration (Future)
- [ ] Recovery kernel + initramfs in `/boot`
- [ ] GRUB2 menu entry
- [ ] Recovery kernel cmdline parameters

### Phase 5: Testing & Validation
- [ ] Boot recovery from USB
- [ ] Test rollback from recovery environment
- [ ] Test diagnostics collection
- [ ] Test backup/restore from recovery

## Security

- Recovery environment runs as root (required for LVM)
- No network services by default
- No SSH server by default
- Read-only mount of root LV by default
- Authorization token required for rollback execution

## Size Justification

| Component | Estimated Size |
|-----------|----------------|
| Kernel + initramfs | ~100 MiB |
| Recovery tools (static) | ~200 MiB |
| Scripts & configs | ~10 MiB |
| Logs & state | ~100 MiB |
| Buffer for growth | ~200 MiB |
| **Total** | **~610 MiB** |
| **With 10x buffer** | **~6 GiB** |
| **Default (8 GiB)** | **Comfortable margin** |

Minimum 4 GiB allows for:
- Minimal toolset (~300 MiB)
- Logs and state (~100 MiB)
- Small buffer (~100 MiB)

## Testing Requirements

### Unit Tests
- [ ] LV creation with correct parameters
- [ ] Filesystem creation and mounting
- [ ] Tool availability verification
- [ ] Script syntax validation

### Integration Tests
- [ ] Create recovery LV during allocation
- [ ] Mount recovery LV from main system
- [ ] Execute recovery scripts from main system
- [ ] Verify tool availability

### Validation Tests (Post 4.7)
- [ ] Boot recovery environment from USB
- [ ] Execute rollback from recovery
- [ ] Collect diagnostics from recovery
- [ ] Restore backup from recovery

## Limitations

1. **No independent boot yet** - Requires manual GRUB entry or external media
2. **No network in recovery** - No SSH, no remote access
3. **No GUI** - CLI only
4. **Single recovery LV** - No redundancy
4. **No encryption yet** - LUKS support planned for future

## Future Enhancements

- LUKS encryption for recovery LV
- Network boot (PXE) support
- TPM-backed recovery keys
- Automated recovery LV health monitoring
- Multiple recovery LV redundancy