# MAI M3.17.2 — Root Cause Analysis

**Status:** COMPLETE  
**Date:** 2026-11-21  
**VM:** `marklinux-main` (`H:\LinuxOSbykrlmrk\MAI/VMs/marklinux-main/marklinux-main.vmx`)

---

## 1. Symptom

The VM boots into systemd emergency mode with the message:
```
Timed out waiting for device /dev/sda2
Dependency failed for /sysroot
Dependency failed for Initrd Root File System
Dependency failed for Mountpoints Configured in the Real Root
Dependency failed for Initrd Root Device
You are in emergency mode.
```

The initramfs loads but cannot find or mount the root filesystem on `/dev/sda2`.

---

## 2. Hypothesis Evaluation

### Hypothesis A — VMware SCSI Controller Mismatch

**Status: CONFIRMED as contributing factor**

| Check | Result |
|-------|--------|
| VMX controller | `scsi0.virtualDev = "lsilogic"` (LSI Logic SCSI) |
| Required Linux driver | `mptspi` (Fusion-MPT SCSI Parallel Interface) |
| mkinitcpio.conf MODULES | `MODULES=(mptsas)` — WRONG: `mptsas` is for Fusion SAS, not SPI SCSI |
| `mptspi` in EFI initramfs | **MISSING** |
| `mptspi` in root initramfs | Present |

The VMware `lsilogic` virtual controller emulates the LSI Logic 53C1030 Ultra320 SCSI controller. The Linux driver for this is `mptspi`, not `mptsas`. The initramfs on the EFI partition does not include `mptspi`.

### Hypothesis B — Initramfs Content (ROOT CAUSE)

**Status: CONFIRMED as PRIMARY root cause**

| Check | Result |
|-------|--------|
| Bootloader | systemd-boot loads from EFI System Partition |
| Boot entry paths | `linux /vmlinuz-linux` → `/boot/efi/vmlinuz-linux` (ESP) |
| EFI initramfs date | Nov 20 22:55 |
| Root initramfs date | Nov 21 11:15 |
| EFI initramfs `mptspi` | **MISSING** |
| Root initramfs `mptspi` | Present |

**The systemd-boot bootloader loads kernel and initramfs from the EFI System Partition (ESP), not from the root partition's `/boot/` directory.** When `mkinitcpio` was run on the root partition, it regenerated `/boot/initramfs-linux.img` with the correct `mptspi` driver, but did NOT update the copy on the EFI partition. The bootloader continues to load the old EFI initramfs from Nov 20, which lacks the SCSI driver.

This is confirmed by:
1. Two sets of kernel/initramfs exist with different timestamps
2. The EFI initramfs lacks `mptspi`, `mptsas`, `mptscsih`, `scsi_mod`, `sd_mod`
3. The root initramfs includes all required drivers
4. systemd-boot entry paths (`linux /vmlinuz-linux`, `initrd /initramfs-linux.img`) are relative to ESP root

### Hypothesis C — Kernel and Module Compatibility

**Status: RULED OUT**

Both initramfs images are for kernel `7.3.5-arch1-1`. The root partition has modules for `7.3.5-arch1-1`. The kernel and initramfs versions match.

### Hypothesis D — Root Identifier Mismatch

**Status: RULED OUT as primary cause**

The fstab and bootloader both use `UUID=4a608b4b-de6b-4f13-ba73-a635909d6e0a` and `root=/dev/sda2`. The partition exists on the virtual disk. The issue is not the identifier — it's that the SCSI controller driver is missing from the initramfs, so the disk is never detected in the first place.

### Hypothesis E — Virtual Disk or Filesystem Problem

**Status: RULED OUT**

The virtual disk is readable. Partition table is GPT and intact. Root partition `/dev/nbd0p2` exists with btrfs filesystem. Filesystem was mounted read-only successfully from WSL2. No filesystem corruption detected.

---

## 3. Root Cause Summary

**PRIMARY ROOT CAUSE:** The EFI System Partition's initramfs (`/boot/efi/initramfs-linux.img`, dated Nov 20 22:55) does not include the `mptspi` SCSI driver required for VMware's LSI Logic virtual SCSI controller. systemd-boot loads kernel and initramfs from the ESP, not from the root partition's `/boot/`. When `mkinitcpio` regenerated the initramfs on the root partition (Nov 21 11:15), the ESP copy was not updated.

**CONTRIBUTING FACTOR:** `mkinitcpio.conf` specifies `MODULES=(mptsas)` which is for Fusion SAS, not the Fusion SCSI SPI controller that VMware's `lsilogic` emulates. The correct module is `mptspi`.

---

## 4. Recommended Repair

1. **Copy the updated kernel and initramfs** from root partition's `/boot/` to the EFI partition's root:
   - `cp /mnt/mai_root/boot/vmlinuz-linux → /mnt/mai_root/boot/efi/vmlinuz-linux`
   - `cp /mnt/mai_root/boot/initramfs-linux.img → /mnt/mai_root/boot/efi/initramfs-linux.img`

2. **Fix mkinitcpio.conf**: Change `MODULES=(mptsas)` to `MODULES=(mptspi)` for correct LSI Logic SCSI driver

3. **Regenerate initramfs** on root partition with corrected config

4. **Copy updated initramfs** to EFI partition again

5. **Test boot** with at least 3 controlled reboots

---

## 5. Files Created

- `android/MAI_M3_17_2_ROOT_CAUSE_ANALYSIS.md` — this document

No source code changes. Virtual disk mounted read-only for inspection only.