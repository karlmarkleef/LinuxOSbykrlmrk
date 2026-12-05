# MAI M3.16.4 — Android System Services Validation

**Status:** PLANNED — BLOCKED BY VM BOOT  
**Date:** 2026-11-21  
**Dependency:** Android userspace not activated (see M3.16.3)

---

## 1. Android System Services (Expected)

When Waydroid is running, the following Android services should be available:

| Service | Expected Command | Status |
|---------|-----------------|--------|
| Package Manager | `pm list packages` | NOT VERIFIED |
| Activity Manager | `am` commands | NOT VERIFIED |
| SurfaceFlinger | SurfaceFlinger process | NOT VERIFIED |
| Binder Service Manager | `servicemanager` | NOT VERIFIED |
| ART Runtime | `/system/bin/app_process` | NOT VERIFIED |
| Bionic libc | `/system/lib/libc.so` | NOT VERIFIED |

---

## 2. Android Diagnostic Tools

| Tool | Status |
|------|--------|
| adb | Available (android-tools package) |
| lxc-attach | Available (lxc package) |
| waydroid shell | Available (waydroid package) |

---

## 3. Acceptance Criteria (Not Yet Met)

- [ ] Android container initializes
- [ ] Container starts
- [ ] Android userspace boots
- [ ] `sys.boot_completed` = 1
- [ ] Package Manager responds to `pm list packages`
- [ ] Activity Manager responds to `am` commands
- [ ] SurfaceFlinger is running
- [ ] Binder service manager is accessible

---

## 4. Files Created

- `android/MAI_M3_16_4_ANDROID_SYSTEM_SERVICES.md` — this document

No source code changes.