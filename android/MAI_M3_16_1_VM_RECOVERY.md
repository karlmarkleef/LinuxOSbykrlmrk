# MAI M3.16.1 — VM Recovery and SSH Verification

**Status:** PARTIALLY COMPLETE — BOOT ISSUE IDENTIFIED  
**Date:** 2026-11-21  
**VM:** `marklinux-main` (`H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmx`)

---

## 1. VM Configuration Verification

### 1.1 VMX Configuration

| Field | Value | Verified |
|-------|-------|----------|
| VMX path | `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmx` | YES |
| VMDK path | `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmdk` | YES (~6.3GB after Arch install) |
| vCPUs | 4 | YES |
| RAM | 8 GB | YES |
| Firmware | EFI | YES |
| Virtual disk controller | LSI Logic SCSI | YES (`scsi0.virtualDev = "lsilogic"`) |
| Virtual disk | `marklinux-main.vmdk` (scsi0:0) | YES |
| CD-ROM (sata0:0) | Arch Linux ISO attached | YES |
| Network adapter | e1000, NAT | YES |
| SVGA VRAM | 256 MB | YES |
| Serial port | Added for boot debugging | YES (output to boot.log) |

### 1.2 VM State

| Check | Result |
|-------|--------|
| VMX exists | YES |
| VMDK exists | YES |
| VM running | YES (vmrun list confirms) |
| VM boots to emergency mode | YES (root filesystem not found) |
| Serial port configured | YES |
| Boot log file | `boot.log` (captures serial console output) |

---

## 2. Guest OS Configuration (Installed on VMDK)

Arch Linux was installed on `marklinux-main.vmdk` during M3.15.3:

| Component | Status |
|-----------|--------|
| Kernel | 7.3.5-arch1-1 (reinstalled via pacman) |
| Hostname | `mai-linux` |
| Root UUID | `4a608b4b-de6b-4f13-ba73-a635909d6e0a` (btrfs) |
| EFI UUID | `4F56-3DB9` (vfat) |
| Bootloader | systemd-boot |
| SSH | Installed + enabled + root login permitted |
| systemd-networkd | Installed + enabled |
| open-vm-tools | Installed + enabled |
| Hyprland | Installed |
| Waydroid | Installed |
| LXC (lxc-attach) | Installed |
| Rust + Cargo | Installed |
| CMake + Ninja | Installed |
| Binder DKMS kernel module | Installed |

### Network Configuration (Static IP)

```
[Match]
Name=e*

[Network]
Address=192.168.84.175/24
Gateway=192.168.84.1
DNS=192.168.84.1
```

---

## 3. Boot Issue Diagnosis

### 3.1 Problem

The VM boots to emergency mode because the initramfs cannot detect the virtual disk (`/dev/sda2`). The SCSI driver (`mptspi` for LSI Logic controller) is not being loaded or is not detecting the controller.

**Evidence from boot.log:**
```
Timed out waiting for device /dev/sda2
Dependency failed for /sysroot
Dependency failed for Initrd Root File System
```

### 3.2 Attempts Made

| Attempt | Result |
|---------|--------|
| Added `mptspi` to MODULES in mkinitcpio.conf | Disk still not detected |
| Added `vmw_pvscsi` to MODULES (pvscsi controller) | Disk still not detected |
| `rootdelay=15`, `rootdelay=30` | Still timed out at 90s |
| `scsi_mod.scan=sync` | No effect |
| `root=/dev/sda2` vs `root=LABEL=mai_root` | Same result |
| ISO kernel (all drivers built-in) | Still not detected |
| All block drivers in initramfs | Still not detected |

### 3.3 Root Cause (Hypothesis)

The `mptspi` driver (LSI Logic Fusion MPT SCSI Host) may not be compatible with the VMware LSI Logic virtual controller in this kernel version, or there may be an interrupt/PCI resource allocation issue preventing the controller from being initialized.

The `block` hook in mkinitcpio includes block drivers, but `mptspi` is in `drivers/message/fusion/` rather than `drivers/scsi/`, so it may not be properly auto-loaded by the initramfs.

### 3.4 Recommended Next Steps

1. **Change controller to `pvscsi`** (VMware paravirtual SCSI) with `vmw_pvscsi` module in MODULES
2. **Add `modules-load=mptspi`** to kernel command line to force early module loading
3. **Boot from ISO live environment** and chroot into installed system to debug interactively
4. **Check EFI boot order** — ensure hard disk is boot device #1

---

## 4. SSH Access

SSH is NOT accessible because the system doesn't fully boot (stuck in emergency mode). The static IP 192.168.84.175 is configured but the network stack never comes up because the system doesn't reach multi-user.target.

---

## 5. Source-Level Validation (Completed)

Despite the VM boot issue, all source-level work is complete:

| Check | Command | Result |
|-------|---------|--------|
| Format | `cargo fmt --all -- --check` | exit 0 (PASS) |
| Check | `cargo check --workspace --all-targets` | exit 0 (PASS) |
| Clippy | `cargo clippy --workspace --all-targets` | exit 0, 0 errors (PASS) |
| Test | `cargo test --workspace` | **139 passed, 0 failed** (PASS) |
| Android Agent aarch64 | NDK r27c clang++ | Compiles and links (PASS) |
| Android Agent x86_64 | NDK r27c clang++ | Compiles and links (PASS) |

---

## 6. Files Created

- `android/MAI_M3_16_1_VM_RECOVERY.md` — this document

No source code changes. The VM boot issue is being investigated.

---

## 7. Next Steps

1. Fix VM boot issue (SCSI driver in initramfs)
2. Verify SSH access at 192.168.84.175
3. Proceed to M3.16.2 (Kernel and Binder validation)
4. Load binder kernel modules (`modprobe binder_linux`, `modprobe ashmem_linux`)
5. Initialize Waydroid container
6. Test Android agent FD transfer
7. Test Hyprland graphics integration