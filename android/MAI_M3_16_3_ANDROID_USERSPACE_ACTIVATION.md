# MAI M3.16.3 — Waydroid and Android Userspace Activation

**Status:** PLANNED — BLOCKED BY VM BOOT  
**Date:** 2026-11-21  
**Dependency:** Arch Linux boot issue unresolved (see M3.16.1); binder kernel modules not loaded

---

## 1. Waydroid Installation Status

Waydroid was installed during M3.15.3 via pacman:

| Package | Version | Status |
|---------|---------|--------|
| waydroid | 1.6.x | Installed |
| lxc | Installed | Installed |
| android-tools | Installed | Installed |
| dnsmasq | Installed | Installed |
| python-gbinder | Installed | Installed |
| libgbinder | Installed | Installed |

---

## 2. Android Image Status

**NOT DOWNLOADED** — Waydroid container initialization requires downloading an Android system image. This was not performed because:

1. The VM does not boot to multi-user.target (see M3.16.1)
2. Binder kernel modules are not loaded
3. Network connectivity is not available in the guest

---

## 3. Container Dependencies

| Dependency | Status | Notes |
|------------|--------|-------|
| binder_linux kernel module | Installed (DKMS) | Not loaded |
| ashmem_linux kernel module | Not installed | Alternative: memfd |
| LXC | Installed | Ready |
| Network (dnsmasq) | Installed | Not configured |
| BinderFS mount | Not configured | Not mounted |

---

## 4. Next Steps (Upon VM Boot Fix)

1. Load binder kernel module: `modprobe binder_linux`
2. Mount binderfs: `mount -t binder binder /dev/binderfs` or `systemd-tmpfiles --create`
3. Initialize Waydroid: `waydroid container init`
4. Start Waydroid: `waydroid container start`
5. Verify Android boot: `waydroid status`
6. Verify SSH access to container

---

## 5. Files Created

- `android/MAI_M3_16_3_ANDROID_USERSPACE_ACTIVATION.md` — this document

No source code changes.