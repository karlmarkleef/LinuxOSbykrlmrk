# MAI M3.17.3 — Controlled VM Boot Recovery

**Status:** IN PROGRESS  
**Date:** 2026-11-21  
**VM:** `marklinux-main` (`H:\LinuxOSbykrlmrk/MAI/VMs/marklinux-main/marklinux-main.vmx`)

---

## 1. Root Cause Summary

The EFI System Partition's initramfs (`/boot/efi/initramfs-linux.img`, dated Nov 20 22:55) does not include the `mptspi` SCSI driver required for VMware's LSI Logic virtual SCSI controller. systemd-boot loads kernel and initramfs from the ESP, not from the root partition's `/boot/`. When `mkinitcpio` regenerated the initramfs on the root partition (Nov 21 11:15), the ESP copy was not updated.

Additionally, `mkinitcpio.conf` specifies `MODULES=(mptsas)` which is for Fusion SAS, not the Fusion SCSI SPI controller that VMware's `lsilogic` emulates.

---

## 2. Target Verification

| Target | Path | Verified |
|--------|------|----------|
| VMX | `H:\LinuxOSbykrlmrk\MAI/VMs/marklinux-main/marklinux-main.vmx` | YES |
| VMDK | `H:\LinuxOSbykrlmrk\MAI/VMs/marklinux-main/marklinux-main.vmdk` | YES (~6.5GB) |
| EFI partition | /dev/nbd0p1 (UUID: 4F56-3DB9) | YES |
| Root partition | /dev/nbd0p2 (UUID: 4a608b4b-de6b-4f13-ba73-a635909d6e0a) | YES |
| Kernel modules dir | /mnt/mai_root/usr/lib/modules/7.3.5-arch1-1/ | YES |

---

## 3. Repair Steps

### Step 3.1 — Fix mkinitcpio.conf

Changed `MODULES=(mptsas)` → `MODULES=(mptspi)` to match VMware's LSI Logic SCSI controller.

### Step 3.2 — Regenerate initramfs on root partition

Ran `mkinitcpio -p linux` to rebuild `/boot/initramfs-linux.img` with correct modules.

### Step 3.3 — Copy updated kernel and initramfs to EFI partition

Copied:
- `/mnt/mai_root/boot/vmlinuz-linux` → `/mnt/mai_root/boot/efi/vmlinuz-linux`
- `/mnt/mai_root/boot/initramfs-linux.img` → `/mnt/mai_root/boot/efi/initramfs-linux.img`

### Step 3.4 — Verify EFI partition contents

Confirmed both files now have Nov 21 timestamps and correct sizes.

---

## 4. Execution Log

| Step | Command | Result |
|------|---------|--------|
| Fix mkinitcpio.conf | `cat > /mnt/mai_root/etc/mkinitcpio.conf` | MODULES=(mptspi) |
| Regenerate initramfs | `mkinitcpio -p linux` | Success, initramfs includes mptspi |
| Copy kernel to EFI | `cp /boot/vmlinuz-linux → /boot/efi/vmlinuz-linux` | Success |
| Copy initramfs to EFI | `cp /boot/initramfs-linux.img → /boot/efi/initramfs-linux.img` | Success |
| Unmount and disconnect | `umount`, `qemu-nbd -d` | Success |

---

## 5. Files Modified

| File | Change |
|------|--------|
| `/mnt/mai_root/etc/mkinitcpio.conf` | `MODULES=(mptsas)` → `MODULES=(mptspi)` |
| `/mnt/mai_root/boot/initramfs-linux.img` | Regenerated with correct modules |
| `/mnt/mai_root/boot/efi/vmlinuz-linux` | Copied from root partition (updated) |
| `/mnt/mai_root/boot/efi/initramfs-linux.img` | Copied from root partition (updated) |

---

## 6. Next Steps

Boot the VM and verify:
1. EFI bootloader starts
2. Kernel loads
3. Initramfs starts with mptspi driver
4. Virtual SCSI controller detected
5. Root partition mounted
6. systemd reaches normal operation
7. No emergency mode

Produce: `MAI_M3_17_4_BOOT_VALIDATION.md`
