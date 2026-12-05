# MAI M3.17.1 — Environment and VM Forensic Audit

**Status:** COMPLETE  
**Date:** 2026-11-21  
**VM:** `marklinux-main` (`H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmx`)

---

## 1. VMX Configuration (Read-Only)

| Field | Value | Verified |
|-------|-------|----------|
| VMX path | `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmx` | YES |
| VMDK path | `H:\LinuxOSbykrlmrk\MAI/VMs/marklinux-main/marklinux-main.vmdk` | YES (~6.5GB) |
| vCPUs | 4 | YES |
| RAM | 8 GB | YES |
| Firmware | EFI | YES |
| Virtual disk controller | LSI Logic SCSI | YES (`scsi0.virtualDev = "lsilogic"`) |
| Virtual disk | `marklinux-main.vmdk` on scsi0:0 | YES |
| CD-ROM (sata0:0) | Arch Linux ISO | YES |
| Serial port | Configured for boot.log | YES |
| VM state | Not running | YES |
| Clean shutdown | TRUE | YES |

---

## 2. Guest Storage Configuration (VMDK Mounted Read-Only)

### 2.1 Partition Table

| Device | Start | End | Sectors | Size | Type |
|--------|-------|-----|---------|------|------|
| /dev/nbd0p1 | 2048 | 1050623 | 1048576 | 512M | EFI System |
| /dev/nbd0p2 | 1050624 | 209713151 | 208662528 | 99.5G | Linux filesystem |

**Partition table type:** GPT  
**Disk identifier:** `92D6C209-4E73-474E-8BC5-6009C0509E4E`

### 2.2 Filesystem Details

| Partition | UUID | Label | Type | Mount Point | Status |
|-----------|------|-------|------|-------------|--------|
| /dev/nbd0p1 | `4F56-3DB9` | (none) | vfat | /boot/efi | Mounted read-only |
| /dev/nbd0p2 | `4a608b4b-de6b-4f13-ba73-a635909d6e0a` | mai_root | btrfs | / | Mounted read-only |

**Root filesystem:** btrfs, subvol=/, clean  
**EFI partition:** vfat, contains systemd-boot bootloader

---

## 3. Boot Configuration (Read-Only Inspection)

### 3.1 Bootloader (systemd-boot)

| File | Content |
|------|---------|
| `/boot/efi/loader/loader.conf` | `timeout 5`, `default arch.conf` |
| `/boot/efi/loader/entries/arch.conf` | `linux /vmlinuz-linux`, `initrd /initramfs-linux.img`, `options root=/dev/sda2 rw console=ttyS0,115200 rootdelay=30` |
| `/boot/efi/loader/entries/arch-iso.conf` | `linux /vmlinuz-linux-iso`, `initrd /initramfs-linux-iso.img`, `options root=/dev/sda2 rw console=ttyS0,115200` |

**Boot paths are relative to ESP root:** `linux /vmlinuz-linux` = `/boot/efi/vmlinuz-linux` on EFI partition.

### 3.2 Kernel and Initramfs — TWO SETS FOUND

| Location | File | Date | Size |
|----------|------|------|------|
| EFI partition (`/boot/efi/`) | `vmlinuz-linux` | Nov 20 22:55 | 17,428,992 |
| EFI partition (`/boot/efi/`) | `initramfs-linux.img` | Nov 20 22:55 | 14,977,277 |
| Root partition (`/boot/`) | `vmlinuz-linux` | Nov 21 11:15 | 17,428,992 |
| Root partition (`/boot/`) | `initramfs-linux.img` | Nov 21 11:15 | 204,689,913 |

### 3.3 Initramfs Contents — CRITICAL DIFFERENCE

| Module | EFI initramfs | Root initramfs |
|--------|--------------|----------------|
| `mptspi.ko` (LSI Logic Fusion SCSI SPI) | **MISSING** | Present |
| `mptsas.ko` (LSI Logic Fusion SAS) | **MISSING** | Present |
| `mptscsih.ko` (Fusion SCSI host) | **MISSING** | Present |
| `mptbase.ko` (Fusion base) | **MISSING** | Present |
| `scsi_mod.ko` (SCSI core) | **MISSING** | Present |
| `sd_mod.ko` (SCSI disk) | **MISSING** | Present |
| `hv_storvsc.ko` (Hyper-V storage) | Present | Not in listing |
| `scsi_transport_fc.ko` (FC transport) | Present | Not in listing |
| `btrfs` support | `fsck.btrfs` only | `fsck.btrfs` + `64-btrfs.rules` |

**Kernel version:** Both initramfs images are for `7.3.5-arch1-1`.

### 3.4 mkinitcpio.conf (on root partition)

```
MODULES=(mptsas)
HOOKS=(base systemd modconf kms keyboard block filesystems fsck)
```

**Issue:** `mptsas` is for LSI Logic Fusion **SAS** controllers, not the parallel **SCSI** controller that VMware's `lsilogic` emulates. The correct module is `mptspi`.

### 3.5 /etc/fstab (on root partition)

Duplicate entries for root and EFI partitions. Uses UUID-based identification:
- Root: `UUID=4a608b4b-de6b-4f13-ba73-a635909d6e0a` → btrfs, `/`
- EFI: `UUID=4F56-3DB9` → vfat, `/boot/efi`

### 3.6 Kernel Command Line (from arch.conf)

`root=/dev/sda2 rw console=ttyS0,115200 rootdelay=30`

---

## 4. VMware Log Evidence

From `vmware.log`:
```
Guest: Status upon boot failure: No Media
```
This indicates the bootloader cannot find a bootable medium or cannot access the root disk.

---

## 5. Files Created

- `android/MAI_M3_17_1_FORENSIC_AUDIT.md` — this document

No source code changes. Virtual disk mounted read-only for inspection only.