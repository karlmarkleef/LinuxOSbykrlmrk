# Recovery Boot Integration (Milestone 4.7)

## Overview

This document describes the boot integration for the Recovery LV, enabling users to boot into the recovery environment from the system firmware (UEFI/BIOS) or bootloader (GRUB2).

## Current Status

> **Status**: NOT YET IMPLEMENTED
> 
> The Recovery LV exists and the recovery environment is functional when manually booted, but **automatic boot integration has NOT been implemented or validated**.
> 
> Users must currently boot the recovery environment manually via:
> - External boot media (USB) with recovery initramfs
> - Manual GRUB2 command line entry
> - Manual kernel/initramfs specification

## Planned Architecture

### Boot Components

```
┌─────────────────────────────────────────────────────────────┐
│                    UEFI/BIOS Firmware                       │
└─────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────┐
│                    Bootloader (GRUB2)                       │
│  ┌─────────────────────────────────────────────────────┐   │
│  │ Mark Linux (default)                                │   │
│  │ Mark Linux Recovery          ◄── NEW ENTRY          │   │
│  │ Mark Linux (fallback)                                 │   │
│  │ UEFI Firmware Settings                                │   │
│  └─────────────────────────────────────────────────────┘   │
└─────────────────────────────────────────────────────────────┘
                              │
              ┌───────────────┴───────────────┐
              ▼                               ▼
    ┌─────────────────────┐         ┌─────────────────────┐
    │ Main System Kernel  │         │ Recovery Kernel     │
    │ /boot/vmlinuz-linux │         │ /boot/vmlinuz-recovery│
    └─────────────────────┘         └─────────────────────┘
              │                               │
              ▼                               ▼
    ┌─────────────────────┐         ┌─────────────────────┐
    │ Main Initramfs      │         │ Recovery Initramfs  │
    │ (standard modules)  │         │ (recovery modules)  │
    └─────────────────────┘         └─────────────────────┘
              │                               │
              ▼                               ▼
    ┌─────────────────────┐         ┌─────────────────────┐
    │ lv-root (thin)      │         │ lv-recovery (thick) │
    │ ext4                │         │ ext4                │
    └─────────────────────┘         └─────────────────────┘
```

### Kernel & Initramfs

#### Main System
- **Kernel**: `/boot/vmlinuz-linux`
- **Initramfs**: `/boot/initramfs-linux.img`
- **Modules**: Standard (storage, filesystem, network, etc.)

#### Recovery
- **Kernel**: `/boot/vmlinuz-linux-recovery` (same kernel, different cmdline)
- **Initramfs**: `/boot/initramfs-linux-recovery.img`
- **Modules**: LVM2, ext4, dm-mod, dm-thin-pool, dm-snapshot, restic, cryptsetup (optional)

### GRUB2 Configuration

#### /etc/grub.d/40_mark_recovery
```bash
#!/bin/bash
# /etc/grub.d/40_mark_recovery
# Auto-generated recovery menu entry

cat << 'EOF'
menuentry 'Mark Linux Recovery' --class mark --class gnu-linux --class gnu --class os {
    load_video
    set gfxpayload=keep
    insmod gzio
    insmod part_gpt
    insmod ext2
    
    # Find recovery LV
    search --no-floppy --fs-uuid --set=root RECOVERY_UUID
    
    echo 'Loading Mark Linux Recovery...'
    linux /vmlinuz-linux-recovery root=UUID=RECOVERY_UUID rw \
        recovery=1 \
        rootflags=defaults,noatime \
        quiet loglevel=3
    initrd /initramfs-linux-recovery.img
}
EOF
```

#### Kernel Command Line Parameters
```
# Recovery kernel cmdline
recovery=1                          # Enable recovery mode
root=UUID=<recovery-uuid>           # Recovery LV UUID
rw                                  # Read-write root
rootflags=defaults,noatime          # Mount options
quiet loglevel=3                    # Reduced verbosity
module_blacklist=nouveau            # Optional: avoid GPU drivers
```

### EFI System Partition Layout

```
EFI System Partition (FAT32)
├── EFI/
│   ├── BOOT/
│   │   └── BOOTX64.EFI           # Fallback bootloader
│   ├── mark/
│   │   ├── grubx64.efi           # GRUB2 EFI binary
│   │   ├── grub.cfg              # GRUB config
│   │   ├── fonts/                # GRUB fonts
│   │   ├── themes/               # GRUB themes
│   │   └── locale/               # GRUB locales
│   └── Microsoft/                # Windows Boot Manager (untouched)
```

### Recovery Initramfs Generation

#### mkinitcpio Hook: mark-recovery
```bash
# /usr/lib/initcpio/install/mark-recovery
build() {
    add_module dm-mod
    add_module dm-thin-pool
    add_module dm-snapshot
    add_module ext4
    
    add_binary "/sbin/lvm"
    add_binary "/sbin/fsck.ext4"
    add_binary "/sbin/fsck"
    add_binary "/usr/bin/restic"
    add_binary "/usr/bin/jq"
    
    add_file "/usr/lib/mark/recovery/setup.sh" "/usr/lib/mark/recovery/setup.sh"
    add_file "/usr/lib/mark/recovery/rollback.sh" "/usr/lib/mark/recovery/rollback.sh"
    add_file "/usr/lib/mark/recovery/diagnose.sh" "/usr/lib/mark/recovery/diagnose.sh"
    
    add_runscript
}

help() {
    cat <<EOF
Mark Linux Recovery hook - includes LVM2, ext4 tools, and recovery scripts
EOF
}
```

