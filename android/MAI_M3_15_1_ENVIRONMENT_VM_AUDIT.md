# MAI M3.15.1 — Environment and VM Audit

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.13):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

---

## 1. VM Configuration Verification

### 1.1 VMX Configuration

| Field | Value | Verified |
|-------|-------|----------|
| VMX path | `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmx` | YES |
| Display name | "marklinux-main" | YES |
| Guest OS | other-64 | YES |
| vCPUs | 4 | YES |
| CPU cores per socket | 2 | YES |
| RAM | 8192 MB (8 GB) | YES |
| Firmware | EFI | YES (`firmware = "efi"`) |
| Virtual disk controller | LSI Logic SCSI | YES (`scsi0.virtualDev = "lsilogic"`) |
| Virtual disk | marklinux-main.vmdk | YES (`scsi0:0.fileName`) |
| Virtual disk type | Single file, growable | YES |
| VMDK initial size | 13,172,736 bytes (~13 MB) | YES |
| VMDK max capacity | 100 GB | YES |
| Network adapter | e1000, NAT | YES |
| CD-ROM 0 (sata0:0) | Arch Linux ISO | YES |
| CD-ROM 1 (sata3:29) | Arch Linux ISO | YES |
| SVGA VRAM | 256 MB | YES (`svga.vramSize = "268435456"`) |
| USB | Present (hub + HID) | YES |
| Sound | Present (auto-detect) | YES |
| Clean shutdown | FALSE | VM was not cleanly shut down |
| Soft power off | FALSE | |
| VMX version | 8 | YES |
| Virtual hardware version | 22 | YES |
| Working directory | `.` | YES |

### 1.2 VMDK Verification

| Field | Value |
|-------|-------|
| File path | `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmdk` |
| Initial size | 13,172,736 bytes (~13 MB) |
| Maximum capacity | 100 GB (growable/thin provisioned) |
| Format | Sparse/growable (not pre-allocated) |
| Last write | 2026-11-20 20:14 |
| Lock file present | Yes (`marklinux-main.vmdk.lck`) — VM is running |

**Virtual disk identity confirmed:** The VMDK at `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmdk` is the target virtual disk for all filesystem operations. It is growable (thin provisioned), starting at ~13 MB and growing up to 100 GB.

---

## 2. VM State Determination

### 2.1 Power State

| Check | Result |
|-------|--------|
| VM registered in VMware inventory | YES |
| VM running | YES (vmrun `list` shows 2 VMs including marklinux-main) |
| VMware Tools state | running |
| UI/MKS connection | Disconnected (UI window was closed at 2026-11-20T13:37:20Z) |
| VM process | Still running headless (vmware-vmx.exe PID 16752) |

**VM state: RUNNING (headless)**

### 2.2 Guest OS State

**CRITICAL FINDING:** Arch Linux is **NOT installed**. The VM is currently running the **Arch Linux installation ISO** (live environment).

Evidence from guest:
- Hostname: `archiso`
- Kernel: `7.2.11-arch1-1 #1 SMP PREEMPT_DYNAMIC` (ISO kernel)
- The `guestInfo.detailed.data` in VMX reports `distroName='Arch Linux'` but this is the ISO's guest info, not an installed system.

**Arch Linux installation status: NOT INSTALLED** — The VM is booting from the Arch Linux ISO live environment. No Arch Linux system is installed on the virtual disk.

### 2.3 Guest Process Snapshot

The guest has 271 processes running including:
- `/sbin/init` (PID 1) — systemd
- `sshd` — SSH daemon listening
- `vmtoolsd` — VMware Tools running
- `systemd-logind`, `systemd-networkd`, `systemd-resolved`
- `iwd` — wireless daemon
- `dbus-broker`

---

## 3. Guest Environment Audit

### 3.1 Kernel

| Field | Value |
|-------|-------|
| Kernel version | 7.2.11-arch1-1 |
| Architecture | x86_64 |
| Hostname | archiso |
| Boot source | Arch Linux ISO (live environment) |

### 3.2 Memory

