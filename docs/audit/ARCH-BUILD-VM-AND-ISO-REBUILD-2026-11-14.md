# Mark Linux — Arch Build VM & ISO Rebuild Status

Date: 2026-11-14
Project root: `H:\LinuxOSbykrlmrk`

---

## Phase A — Environment Inspection

| Component | Status | Detail |
|-----------|--------|--------|
| VMware Workstation | ✅ Available | `C:\Program Files\VMware\VMware Workstation\`, `vmrun.exe` present, `vmware-vdiskmanager.exe` present |
| CPU | ✅ Verified | AMD Ryzen 5 5600X 6-Core, 12 threads |
| RAM | ✅ Verified | ~24 GB (25,069,764 kB) |
| CPU Virtualization | ✅ Supported | Ryzen 5600X supports AMD-V (SVM) |
| H: Drive Space | ✅ 235 GiB free | 462 GiB total, 228 GiB used, 50% |
| C: Drive Space | ⚠️ 20 GiB free | 176 GiB total, 157 GiB used, 89% — avoid project use |
| Network | ✅ Available | curl works, mirrors accessible |
| Arch ISO on host | ❌ None found | No `archlinux-*.iso` on H: |
| WSL Arch root | ❌ Broken | glibc symbol error (`__pointer_chk_guard`), must not be repaired per policy |

## Phase B — Build VM Creation

**VM name:** MarkLinux Arch Builder

| Setting | Value | Location |
|---------|-------|----------|
| VMX config | `H:\LinuxOSbykrlmrk\tools\arch-builder\vm\MarkLinux Arch Builder.vmx` | Created |
| VMDK disk | `H:\LinuxOSbykrlmrk\tools\arch-builder\vm\MarkLinux Arch Builder.vmdk` | 100 GB sparse, created |
| Guest OS | Arch Linux 64-bit | `guestOS = "archlinux-64"` |
| Firmware | UEFI | `firmware = "efi"` |
| vCPU | 4 | `numvcpus = "4"` |
| RAM | 8 GB | `mem.size = "8192"` |
| Network | NAT | `ethernet0.connectionType = "nat"` |
| Graphics | Default VMware | `sound.virtualDev = "hdaudio"` |
| VNC | Disabled | `RemoteDisplay.vnc.enabled = "FALSE"` |
| ISO | `H:\LinuxOSbykrlmrk\builds\cache\archlinux-2026.11.01-x86_64.iso` | Attached to ide1:0 |
| Shared folder | `H:\LinuxOSbykrlmrk\tools\arch-builder\shared` | `shares0` enabled |

**VM status:** Files created but VM **not yet running**. VMware Workstation GUI is running but `vmrun start` returns "The operation was canceled" — likely a modal dialog (VM moved/copied, etc.) that cannot be dismissed headlessly.

**VMX dialog suppression added:**
```
answer.msg.moved = "keep"
uuid.location = "56 4d 72 34 56 82 4d 31-7a 2f 38 22 8d 46 b3 41"
```

## Phase C — Build Dependencies

**Not started** — requires VM to be running first.

Planned packages: `archiso`, `base-devel`, `git`, `python`, `python-pip`, `rsync`, `squashfs-tools`, `dosfstools`, `e2fsprogs`, `mtools`, `libarchive`, `xorriso`

Verification: `command -v mkarchiso`, `mkarchiso -V`, `pacman -Q archiso`

## Phase D — Source Transfer

**Not started** — requires VM to be running first.

Critical files to verify:
- `installer/core/install.py`
- `installer/core/partition.py`
- `os/arch-base/profiles/desktop/airootfs/usr/share/marklinux/installer/gui.py`
- `scripts/build/build-desktop-iso.sh`

## Phase E — Installer Fix Verification

**Source already verified** (all fixes applied):

| File | Fix | Status |
|------|-----|--------|
| `installer/core/install.py` | Real installation backend (partition, format, copy rootfs, GRUB, verify) | ✅ In source |
| `installer/core/partition.py` | GPT partition planning, no prefix collisions | ✅ In source |
| `os/arch-base/.../installer/gui.py` | Disk path propagated from GUI selection (not hardcoded `/dev/sda`) | ✅ In source |
| `os/arch-base/.../installer/plan.py` | Pre-existing, unchanged | ✅ In source |

Build script `scripts/build/build-desktop-iso.sh` already stages `install.py` and `partition.py` into the ISO's `/usr/share/marklinux/installer/`.

## Phase F — ISO Rebuild

**Not started** — blocked on VM availability.

Expected output: `builds/iso/marklinux-0.0.1_dev_1101126_1-x86_64.iso`

## Phase G — ISO Verification

**Not started** — no ISO rebuilt yet.

## Phase H — ISO Transfer to Host

**Not started** — no ISO rebuilt yet.

Existing ISO in `builds/iso/`:
- `marklinux-0.0.1_dev_1101126_1-x86_64.iso` (1.9 GiB) — previous build, to be preserved as backup

## Phase I — Installation Test VM Preparation

**Not started** — no rebuilt ISO available yet.

Existing `MarkLinux installer test` VM has a 100 GB VMDK and the current ISO attached.

## Phase J — Report

**This document.**

---

## Remaining Blockers

1. **VM cannot be started headlessly** — VMware Workstation GUI shows a modal dialog blocking `vmrun`. User must:
   - Open VMware Workstation GUI
   - Open `MarkLinux Arch Builder.vmx` (or find in library)
   - Click through any dialogs
   - Click "Power on"

2. **Arch Linux installation** — Must be performed manually in the VM after power-on

3. **Build dependency installation** — `pacman -S archiso base-devel git python ...` must be run inside the VM

4. **Source transfer** — Project source must be transferred from H: to the VM

5. **ISO rebuild** — `bash scripts/build/build-desktop-iso.sh` must be run inside the VM

---

## Storage Compliance

All project data is on H::
- VM files: `H:\LinuxOSbykrlmrk\tools\arch-builder\vm\` (~13 MB VMDK sparse, 100 GB virtual)
- ISO download: `H:\LinuxOSbykrlmrk\builds\cache\archlinux-2026.11.01-x86_64.iso` (1.22 GB)
- No project data written to C:"

## Phase B Update — Arch Build Distro (WSL instead of VMware)

**Status: COMPLETED (WSL distro)**

| Item | Status | Detail |
|------|--------|--------|
| Distro name | ✅ `MarkLinuxArchBuild` | Created via `wsl --import` |
| Distro location | ✅ `H:\LinuxOSbykrlmrk\tools\wsl\MarkLinuxArchBuild` | On H: drive |
| Rootfs source | ✅ Official Arch bootstrap 2026.11.01 | Repaired `root.x86_64/` prefix + hard-link targets |
| Guest OS | ✅ Arch Linux | `ID=arch`, `BUILD_ID=rolling` |
| Firmware | N/A | WSL2 (no UEFI/BIOS needed) |
| vCPU/RAM/Disk | N/A | WSL2 allocates dynamically |

## Phase C Update — Build Dependencies ✅ COMPLETED

| Package | Version | Status |
|---------|---------|--------|
| archiso | 92-1 | ✅ Installed |
| base-devel | 1-2 | ✅ Installed |
| git | 2.56.1-1 | ✅ Installed |
| python | 3.14.10-1 | ✅ Installed |
| rust/cargo | 1:1.99.1-4 | ✅ Installed |
| grub | 2:2.16-1 | ✅ Installed |
| (plus 48 more build deps) | — | ✅ Installed |

Verification: `pacman --version`, `mkarchiso`, `cargo --version`, `rustc --version` all working.

## Phase D Update — Source Transfer ✅ COMPLETED

All critical source files verified in WSL at `/mnt/h/LinuxOSbykrlmrk`:
- `installer/core/install.py` — SHA-256: `de2d76c44acfb01549bc59ef63296d6eaaf354c7584399226bc00bdf248521a4`
- `installer/core/partition.py` — SHA-256: `3853763ddf462f31ac0fb2f526bd1cbddca85651e4472c92aca6fabe8cdd3137`
- `gui.py` — disk path propagated from GUI selection (not hardcoded `/dev/sda`)
- `scripts/build/build-desktop-iso.sh` — SHA-256: `b1cacad55a96f9c0f8b69d0640537249dabab476e4f65f57f1c0af9a9fae46ac`

Build user `builder` created (UID 1000, wheel, sudo NOPASSWD).

## Phase E Update — Installer Fix Verification ✅ COMPLETED

All installer fixes verified in source:
- `installer/core/install.py` — Real installation backend
- `installer/core/partition.py` — GPT partition planning
- `gui.py` — Disk path from GUI selection
- Build script stages `install.py` + `partition.py` into ISO

## Phase F — ISO Rebuild ⚠️ IN PROGRESS (BLOCKED)

**Build started** via `bash scripts/build/build-desktop-iso.sh` in WSL Arch distro `MarkLinuxArchBuild`.

**Blocker:** `mkarchiso` is stuck at package permission setting for over 2 hours. Pacman processing 507 packages (3566 MiB) on WSL2 filesystem on H: drive — very slow I/O.

**Build log:** `H:\LinuxOSbykrlmrk\builds\logs\build-output-20261114.txt`
**Work dir:** `H:\LinuxOSbykrlmrk\builds\tmp\mkarchiso-work-20261114T105051Z-6266/`

**Expected output:** `H:\LinuxOSbykrlmrk\builds\iso\marklinux-0.0.1_dev_1101126_1-x86_64.iso`

## Phase G — ISO Verification ❌ NOT STARTED

ISO not yet generated. Cannot verify contents until build completes.

## Phase H — ISO Transfer to Host ❌ NOT STARTED

ISO not yet generated. Cannot transfer until build completes.

## Phase I — VMware Installation Test VM Preparation ❌ NOT STARTED

No rebuilt ISO available yet. Existing `MarkLinux installer test` VM has the old ISO attached.

## Phase J — Report ⚠️ PARTIAL

This document serves as the partial report. Full completion requires ISO build to finish.

---

## Storage Compliance

All project data remains on H::
- WSL distro: `H:\LinuxOSbykrlmrk\tools\wsl\MarkLinuxArchBuild\`
- Arch ISO download: `H:\LinuxOSbykrlmrk\builds\cache\archlinux-2026.11.01-x86_64.iso` (1.22 GB)
- Bootstrap tarball: `H:\LinuxOSbykrlmrk\builds\cache\archlinux-bootstrap-2026.11.01-x86_64.tar` (580 MB)
- Build artifacts: `H:\LinuxOSbykrlmrk\builds\artifacts\`
- Build logs: `H:\LinuxOSbykrlmrk\builds\logs\`
- No project data written to C:

---

## Classification Summary

| Phase | Classification |
|-------|---------------|
| Phase A — Environment Inspection | ✅ COMPLETED |
| Phase B — Arch Build Distro Creation | ✅ COMPLETED (WSL distro) |
| Phase C — Build Dependencies | ✅ COMPLETED |
| Phase D — Project Source Transfer | ✅ COMPLETED |
| Phase E — Installer Fix Verification | ✅ COMPLETED (source level) |
| Phase F — ISO Rebuild | ⚠️ IN PROGRESS (BLOCKED — WSL2 filesystem slow) |
| Phase G — ISO Verification | ❌ NOT STARTED |
| Phase H — ISO Transfer to Host | ❌ NOT STARTED |
| Phase I — VMware Installation Test VM | ❌ NOT STARTED |
| Phase J — Report | ⚠️ PARTIAL (this document) |

---

**Next step:** Wait for the ISO build to complete, or consider alternative build approaches if WSL2 filesystem performance remains a bottleneck.
