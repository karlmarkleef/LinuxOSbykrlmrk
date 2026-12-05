# MAI M3.14 Phase M3.14-A — VM State Verification

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.13):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

Read-only inspection of the existing VMware Workstation environment and the `marklinux-main` VM. No modifications, installations, or disk operations were performed.

## 2. VMware Workstation Installation

| Component | Value | Source |
|-----------|-------|--------|
| Installation path | `C:\Program Files\VMware\VMware Workstation\` | File system scan |
| vmware.exe | Present (2,169,776 bytes) | File system scan |
| vmrun.exe | Present (653,232 bytes) | File system scan |
| VMware NAT Service | Running | `Get-Service` |
| VMware Autostart Service | Stopped | `Get-Service` |

### 2.1 VMware Configuration Directories on C:

| Path | Contents |
|------|----------|
| `C:\ProgramData\VMware\` | logs, VMware KVM, VMware USB Arbitration Service, VMware Workstation, vnckeymap, vmnetdhcp.conf, vmnetnat.conf |
| `C:\Users\Admin\AppData\Roaming\VMware\` | inventory.vmls (8 registered VMs), preferences.ini, ovftool_SSLDB |
| `C:\Users\Admin\AppData\Local\VMware\` | workstation.log, workstationUploadedData.log, vmware-custData-*, vmware-download-* |

**Policy:** These are system-managed locations. No project files or VM files will be written to C:.

## 3. Existing VM: marklinux-main

| Field | Value | Source |
|-------|-------|--------|
| VMX path | `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmx` | File system scan |
| Display name | "marklinux-main" | VMX `displayName` |
| Guest OS | other-64 | VMX `guestOS` |
| vCPUs | 4 | VMX `numvcpus` |
| RAM | 8 GB | VMX `memsize` |
| Firmware | EFI | VMX `firmware` |
| Virtual disk controller | LSI Logic SCSI | VMX `scsi0.virtualDev` |
| Virtual disk | marklinux-main.vmdk (single file, growable) | VMX `scsi0:0.fileName` |
| Network | NAT | VMX `ethernet0.connectionType` |
| Sound | Present (auto-detect) | VMX `sound.present` |
| Clean shutdown | FALSE | VMX `cleanShutdown` |
| Soft power off | FALSE | VMX `softPowerOff` |
| CD-ROM 0 | Arch Linux ISO | VMX `sata0:0.fileName` |
| CD-ROM 1 | marklinux-new.iso | VMX `sata3:29.fileName` |
| SVGA VRAM | 256 MB | VMX `svga.vramSize` |
| USB | Present (hub + HID) | VMX `usb.*` |
| Working directory | "." (same as VMX) | VMX `workingDir` |
| VMX version | 8 | VMX `config.version` |
| Virtual hardware version | 22 | VMX `virtualHW.version` |

### 3.1 VMDK Details

| Field | Value |
|-------|-------|
| File path | `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmdk` |
| Initial size | 13,172,736 bytes (~13 MB) |
| Maximum capacity | 100 GB (growable) |
| Format | Sparse/growable (not pre-allocated) |
| Last write | 2026-11-20 20:14 |

**Important:** The VMDK is growable (thin provisioned). The actual allocated size is 13 MB, but the maximum capacity is 100 GB. This is typical for a newly created VM that has not yet had an OS installed.

## 6. Arch Linux ISO

| Field | Value |
|-------|-------|
| Path | `H:\LinuxOSbykrlmrk\builds\cache\archlinux-2026.11.01-x86_64.iso` |
| Size | 1,317,568,512 bytes (~1.3 GB) |
| Last modified | 2026-11-14 17:11 |

## 7. H: Drive Storage

| Metric | Value |
|--------|-------|
| Total size | 462 GB |
| Used | 348 GB |
| Available | 115 GB |
| Usage | 76% |

**Storage sufficiency:** 115 GB available on H: drive is more than sufficient for VM storage, ISOs, and MAI project files.

## 8. VM State Assessment

| Check | Result |
|-------|--------|
| VMX file exists | Yes |
| VMDK file exists | Yes |
| VMDK is growable (thin provisioned) | Yes |
| VMDK maximum capacity | 100 GB |
| Existing VM files present | 38 files in `mai-linux-main\` |
| Existing VM (`marklinux-install-test`) | Untouched, read-only inspection only |
| Target VM (`marklinux-main`) | Created, VMX and VMDK present |
| Arch Linux ISO available | Yes, at `builds\cache\archlinux-2026.11.01-x86_64.iso` |
| VM running state | Unknown (cannot determine from WSL without VMware GUI or vmrun) |
| VM last power state | **Not cleanly shut down** (`cleanShutdown = FALSE`, `softPowerOff = FALSE`) |

**Important:** The VM's last power state indicates it was not cleanly shut down (`cleanShutdown = FALSE`, `softPowerOff = FALSE`). This could indicate:
1. The VM was force-stopped
2. The VM crashed
3. The VM was suspended
4. The VM was never successfully booted

**Recommendation:** Before booting the VM, verify the virtual disk integrity. The VMDK is growable (not pre-allocated), so the actual disk usage may be much less than 100 GB.

## 8. VMware Configuration Paths on C:

| Path | Contents | Policy |
|------|----------|--------|
| `C:\Program Files\VMware\VMware Workstation\` | VMware application installation | Read-only, pre-existing |
| `C:\ProgramData\VMware\` | VMware shared configuration, logs | Read-only, pre-existing |
| `C:\Users\Admin\AppData\Roaming\VMware\` | User-specific VMware configuration | Read-only, pre-existing |
| `C:\Users\Admin\AppData\Local\VMware\` | User-specific VMware logs/cache | Read-only, pre-existing |

**Policy:** No project files or VM files will be written to C:. VMware application installation on C: is pre-existing and not modified.

## 9. Files Created

- `android/MAI_M3_14_PHASE_A_STORAGE_ISOLATION_AUDIT.md` — this document

No source code changes. No disks were formatted, repartitioned, or written to. No VMs were created or modified.

## 10. Next Steps

Proceed to Phase M3.14-B — VM Reuse Assessment, to evaluate whether `marklinux-main` can be reused for Arch Linux deployment.
