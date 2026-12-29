# M4.18.9E — Phase 2: LEOS Live ISO Boot with the Repaired Kernel

**Project:** Mark Linux / LEOS
**Milestone:** M4.18.9E — Disposable VM Boot & Binder Verification (phase 2)
**Kernel under test:** `6.6.164-leos-m4.18.9e` (bzImage SHA-256 `dd8796cb…`, built in M4.18.9E phase 1)
**ISO under test:** LEOS live ISO built from the stock `Mark-Linux-0.0.3_dev-021226_11911-M4.17.1-hotfix2` with the repaired kernel (`/marklinux/boot/x86_64/vmlinuz-linux`)
**Date:** 2026-12-07
**Verdict:** **PASS** — phase 2 executed and passed.

---

## 1. Scope

Phase 2 was the conditional integration gate defined in
`docs/M4.18/M4.18.9E/DISPOSABLE_VM_DESIGN.md` §4.2 and recorded as **not executed**
in `EVIDENCE_AND_CLEANUP.md`: boot a *copy* of the LEOS live ISO with the repaired
kernel, using the phase-1 built kernel, to prove the real LEOS environment boots.

This phase executed that gate with explicit user authorization
(phase-2 build/boot approved; phase-2 output is a new file; existing ISOs untouched).

---

## 2. Phase-2 Artifacts

### 2.1 Source ISO (unchanged, verified)

| Item | Value |
|------|-------|
| Path | `builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.17.1-hotfix2.iso` |
| Size | 2,170,415,104 bytes |
| SHA-256 | `1fd343595233bc9ae4a3a743784bc24d7289010a89d8225a575e903cd59a7929` (sidecar match) |

### 2.2 Phase-2 output ISO (new)

| Item | Value |
|------|-------|
| Path | `builds/iso/Mark-Linux-M4.18.9E-leos-kernel-test.iso` (built in WSL staging `…/m4.18.9e-phase2/`, copied to H:) |
| Size | 2,166,712,320 bytes |
| SHA-256 | `330a00c04ee1566f61b7f2695e3ab36061f99df05c78d7c57c231ab1118bfe3b` |
| Kernel embedded | `/marklinux/boot/x86_64/vmlinuz-linux` SHA-256 `dd8796cbd08710ff6fc1cf18b3874be6c9078d4041784161b5682f908d2aabda` (= repaired kernel) |

Build method: the source ISO tree was extracted with `xorriso -osirrox on -extract /`,
the repaired kernel was placed at `/marklinux/boot/x86_64/vmlinuz-linux`, and the ISO
was rebuilt with `xorriso -as mkisofs` using the source ISO's own boot options
(`--grub2-mbr --interval:…`, `--protective-msdos-label`, `-partition_*`, `-apm-block-size`,
`-hfsplus`, `-efi-boot-part --efi-boot-image`, El Torito + EFI boot images, `-V ISOIMAGE`).

Boot-record verification on the new ISO:
- El Torito: BIOS `/boot/grub/i386-pc/eltorito.img` (LBA 1705), UEFI `/efi.img` (LBA 101), boot-info-table grub2. OK.
- System area: MBR protective + GPT + APM summary reported consistent; GPT partition
  geometry did not overlap (the first `-map`-based attempt failed on GPT overlap and was
  discarded; this rebuild regenerated a consistent image).

### 2.3 Diagnostic console change

The only modification to the boot payload besides the kernel was the GRUB `linux` line:
`console=tty0 console=ttyS0,115200 systemd.journald.forward_to_console=1`
(serial as final console + journald forwarding) in both `/boot/grub/grub.cfg` and
`/EFI/BOOT/grub.cfg`, applied to the default (installer) entry and the recovery entries.
This is diagnostic only; it does not change the initramfs, root filesystem, or desktop.

---

## 3. Phase-2 Boot Evidence

Serial source: `MAI/VMs/m4189e-binder-test/serial-phase2.log` (161,920 bytes,
SHA-256 `F72F6FC865D207E5C6FDE35BEF0243A7537C88855E91EFC8ECC046ABEDF85B10`);
copy at `docs/M4.18/M4.18.9E/logs/serial-phase2.log`.

Key log markers (all from runtime, not configuration):

