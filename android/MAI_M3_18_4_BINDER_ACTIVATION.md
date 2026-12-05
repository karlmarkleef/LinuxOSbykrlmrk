# MAI M3.18.4 — Binder Kernel Validation

**Status:** PLANNED — BLOCKED BY SSH CONNECTIVITY  
**Date:** 2026-11-21  
**Dependency:** SSH access to VM not working (see M3.18.2)

---

## 1. Binder Support Status

| Component | Status |
|-----------|--------|
| binder_linux-dkms | Installed (AUR) |
| ashmem_linux-dkms | Install attempted (AUR package not found) |
| Module loaded | NOT VERIFIED (SSH not accessible) |
| /dev/binder device | NOT VERIFIED |
| /dev/hwbinder device | NOT VERIFIED |
| /dev/vndbinder device | NOT VERIFIED |
| /dev/binderfs filesystem | NOT VERIFIED |
| /sys/fs/binder mount | NOT VERIFIED |

---

## 2. Validation Plan

Once SSH access is restored:

1. Load binder module: `modprobe binder_linux`
2. Verify device: `ls /dev/binder /dev/hwbinder /dev/vndbinder`
3. Mount binderfs: `mount -t binder binder /sys/fs/binder`
4. Verify permissions: `ls -la /dev/binder`
5. Test Binder transactions

---

## 3. Ashmem Support

Ashmem may not be required for modern Android runtimes (which use memfd instead). Will verify once SSH is functional.

---

## 4. Files Created

- `android/MAI_M3_18_4_BINDER_ACTIVATION.md` — this document

No source code changes.