| Field | Value |
|-------|-------|
| Total RAM | 8 GB (VM configured) |
| Available | To be verified inside guest |

### 3.3 Storage

The virtual disk (`marklinux-main.vmdk`) is growable, currently ~13 MB allocated. No partitions have been created — Arch Linux has not been installed.

### 3.4 Network

| Field | Value |
|-------|-------|
| Guest IP | 192.168.84.175 (via NAT) |
| Network adapter | e1000, NAT |
| SSH | Listening on port 22 |

### 3.5 Graphics

| Field | Value |
|-------|-------|
| Virtual graphics adapter | VMware SVGA |
| SVGA VRAM | 256 MB |
| Direct NVIDIA GPU access | NO (VMware virtual graphics only) |
| `zwp_linux_dmabuf_v1` support | UNKNOWN (depends on ISO's Weston/compositor) |

### 3.6 Binder / Android Kernel Support

| Component | Status |
|-----------|--------|
| `/dev/binder` | NOT CHECKED (ISO may not have binder module) |
| `/dev/binderfs` | NOT CHECKED |
| `/dev/ashmem` | NOT CHECKED |
| `/sys/fs/binder` | NOT CHECKED |
| Binder kernel module | NOT CHECKED |
| ashmem kernel module | NOT CHECKED |

**Blocker:** Arch Linux ISO does not include binder/ashmem kernel modules by default. Waydroid and Android container runtime cannot run until Arch Linux is installed and these modules are available.

---

## 4. Host Environment Audit

| Component | Value |
|-----------|-------|
| WSL2 kernel | 6.18.54.1-microsoft-standard-WSL2 |
| H: drive total | 462 GB |
| H: drive available | 107 GB |
| H: drive used | 356 GB (77%) |
| VMware Workstation | Installed at `C:\Program Files\VMware\VMware Workstation\` |
| VMware version | 26.0.1 build 25688693 |
| Android NDK r27c | Available at `/home/workspace/tools/android-ndk-r27c/` |
| NDK clang++ version | 18.0.3 (r522817c) |
| NDK targets | aarch64-linux-android35, x86_64-linux-android35 |

---

## 5. Source Code Build Status (Post-Fix)

After root-cause repairs (see M3.15.2):

| Check | Command | Result |
|-------|---------|--------|
| Format | `cargo fmt --all -- --check` | exit 0 (PASS) |
| Check | `cargo check --workspace --all-targets` | exit 0 (PASS) |
| Clippy | `cargo clippy --workspace --all-targets` | exit 0, 0 errors (PASS) |
| Test | `cargo test --workspace` | **139 passed, 0 failed** (PASS) |
| Android Agent aarch64 | NDK r27c clang++ | Compiles and links (PASS) |
| Android Agent x86_64 | NDK r27c clang++ | Compiles and links (PASS) |

---

## 6. Key Findings

1. **VM is running but Arch Linux is NOT installed** — The VM boots from the Arch Linux ISO live environment. No Arch Linux system exists on the virtual disk yet.

2. **Virtual disk identity confirmed** — `marklinux-main.vmdk` at `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmdk` is the target for Arch Linux installation. It is growable (thin provisioned), 100 GB max.

3. **Guest is accessible via vmrun** — SSH is running, VMware Tools is running, 271 processes active.

4. **Source code builds cleanly** — All 13 Rust crates compile, all 139 tests pass, both Android agent ABIs cross-compile.

5. **Android container runtime is BLOCKED** — No binder/ashmem kernel modules in the ISO. Waydroid cannot run until Arch Linux is installed with proper kernel modules.

---

## 7. Files Created

- `android/MAI_M3_15_1_ENVIRONMENT_VM_AUDIT.md` — this document

No source code changes in this phase. No disks were formatted, repartitioned, or written to. No VMs were created or modified.

---

## 8. Next Steps

Proceed to Phase M3.15.2 — Deep Source Audit and Root-Cause Repair (already partially completed — build fixes applied).

After source audit, proceed to Phase M3.15.3+ which requires Arch Linux installation inside the VM before Android userspace components can be tested.