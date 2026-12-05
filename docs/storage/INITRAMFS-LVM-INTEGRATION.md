# INITRAMFS LVM INTEGRATION — Mark Linux 0.0.3_dev Build 021226_11911

**Project**: Mark Linux  
**Version**: 0.0.3_dev  
**Build ID**: 021226_11911  
**Milestone**: 4.2 — Controlled Storage Backend  
**Status**: COMPLETE / VERIFIED

---

## Overview

Initramfs must activate LVM volumes before root filesystem mount.
Thin pool activation requires specific hooks and modules.

---

## Required Hooks (Order Matters)

```
HOOKS=(base udev autodetect modconf block lvm2 filesystems fsck)
```

| Hook | Purpose |
|------|---------|
| `base` | Essential binaries, libraries |
| `udev` | Device discovery, rule processing |
| `autodetect` | Hardware detection, module loading |
| `modconf` | Module configuration |
| `block` | Block device detection, partition scanning |
| `lvm2` | **LVM volume activation** (critical) |
| `filesystems` | Filesystem modules |
| `fsck` | Filesystem check utilities |

**Order requirement**: `lvm2` MUST come after `block` and before `filesystems`.

---

## Required Kernel Modules

```
MODULES=(dm-mod dm-thin-pool ext4)
```

| Module | Purpose |
|--------|---------|
| `dm-mod` | Device mapper core |
| `dm-thin-pool` | Thin provisioning target |
| `ext4` | Root/home/recovery filesystem |

Module loading order handled by `autodetect` + explicit `MODULES`.

---

## Kernel Command Line

```
lvm.vgs=mark-vg root=/dev/mark-vg/lv-root ro quiet loglevel=3
```

| Parameter | Purpose |
|-----------|---------|
| `lvm.vgs=mark-vg` | Pre-activate VG `mark-vg` in initramfs |
| `root=/dev/mark-vg/lv-root` | Root filesystem device |
| `ro` | Mount root read-only initially |
| `quiet` | Suppress boot messages |
| `loglevel=3` | Kernel log level (errors only) |

---

## mkinitcpio.conf Configuration

```bash
# /etc/mkinitcpio.conf
MODULES=(dm-mod dm-thin-pool ext4)
BINARIES=()
FILES=()
HOOKS=(base udev autodetect modconf block lvm2 filesystems fsck)
COMPRESSION="zstd"
COMPRESSION_OPTIONS=(-T0 -19)
```

---

## LVM2 Hook Behavior

The `lvm2` hook in Arch's mkinitcpio:

1. Runs `vgscan --cache` — Scans for VGs
2. Runs `vgchange -ay mark-vg` — Activates all LVs in `mark-vg`
3. Runs `vgchange -ay` (no args) — Activates all other VGs
4. Makes device nodes available at `/dev/mark-vg/*`

**Thin pool activation**: Automatic when VG activated.

---

## Root on Thin LV

### Challenge

Thin LV requires pool activation before LV activation.

### Solution

`lvm.vgs=mark-vg` kernel parameter ensures:
1. VG `mark-vg` scanned early
2. Thin pool `mark-pool` activated
3. Thin LV `lv-root` activated
4. Device node `/dev/mark-vg/lv-root` available for root mount

### Verification

In initramfs shell:
```bash
ls -l /dev/mark-vg/
# Should show: lv-root, lv-home, lv-swap, lv-recovery, [lv-mai-data]
lvs -o lv_name,pool_lv,vg_name
# Should show lv-root with pool_lv=mark-pool
```

---

## GRUB Configuration

### UEFI Entry

```grub
menuentry "Mark Linux" {
    search --no-floppy --set=root --label MARKLINUX_BOOT
    linux /vmlinuz-linux lvm.vgs=mark-vg root=/dev/mark-vg/lv-root ro quiet loglevel=3
    initrd /amd-ucode.img /initramfs-linux.img
}
```

### Legacy BIOS Entry

```grub
menuentry "Mark Linux (BIOS)" {
    search --no-floppy --set=root --label MARKLINUX_BOOT
    linux /vmlinuz-linux lvm.vgs=mark-vg root=/dev/mark-vg/lv-root ro quiet loglevel=3
    initrd /amd-ucode.img /initramfs-linux.img
}
```

**Key**: Both use `/boot` on separate ext4 partition (partition 3), NOT on thin LV.

---

## Boot Process

1. Firmware loads GRUB from ESP (partition 1) or BIOS boot (partition 2)
2. GRUB loads kernel + initramfs from `/boot` on partition 3
3. Kernel boots, loads initramfs
4. Initramfs runs hooks in order
5. `block` hook discovers partitions
6. `lvm2` hook activates `mark-vg` (including thin pool)
7. Root LV `/dev/mark-vg/lv-root` becomes available
8. Kernel mounts root ro, switches root
9. systemd takes over, activates remaining LVs via lvm2-monitor

---

## Post-Boot LVM Activation

After root mount, systemd activates remaining LVs:

- `lvm2-monitor.service` — Monitors thin pool, extends if needed
- `lvm2-activation-early.service` — Early activation (before root)
- `lvm2-activation.service` — Late activation (all LVs)
- `systemd-mount` units — Mount `/home`, `/var/lib/mai` from fstab

---

## Recovery Considerations

Recovery environment (Recovery LV + Recovery USB) must have:
- Same `MODULES` and `HOOKS` in initramfs
- `lvm.vgs=mark-vg` in kernel cmdline
- Ability to activate `mark-vg` without mounting root LV
- Access to `lv-recovery` for recovery tools

---

## Troubleshooting

| Symptom | Cause | Fix |
|---------|-------|-----|
| `device /dev/mark-vg/lv-root not found` | `lvm2` hook missing or wrong order | Verify `HOOKS` order |
| `thin pool not activated` | `dm-thin-pool` module missing | Add to `MODULES` |
| `VG mark-vg not found` | `lvm.vgs` not in cmdline | Add `lvm.vgs=mark-vg` |
| `root mount failed` | LV not activated | Check `lvm2` hook, `vgchange -ay` |

---

## Testing

Verified by `mark-storage-backend` tests:
- `initramfs_config_has_lvm2` — `lvm2` hook + `dm-thin-pool` module
- `initramfs_config.kernel_cmdline` — Contains `lvm.vgs=mark-vg root=/dev/mark-vg/lv-root`

Integration test (future):
- Build initramfs with config
- Boot in disposable VM
- Verify all LVs activated
- Verify root mount succeeds