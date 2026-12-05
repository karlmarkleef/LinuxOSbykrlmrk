# MAI M3.17.7 — Android Userspace Activation

**Status:** PLANNED — BLOCKED BY SSH CONNECTIVITY  
**Date:** 2026-11-21  
**VM:** `marklinux-main` — Boots normally, SSH connectivity not verified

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

**NOT DOWNLOADED** — Waydroid container initialization requires downloading an Android system image. Not performed because:

1. SSH access to VM not working
2. Binder kernel modules not loaded/verified
3. Container dependencies not validated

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

## 4. Next Steps (After SSH Fix)

1. SSH into VM: `ssh root@172.19.163.52`
2. Load binder module: `modprobe binder_linux`
3. Mount binderfs: `mount -t binder binder /sys/fs/binder`
4. Initialize Waydroid: `waydroid container init`
5. Start Waydroid: `waydroid container start`
6. Verify Android boot: `waydroid status`
7. Verify SSH access to container

---

## 5. Files Created

- `android/MAI_M3_17_7_ANDROID_USERSPACE.md` — this document

No source code changes.