#### mkinitcpio.conf.d/mark-recovery.conf
```bash
# /etc/mkinitcpio.d/mark-recovery.conf
HOOKS=(base udev autodetect modconf block lvm2 filesystems keyboard fsck mark-recovery)
COMPRESSION="zstd"
MODULES=(ext4 dm-mod dm-thin-pool dm-snapshot)
BINARIES=(/sbin/lvm /sbin/fsck.ext4 /usr/bin/restic /usr/bin/jq)
FILES=(/etc/lvm/lvm.conf /etc/mark/recovery.toml)
```

## UEFI vs Legacy BIOS Support

### UEFI (Implemented)
- GRUB2 EFI binary (`grubx64.efi`)
- Secure Boot compatible (shim required)
- EFI variables for boot order
- Secure Boot shim (shimx64.efi + mmx64.efi)

### Legacy BIOS (Not Implemented)
> **Status**: NOT IMPLEMENTED
> 
> Legacy BIOS boot requires:
> - GRUB2 BIOS installation (`grub-install --target=i386-pc`)
> - MBR partitioning (or hybrid GPT/MBR)
> - Core.img embedding
> - Different initramfs handling

## Implementation Checklist

### Phase 1: Kernel & Initramfs (Required)
- [ ] Create `vmlinuz-linux-recovery` symlink to main kernel
- [ ] Create `mkinitcpio` hook for recovery (`mark-recovery`)
- [ ] Add recovery modules to `mkinitcpio.conf`
- [ ] Generate `initramfs-linux-recovery.img`
- [ ] Test initramfs boots to recovery shell

### Phase 2: GRUB2 Integration (Required)
- [ ] Add GRUB2 menu entry (`/etc/grub.d/40_mark_recovery`)
- [ ] Configure recovery kernel cmdline
- [ ] Set recovery LV UUID in GRUB config
- [ ] Regenerate `grub.cfg` (`grub-mkconfig -o /boot/grub/grub.cfg`)
- [ ] Test GRUB menu shows recovery entry

### Phase 3: UEFI Integration (Required)
- [ ] Ensure GRUB2 EFI binary installed
- [ ] Verify Secure Boot compatibility
- [ ] Test UEFI boot order includes recovery
- [ ] Verify fallback to main system works

### Phase 4: Recovery Initramfs Content (Required)
- [ ] Add LVM2, ext4, dm-thin-pool modules
- [ ] Add static binaries: lvm, fsck.ext4, restic, jq
- [ ] Add recovery scripts (rollback.sh, diagnose.sh)
- [ ] Add recovery systemd units
- [ ] Test initramfs boots to recovery environment

### Phase 5: Validation (Required)
- [ ] Boot main system - verify normal operation
- [ ] Select "Mark Linux Recovery" in GRUB - verify boot
- [ ] Verify recovery environment loads
- [ ] Test mark-recovery CLI works
- [ ] Test rollback execution from recovery
- [ ] Test diagnostics collection

### Phase 6: UEFI Secure Boot (Optional)
- [ ] Sign GRUB2 EFI binary with MOK
- [ ] Enroll MOK in UEFI
- [ ] Verify Secure Boot + Recovery works

### Phase 7: Legacy BIOS (Future)
- [ ] GRUB2 i386-pc installation
- [ ] MBR/hybrid partitioning
- [ ] Test Legacy BIOS boot

### Phase 8: Documentation (Required)
- [ ] User guide: How to boot recovery
- [ ] Developer guide: Customizing recovery
- [ ] Troubleshooting guide

## Kernel Command Line Reference

### Main System
```
root=UUID=<root-uuid> rw rootflags=defaults,noatime quiet loglevel=3
```

### Recovery
```
recovery=1 root=UUID=<recovery-uuid> rw rootflags=defaults,noatime quiet loglevel=3
```

### Recovery with Debug
```
recovery=1 root=UUID=<recovery-uuid> rw rootflags=defaults,noatime loglevel=7 debug
```

## GRUB2 Variables

| Variable | Main System | Recovery |
|----------|-------------|----------|
| `root` | Root LV UUID | Recovery LV UUID |
| `kernel` | `/vmlinuz-linux` | `/vmlinuz-linux-recovery` |
| `initrd` | `/initramfs-linux.img` | `/initramfs-linux-recovery.img` |
| `cmdline` | Standard | `recovery=1` + standard |

## Testing Matrix

| Scenario | UEFI | Legacy BIOS | Status |
|----------|------|-------------|--------|
| Main system boot | ✅ Planned | ❌ Not planned | |
| Recovery boot | ✅ Planned | ❌ Not planned | |
| Secure Boot | ✅ Planned | N/A | |
| GRUB fallback | ✅ Planned | ❌ Not planned | |
| Recovery env functional | ✅ Planned | ❌ Not planned | |
| Rollback from recovery | ✅ Planned | ❌ Not planned | |
| Diagnostics from recovery | ✅ Planned | ❌ Not planned | |

## Security Considerations

1. **No password on recovery entry** - Physical access required
2. **Authorization token required** - For rollback execution
3. **No network in recovery** - No remote attack surface
4. **No SSH** - No remote access
5. **Read-only root mount** - Default in recovery
5. **Audit logging** - All recovery actions journaled

## Limitations

1. **No independent boot validation** - Not yet tested on real hardware
2. **Legacy BIOS not supported** - UEFI only
3. **No Secure Boot validation** - Shim signing not implemented
4. **No automated testing** - Manual validation required
5. **No rollback from recovery tested** - End-to-end not verified

## Future Work

- Automated boot testing in CI
- Legacy BIOS support
- Secure Boot validation
- Automated recovery testing in CI
- Network boot (PXE) support
- TPM-backed recovery keys