| Time (s) | Evidence | Interpretation |
|----------|----------|----------------|
| 0.35 | `Linux version 6.6.164-leos-m4.18.9e … #1 SMP PREEMPT_DYNAMIC Mon Dec 7 21:18:43 +07 2026` | Repaired kernel booted in the LEOS environment. |
| 0.35 | Kernel command line recorded; `console=tty0 console=ttyS0,115200 systemd.journald.forward_to_console=1` | Boot params OK; serial console live. |
| 2.79–2.84 | `vmwgfx … [drm] Capabilities: … Maximum display memory size is 262144 kiB` | vmwgfx/DRM initialized under the LEOS stack. |
| 3.81–3.87 | `Probing /dev/sda`, `Probing /dev/sr0`, `Using ISO device /dev/sr0`, `Attached … as /dev/loop0`, `Live root ready at /sysroot` | Real ArchISO-style initramfs + SquashFS loop + overlay root prep in the live ISO. |
| 5.67–7.19 | `systemd 262.2-1-arch running in system mode …`, `Detected virtualization vmware`, `Detected architecture x86-64`, `Hostname set to <marklinux>`, `Queued start job for default target Graphical Interface` | Real systemd took over the real root. |
| 7.0 | `systemd-modules-load: Failed to find module 'crypto_user'`, `Failed to find module 'i2c_dev'` | Modules absent from initramfs module tree but built into the 6.6 kernel; non-fatal. |
| 21.07–21.30 | `NetworkManager … dhcp4 (ens192): state changed new lease, address=192.168.84.179 …` ; `Reached target Graphical Interface` | NetworkManager/DHCP ran; graphical target reached. |
| 29.47 | `Reached target Current graphical user session` | Graphical user session established. |
| 29–31 | `xdg-desktop-portal-hyprland[803]: Got interface: … zwlr_layer_shell_v1 … xdg_wm_base`, `[pipewire] connected`, `[screencopy] init successful` | Wayland compositor (Hyprland) + portals + PipeWire live. |
| 31.3 | `VMware: No 3D enabled (0, Success)` | VMware Tools 3D not enabled; session proceeded (software GL). |
| 120.3 | `mark-session[914]: Hyprland is still running after 20s`; `mark-session[933]: hyprctl monitors: Monitor Virtual-1 (ID 0): 1280x800@60.00000 … focused: yes` | **Hyprland compositor running** with a live monitor. |

Shutdown:
- `systemd-logind: poweroff requested … System is powering down. The system will power off now!` → `Finished System Power Off` → `reboot: Power down`.
- Clean shutdown path exercised: session stop, sddm SIGTERM, Hyprland session stop, WirePlumber/PipeWire, user manager, `Exit the Session`, `Reached target System Power Off`.

---

## 4. Informational Findings (not blockers)

| Item | Detail |
|------|--------|
| Unknown kernel cmdline params | `live-installer archisobasedir=/marklinux arch=x86_64 archisosearchfilename=/marklinux/x86_64/airootfs.sfs cow_spacesize=512M` — custom params, passed to userspace; expected. |
| `systemd-modules-load` failures | `crypto_user`, `i2c_dev` not found in initramfs module tree; built into the repaired kernel (built-in); non-fatal. |
| `xdg-document-portal` / wireplumber / RTKit | fuse mount failure and permission/RTKit messages during session; session continued and Hyprland ran. |
| VMware 3D | `No 3D enabled` from VMware tools; session proceeded. |
| SDDM shutdown | `SDDM::Auth::ERROR_INTERNAL "Process crashed"` during the poweroff path (sddm-helper crash at shutdown); boot/session were healthy. |

---

## 5. What Phase 2 Proved

- The **repaired kernel** `6.6.164-leos-m4.18.9e` boots inside a real **LEOS live ISO** (the
  stock `Mark-Linux-0.0.3_dev … hotfix2` environment with the new kernel inserted).
- The **real initramfs and real live root** (`airootfs.sfs`) mounted correctly with the new
  kernel: ISO9660 → loop → SquashFS → overlay → systemd switch.
- **Real systemd** (262.2-1-arch) started on the new kernel and reached the **Graphical
  Interface** target; a graphical user session was brought up.
- **Wayland session** (xdg-desktop-portal-hyprland ↔ Hyprland) and **PipeWire** started.
- **Hyprland** compositor ran (`Hyprland is still running after 20s`; monitor `Virtual-1`,
  1280x800@60, focused).
- **Network** connectivity was exercised in the live session (NetworkManager/DHCP lease on
  `ens192`: 192.168.84.179).

## 6. What Phase 2 Did Not Prove

- Screen capture (VMware `captureScreen` requires guest operations login, which could not
  be performed on this VMX; Wayland/Hyprland log evidence was used instead).
- That the guest window/UI rendered via a specific compositor path; the individual app
  window requirement belongs to M4.18.10.
- Android container behavior, Binder inside the live session, APK install/launch — all
  belong to M4.18.9F / M4.18.10 and were out of phase-2 scope.

---

## 7. Conclusion

Phase 2 is **COMPLETE and PASS**. The repaired kernel `6.6.164-leos-m4.18.9e` has now been
proven to boot the real LEOS live environment end to end: kernel → initramfs → live root →
systemd → graphical session → Wayland/Hyprland → network → clean shutdown.

This is runtime evidence in the LEOS environment, not configuration or compilation alone.

**Next milestone gate:** M4.18.9F — Android container security & graphics integration —
now unblocked from the kernel side, pending the authorized privileged container work
(`/etc/subuid`, container ops, DRM/Wayland), and then M4.18.10 — first real APK as an
individual LEOS window.
