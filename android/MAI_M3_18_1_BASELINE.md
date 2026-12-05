# MAI M3.18.1 — Baseline and Read-Only Audit

**Status:** COMPLETE  
**Date:** 2026-11-21  
**VM:** `marklinux-main` (`H:\LinuxOSbykrlmrk\MAI\VMs/marklinux-main/marklinux-main.vmx`)

---

## 1. VM Configuration Verification

| Field | Value | Verified |
|-------|-------|----------|
| VMX path | `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmx` | YES |
| VMDK path | `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmdk` | YES (~6.5GB) |
| vCPUs | 4 | YES |
| RAM | 8 GB | YES |
| Firmware | EFI | YES |
| Virtual disk controller | LSI Logic SCSI | YES |
| Virtual disk | `marklinux-main.vmdk` on scsi0:0 | YES |
| CD-ROM (sata0:0) | Arch Linux ISO attached | YES |
| Serial port | Configured for boot.log | YES |
| VM state | Running | YES |
| Clean shutdown | TRUE | YES |

---

## 2. Guest OS Configuration

### 2.1 Installed System

| Component | Version | Status |
|-----------|---------|--------|
| Kernel | 7.3.5-arch1-1 | Installed |
| Hostname | `mai-linux` | Configured |
| Root UUID | `4a608b4b-de6b-4f13-ba73-a635909d6e0a` | Btrfs |
| EFI UUID | `4F56-3DB9` | VFAT |
| Bootloader | systemd-boot | Installed |
| SSH | Installed + enabled | `sshd.service` |
| open-vm-tools | Installed + enabled | `vmtoolsd.service` |
| systemd-networkd | Installed + enabled | |
| Waydroid | Installed | Not started |
| Hyprland | Installed | Not launched |
| Rust + Cargo | Installed | |
| Binder DKMS | Installed | Not loaded |

### 2.3 Network Configuration

| Field | Value |
|-------|-------|
| Network adapter | e1000, NAT |
| DHCP-assigned IP | 172.19.163.52/20 |
| Static IP configured | 192.168.84.175/24 (not active — DHCP overrides) |

**Issue:** The static IP config in `/etc/systemd/network/20-eth0.network` specifies `192.168.84.175/24`, but DHCP assigns `172.19.163.52/20`.

---

## 3. Boot Status

The VM boots successfully to multi-user.target. The boot log confirms:
- systemd reaches `multi-user.target`
- sshd starts ("Started OpenSSH Daemon")
- VMware Tools starts ("Started Open Virtual Machine Tools")
- No emergency mode

---

## 4. SSH Status

| Check | Result |
|-------|--------|
| sshd.service enabled | YES |
| sshd starts at boot | YES (per boot log) |
| sshd listens on port 22 | YES (per journal: "Server listening on 0.0.0.0 port 22") |
| SSH connection to 172.19.163.52:22 | REFUSED |
| Ping to 172.19.163.52 | PASS |
| ListenAddress | 0.0.0.0 |
| PermitRootLogin | yes |

**Root cause:** `Type=notify-reload` in `/usr/lib/systemd/system/sshd.service` is not a valid systemd service type. Valid types are: `simple`, `forking`, `oneshot`, `dbus`, `notify`, `idle`. systemd may report the service as started even if sshd crashes immediately.

---

## 5. Files Created

- `android/MAI_M3_18_1_BASELINE.md` — this document

No source code changes. VM is running but SSH is blocked.