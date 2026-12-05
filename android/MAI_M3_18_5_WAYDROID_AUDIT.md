# MAI M3.18.5 — Waydroid Audit

**Status:** PLANNED — BLOCKED BY SSH CONNECTIVITY  
**Date:** 2026-11-21  
**VM:** `marklinux-main` — Waydroid installed, not initialized

---

## 1. Waydroid Installation Status

| Package | Version | Status |
|---------|---------|--------|
| waydroid | 1.6.x | Installed |
| lxc | Installed | Installed |
| android-tools | Installed | Installed |
| dnsmasq | Installed | Installed |
| python-gbinder | Installed | Installed |
| libgbinder | Installed | Installed |

---

## 2. Container Status

| Component | Status |
|-----------|--------|
| Waydroid container | NOT INITIALIZED |
| Android image | NOT DOWNLOADED |
| Container config | NOT CONFIGURED |
| Binder device mapping | NOT CONFIGURED |

---

## 3. Next Steps (After SSH Fix)

1. SSH into VM
2. Load binder module: `modprobe binder_linux`
3. Mount binderfs
4. Initialize Waydroid: `waydroid container init`
5. Start Waydroid: `waydroid container start`
6. Verify Android boot: `waydroid status`

---

## 4. Files Created

- `android/MAI_M3_18_5_WAYDROID_AUDIT.md` — this document

No source code changes.