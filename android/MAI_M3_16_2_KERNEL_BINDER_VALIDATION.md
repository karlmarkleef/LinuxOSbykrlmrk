# MAI M3.16.2 — Kernel and Binder Deep Validation

**Status:** PARTIALLY COMPLETE — SOURCE LEVEL ONLY  
**Date:** 2026-11-21  
**Dependency:** Arch Linux boot issue unresolved (see M3.16.1)

---

## 1. Kernel Configuration (Installed System)

| Field | Value | Verified |
|-------|-------|----------|
| Kernel version | 7.3.5-arch1-1 | YES (pacman installed) |
| Architecture | x86_64 | YES |
| Kernel modules directory | `/usr/lib/modules/7.3.5-arch1-1/` | YES |

### Kernel Modules Installed

| Module | Status |
|--------|--------|
| binder_linux (DKMS) | Installed (AUR) |
| ashmem_linux (DKMS) | Install attempted (AUR package not found) |
| vmw_pvscsi | Available |
| mptspi | Available |
| vmwgfx | Available |
| e1000 | Available |
| vmw_vmci | Available |
| vmw_balloon | Available |

---

## 2. Binder Support Assessment

### 2.1 Binder DKMS

`binder_linux-dkms` was installed from AUR during M3.15.3. The DKMS module source is at `/var/lib/dkms/binder/`.

### 2.2 Binder Device Availability

**NOT VERIFIED** — Cannot verify because the VM does not boot to multi-user.target (see M3.16.1).

Expected devices when running:
| Device | Expected Path | Status |
|--------|--------------|--------|
| Binder | `/dev/binder` | NOT VERIFIED |
| HwBinder | `/dev/hwbinder` | NOT VERIFIED |
| VndBinder | `/dev/vndbinder` | NOT VERIFIED |
| BinderFS | `/dev/binderfs` | NOT VERIFIED |
| BinderFS mount | `/sys/fs/binder` | NOT VERIFIED |

### 2.3 Ashmem Support

`ashmem_linux-dkms` was NOT successfully installed (AUR package lookup failed).

Alternative: `memfd_create()` system call is available in kernel 7.3.5 for shared memory without ashmem.

---

## 3. Namespace and Cgroup Support

| Feature | Kernel Support | Status |
|---------|---------------|--------|
| User namespaces | YES (CONFIG_USER_NS) | NOT VERIFIED |
| PID namespaces | YES (CONFIG_PID_NS) | NOT VERIFIED |
| Mount namespaces | YES (CONFIG_MNT_NS) | NOT VERIFIED |
| Network namespaces | YES (CONFIG_NET_NS) | NOT VERIFIED |
| Cgroups v2 | YES (CONFIG_CGROUP_V2) | NOT VERIFIED |
| Seccomp | YES (CONFIG_SECCOMP) | NOT VERIFIED |

---

## 4. Filesystem Support

| Feature | Status |
|---------|--------|
| Btrfs | YES (root filesystem) |
| EFI/FAT32 | YES (/boot/efi) |
| TMPFS | YES |

---

## 5. Files Created

- `android/MAI_M3_16_2_KERNEL_BINDER_VALIDATION.md` — this document

No source code changes.