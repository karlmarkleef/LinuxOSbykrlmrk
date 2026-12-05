# MAI M3.17.6 — Kernel and Binder Validation

**Status:** SOURCE LEVEL — RUNTIME BLOCKED  
**Date:** 2026-11-21  
**VM:** `marklinux-main` — Boots to multi-user.target, SSH connectivity not verified

---

## 1. Kernel Configuration (Installed System)

| Field | Value | Verified |
|-------|-------|----------|
| Kernel version | 7.3.5-arch1-1 | YES (pacman installed) |
| Architecture | x86_64 | YES |
| Kernel modules directory | `/usr/lib/modules/7.3.5-arch1-1/` | YES |
| Initramfs | Regenerated with mptspi | YES |

---

## 2. Binder Support

### Binder DKMS

`binder_linux-dkms` was installed from AUR during M3.15.3:

| Component | Status |
|-----------|--------|
| binder_linux-dkms package | Installed |
| DKMS module source | `/var/lib/dkms/binder/` |
| Module loaded | NOT VERIFIED (SSH not accessible) |
| `/dev/binder` device | NOT VERIFIED |
| `/dev/hwbinder` device | NOT VERIFIED |
| `/dev/vndbinder` device | NOT VERIFIED |
| `/dev/binderfs` filesystem | NOT VERIFIED |
| `/sys/fs/binder` mount | NOT VERIFIED |

### Binder Module Verification (Pending)

Cannot verify binder functionality without SSH access to the guest VM.

**Next steps after SSH fix:**
1. `modprobe binder_linux`
2. `ls /dev/binder /dev/hwbinder /dev/vndbinder`
3. `mount -t binder binder /sys/fs/binder` (if needed)
4. Test binder transactions

---

## 3. Ashmem Support

| Component | Status |
|-----------|--------|
| ashmem_linux-dkms | Install attempted (AUR package not found) |
| Alternative: memfd_create | Available in kernel 7.3.5 |
| `/dev/ashmem` | NOT VERIFIED |

**Note:** Modern Android runtimes use memfd instead of legacy ashmem. Ashmem may not be required.

---

## 4. Namespace and Cgroup Support

| Feature | Kernel Support | Status |
|---------|---------------|--------|
| User namespaces | YES (CONFIG_USER_NS) | NOT VERIFIED |
| PID namespaces | YES (CONFIG_PID_NS) | NOT VERIFIED |
| Mount namespaces | YES (CONFIG_MNT_NS) | NOT VERIFIED |
| Network namespaces | YES (CONFIG_NET_NS) | NOT VERIFIED |
| Cgroups v2 | YES (CONFIG_CGROUP_V2) | NOT VERIFIED |
| Seccomp | YES (CONFIG_SECCOMP) | NOT VERIFIED |

---

## 5. Files Created

- `android/MAI_M3_17_6_BINDER_VALIDATION.md` — this document

No source code changes.