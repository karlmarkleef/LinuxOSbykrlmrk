# FSTAB GENERATION — Mark Linux 0.0.3_dev Build 021226_11911

**Project**: Mark Linux  
**Version**: 0.0.3_dev  
**Build ID**: 021226_11911  
**Milestone**: 4.2 — Controlled Storage Backend  
**Status**: COMPLETE / VERIFIED

---

## Overview

Fstab is generated from verified filesystem UUIDs after formatting.
Uses stable UUID identifiers, never unstable device paths (`/dev/sdX`).

---

## Generation Process

1. **Format filesystems** — `mkfs.fat`, `mkfs.ext4`, `mkswap`
2. **Read UUIDs** — `blkid -s UUID -o value <device>`
3. **Generate entries** — UUID + mount point + fstype + options
4. **Validate syntax** — `mount -a -f` dry-run

---

## Fstab Structure

```
# <fs>       <mount>   <type>    <options>           0      1
UUID=<esp-uuid>     /efi      vfat    umask=0077,noatime      0      2
UUID=<boot-uuid>    /boot     ext4    defaults,noatime        0      2
UUID=<root-uuid>    /         ext4    defaults,noatime        0      1
UUID=<home-uuid>    /home     ext4    defaults,noatime        0      2
UUID=<swap-uuid>    none      swap    sw                      0      0
UUID=<mai-uuid>     /var/lib/mai ext4  defaults,noatime      0      2  # optional
```

---

## Mount Options

| Filesystem | Options | Rationale |
|------------|---------|-----------|
| vfat (ESP) | `umask=0077,noatime` | Secure permissions, no atime updates |
| ext4 (boot) | `defaults,noatime` | Standard, no atime |
| ext4 (root) | `defaults,noatime` | Standard, no atime |
| ext4 (home) | `defaults,noatime` | Standard, no atime |
| ext4 (MAI) | `defaults,noatime` | Standard, no atime |
| swap | `sw` | Standard swap options |

- `noatime` — Disables access time updates (performance + SSD wear)
- `defaults` — `rw,suid,dev,exec,auto,nouser,async`
- `umask=0077` — Owner-only access on FAT32
- `0 1` — Root fsck pass 1 (first)
- `0 2` — Other ext4 fsck pass 2
- `0 0` — No fsck for vfat, swap

---

## UUID Resolution

At execution time, after formatting:

```bash
# EFI
ESP_UUID=$(blkid -s UUID -o value /dev/disk/by-partlabel/MarkLinux-ESP)

# /boot
BOOT_UUID=$(blkid -s UUID -o value /dev/disk/by-partlabel/MarkLinux-Boot)

# Root
ROOT_UUID=$(blkid -s UUID -o value /dev/mark-vg/lv-root)

# Home
HOME_UUID=$(blkid -s UUID -o value /dev/mark-vg/lv-home)

# Swap
SWAP_UUID=$(blkid -s UUID -o value /dev/mark-vg/lv-swap)

# Recovery
RECOVERY_UUID=$(blkid -s UUID -o value /dev/mark-vg/lv-recovery)

# MAI (if enabled)
MAI_UUID=$(blkid -s UUID -o value /dev/mark-vg/lv-mai-data)
```

---

## Preview Mode

`StorageExecutionPlan.fstab_preview` contains UUID placeholders:

```
UUID=<ESP-UUID>     /efi      vfat    umask=0077,noatime      0      2
UUID=<BOOT-UUID>    /boot     ext4    defaults,noatime        0      2
UUID=<ROOT-UUID>    /         ext4    defaults,noatime        0      1
UUID=<HOME-UUID>    /home     ext4    defaults,noatime        0      2
UUID=<SWAP-UUID>    none      swap    sw                      0      0
UUID=<MAI-UUID>     /var/lib/mai ext4  defaults,noatime      0      2  # if MAI
```

Allows user review before installation.

---

## Validation

After generation, fstab is validated:

```bash
# Syntax check
mount -f -a -T /target/etc/fstab

# No duplicate mount points
# No missing required entries (/, /boot, /efi, swap)
# All UUIDs resolvable after formatting
```

---

## Integration with Installer

Python installer (`installer/core/install.py`) generates final fstab:

```python
def render_fstab(root_uuid, esp_uuid, root_filesystem, swap_uuid):
    lines = ["# <fs>       <mount>   <type>    <options>           0      1"]
    if swap_uuid:
        lines.append(f"UUID={swap_uuid}\tnone\tswap\tsw\t0\t0")
    lines.append(f"UUID={root_uuid}\t/\t{root_filesystem}\tdefaults,noatime\t0\t1")
    lines.append(f"UUID={esp_uuid}\t/boot\tvfat\tumask=0077,noatime\t0\t2")
    return "\n".join(lines) + "\n"
```

Extended for Mark Linux to include:
- `/home` (lv-home)
- `/var/lib/mai` (lv-mai-data, optional)
- `/efi` on ESP (not `/boot` on ESP)

---

## Mount Order

fstab order matches `MountPlan`:
1. `/` (root) — pass 1
2. `/boot` — pass 2
3. `/efi` — pass 2 (no fsck)
4. `/home` — pass 2
5. `/var/lib/mai` — pass 2 (if MAI)
6. swap — no pass

---

## Recovery Considerations

- Recovery LV (`lv-recovery`) NOT in fstab
- Mounted manually during recovery operations
- Prevents accidental modification of recovery environment

---

## MAI Integration

When `mai_enabled = true`:
- Additional ext4 LV: `lv-mai-data`
- Mount point: `/var/lib/mai`
- Added to fstab with UUID
- MAI startup checks for mount availability
- If unavailable → MAI fails closed (no shadow data under root)

---

## Testing

Verified by `mark-storage-backend` tests:
- `fstab_preview_generated` — Contains UUID placeholders, swap
- `mount_plan_ordering` — Correct mount sequence
- `filesystem_layout_mount_points` — All mount points defined