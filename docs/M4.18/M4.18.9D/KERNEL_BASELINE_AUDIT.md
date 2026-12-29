# M4.18.9D — Kernel Baseline Audit

**Project:** Mark Linux / LEOS
**Milestone:** M4.18.9D — Kernel Configuration Repair
**Kernel source:** `H:\LinuxOSbykrlmrk\kernel\linux-gregkh`
**Audit date:** 2026-12-07 (host local UTC+07)
**Mode:** read-only with respect to existing kernel artifacts. No kernel build,
deployment, or boot was performed.
**Verdict:** baseline **VERIFIED**; boot capability **FAILED** (configuration
missing the live-root, container, and VMware requirements). Repair documented
in `KERNEL_CONFIG_REPAIR.md`.

---

## 1. Scope and Method

This audit revalidates the kernel state reported in M4.18.9B/M4.18.9C instead
of assuming it. Evidence was collected from:

- `git describe`, `git log`, `git status`, `git diff --stat` in the kernel tree.
- `.config`, `include/config/auto.conf`, `include/generated/autoconf.h`.
- `vmlinux`, `arch/x86/boot/bzImage`, `System.map`, `readelf`, `strings`.
- `kernel/install/lib/modules/6.6.164-dirty/`.
- The actual Kconfig tree (`fs/`, `init/`, `drivers/`).
- The LEOS ISO profile (`os/arch-base/profiles/*/profiledef.sh`).
- The existing ISO (`builds/iso/...M4.17.1-hotfix2.iso`) SquashFS superblock.

All commands were read-only. Kconfig validation was performed on a **copy** of
`.config`; the live `.config` and all build artifacts retained their original
checksums and mtimes (verified before/after).

---

## 2. Source Identity

| Property | Value | Evidence |
|----------|-------|----------|
| `git describe` | `v6.6.164-dirty` | `git describe --tags --always --dirty` |
| Commit | `5988c32aec6c8c13172e7cbec889a6f68e1baf6c` | `git log -1` |
| Tag | `v6.6.164` resolves to the same commit | `git rev-parse 'v6.6.164^{}'` |
| Branch | `linux-6.6.y` | `git worktree list` |
| Commit date | 2026-12-06 09:03:58 +0900 | `git log -1 --date=iso` |
| Commit subject | `Linux 6.6.164` | `git log -1` |
| Source size | ~2.4 GiB (`.git` 252 MiB) | `du -sh` |
| Build host | `DESKTOP-VK88JP7`, Debian 13, WSL2 | `uname -a`, `/etc/os-release` |
| Toolchain | `gcc (Debian 14.2.0-19) 14.2.0`, GNU ld 2.44 | `strings vmlinux` |
| Build resources | 12 vCPU, 15 GiB RAM | `nproc`, `free -h` |

---

## 3. Source Modifications (`-dirty`)

`git status --short` reports **13 modified files**, all uncommitted:

```
 M include/uapi/linux/netfilter/xt_CONNMARK.h
 M include/uapi/linux/netfilter/xt_DSCP.h
 M include/uapi/linux/netfilter/xt_MARK.h
 M include/uapi/linux/netfilter/xt_RATEEST.h
 M include/uapi/linux/netfilter/xt_TCPMSS.h
 M include/uapi/linux/netfilter_ipv4/ipt_ECN.h
 M include/uapi/linux/netfilter_ipv4/ipt_TTL.h
 M include/uapi/linux/netfilter_ipv6/ip6t_HL.h
 M net/netfilter/xt_DSCP.c
 M net/netfilter/xt_HL.c
 M net/netfilter/xt_RATEEST.c
 M net/netfilter/xt_TCPMSS.c
 M tools/memory-model/litmus-tests/Z6.0+pooncelock+poonceLock+pombonce.litmus
```

Diffstat: **423 insertions, 796 deletions**. `git diff -w` still reports
**422 insertions, 795 deletions**, so the changes are not whitespace-only.

These modifications are unrelated to Binder, filesystems, or VMware support.
They are preserved in place and must not be reverted without authorization.
For a reproducible build they must be either:

1. committed/patch-recorded and applied to a clean checkout, or
2. excluded by building a clean `v6.6.164` worktree (recommended; see
   `BUILD_READINESS.md`).

---

## 4. Configuration State

### 4.1 Provenance

| File | Size | mtime (local) |
|------|------|---------------|
| `.config` | 140,000 | 2026-12-07 16:33:50 |
| `include/config/auto.conf` | 41,674 | 2026-12-07 16:27:52 |
| `include/generated/autoconf.h` | 54,958 | 2026-12-07 16:27:52 |
| `vmlinux` | 51,064,792 | 2026-12-07 16:37:58 |
| `arch/x86/boot/bzImage` | 13,157,376 | 2026-12-07 16:38:13 |

The live `.config` was edited at **16:33:50**, six minutes after the build-time
configuration was generated at **16:27:52**. It is therefore **not** an
authoritative record of the compiled kernel. This is the same defect recorded
in M4.18.9C and is not repaired by 9D; the 9D validated config is a separate,
versioned file.

### 4.2 Dangling symbols

The live `.config` ends with:

```
CONFIG_ASHMEM=y
CONFIG_FS_BINDER=y
```

Neither symbol exists in this Linux 6.6 tree:

- `grep -R '^config ASHMEM' --include=Kconfig .` → no match.
- `grep -R '^config FS_BINDER' --include=Kconfig .` → no match.
- `drivers/staging/android/` does not exist.
- Neither symbol appears in `auto.conf`, `autoconf.h`, or `nm vmlinux`.

They were hand-added after the build and had no effect. Android 14 uses
`memfd`/`ASharedMemory`, not `/dev/ashmem`.

### 4.3 Checksums (as found)

| Artifact | SHA-256 |
|----------|---------|
| `.config` | `c8fd8cf47fbed09d19c239d8b66bd54e2ac8ad8cf73b8105d28ceeecf2151e19` |
| `auto.conf` | `455eeaaa9aba07a1d5ea487185ad73f6943258267b40c2ea193909c6f6a582d0` |
| `autoconf.h` | `6af4b3158d9409d4db24d267f469ec02c046a0761ea3946dd848cc4a48aa20f4` |
| `arch/x86/boot/bzImage` | `54afcb6ab92ef9d2defeb63eda3b522b0a1d778701c2a8b49e48afdcbe453592` |
| `vmlinux` | `7e02aaf5b77f13036a6608c93fc41220f1b8b9e85c548e7493394c18dc509ebb` |
| `System.map` | `539a13e9900551ea9cc278815297162e937905b27b6e0f0854cee40c1893d0ee` |

`vmlinux` build ID: `044b64ac3ef3208b67c90e145b1ef872cfc17fe7`.
Build string: `Linux version 6.6.164-dirty ... #2 SMP PREEMPT_DYNAMIC
Mon Dec 7 16:36:36 +07 2026`.

---

## 5. Module Staging

| Property | Value |
|----------|-------|
| Staging path | `kernel/install/lib/modules/6.6.164-dirty/` |
| Kernel release | `6.6.164-dirty` |
| `.ko` files | **9** |
| Modules | `x86_pkg_temp_thermal`, `efivarfs`, `iptable_nat`, `nf_log_syslog`, `xt_addrtype`, `xt_LOG`, `xt_mark`, `xt_MASQUERADE`, `xt_nat` |
| `modules.builtin` | includes `kernel/drivers/android/binder.ko`, `kernel/net/vmw_vsock/*.ko` |
| Vermagic | `6.6.164-dirty SMP preempt mod_unload` |
| Installed to `/lib/modules` | **No** |

The staging tree is small and does not contain the VMware or filesystem
drivers, because those were disabled at build time. Binder and vsock are
built-in and therefore correctly absent from the `.ko` list.

---

## 6. LEOS Boot Requirements

### 6.1 Current build profiles

Both `os/arch-base/profiles/base/profiledef.sh` and
`os/arch-base/profiles/desktop/profiledef.sh` contain:

```bash
airootfs_image_type="erofs"
airootfs_image_tool_options=('-zlzma,109' -E 'ztailpacking')
```

Read-only EROFS with **microLZMA** compression and tail-packing is therefore the
current live-root format.

### 6.2 Existing ISO

`builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.17.1-hotfix2.iso`
(2,170,415,104 bytes, 2026-12-06) contains:

- `/marklinux/x86_64/airootfs.sfs` — SquashFS, 2,078,416,896 bytes.
- SquashFS superblock: magic `0x73717368`, block size 1,048,576,
  **compression id 4 = XZ** (read directly from the ISO).
- `/marklinux/boot/x86_64/vmlinuz-linux` — 17,441,280 bytes (stock Arch kernel,
  not the custom 13,157,376-byte `bzImage`).

So the kernel must support **both** SquashFS/XZ (existing artifact) and
EROFS/microLZMA (current profile).

### 6.3 Boot chain

```
BIOS/UEFI → GRUB/Syslinux → bzImage + initramfs
          → initramfs mounts airootfs (EROFS or SquashFS)
          → overlayfs provides the writable root
          → switch_root → systemd → Hyprland/LEOS desktop
```

If the kernel cannot mount EROFS/SquashFS or overlay, boot stops before
userspace. If user namespaces are missing, unprivileged containers cannot run.
If vmwgfx/vmxnet3/pvscsi are missing, the VMware validation VM has no display,
network, or PVSCSI disk.

---

## 7. Boot-Critical Gaps (as found)

Verified against the actual Kconfig tree and live `.config`:

| Requirement | Symbol | Base value | Consequence |
|-------------|--------|------------|-------------|
| Existing ISO rootfs | `CONFIG_SQUASHFS` | **not set** | Existing ISO cannot mount |
| SquashFS XZ codec | `CONFIG_SQUASHFS_XZ` | **not set** | Existing ISO uses XZ |
| Current profile rootfs | `CONFIG_EROFS_FS` | **not set** | New ISO cannot mount |
| EROFS LZMA codec | `CONFIG_EROFS_FS_ZIP_LZMA` | **not set** | Profile uses `-zlzma` |
| Writable live root | `CONFIG_OVERLAY_FS` | **not set** | ArchISO overlay fails |
| Unprivileged containers | `CONFIG_USER_NS` | **not set** | No user namespaces |
| Container memory limits | `CONFIG_MEMCG` | **not set** | No memory controller |
| LXC bridge | `CONFIG_BRIDGE` | **not set** | `lxcbr0` cannot be created |
| LXC veth pairs | `CONFIG_VETH` | **not set** | Container networking fails |
| VMware display | `CONFIG_DRM_VMWGFX` | **not set** | No VMware SVGA |
| DRM console | `CONFIG_DRM_FBDEV_EMULATION` | **not set** | No fbdev/fbcon on DRM |
| Framebuffer console | `CONFIG_FRAMEBUFFER_CONSOLE` | **not set** | No graphical console |
| VMware NIC | `CONFIG_VMXNET3` | **not set** | No vmxnet3 network |
| VMware disk | `CONFIG_VMWARE_PVSCSI` | **not set** | No PVSCSI controller |

Present and verified (not exhaustive): `EXT4_FS`, `ISO9660_FS`,
`BLK_DEV_LOOP`, `BLK_DEV_INITRD`, `DEVTMPFS`/`DEVTMPFS_MOUNT`, `EFI`/`EFI_STUB`,
`VIRTIO`/`VIRTIO_PCI`/`VIRTIO_BLK`/`VIRTIO_NET`, `SCSI`/`SCSI_VIRTIO`,
`ATA`/`SATA_AHCI`/`ATA_PIIX`, `E1000`/`E1000E`, `INPUT_EVDEV`,
`KEYBOARD_ATKBD`, `MOUSE_PS2`, `VT`/`VT_CONSOLE`, `SERIAL_8250`,
`CGROUPS`/`CGROUP_DEVICE`/`CGROUP_PIDS`, `NAMESPACES` and UTS/IPC/PID/NET
namespaces, `SECCOMP`/`SECCOMP_FILTER`, `MODULES`, `BINFMT_ELF`/`BINFMT_SCRIPT`,
`TMPFS`, `PROC_FS`/`SYSFS`, `SECURITY`/`SECURITY_SELINUX`/`SECURITY_APPARMOR`
(as applicable), `ANDROID_BINDER_IPC`, `ANDROID_BINDERFS`, `VSOCKETS`.

---

## 8. Findings

1. The kernel artifact is genuine and traceable to `v6.6.164` plus 13 dirty
   files; it is not a fabricated or stale artifact.
2. The `.config` is not authoritative: it was edited after `auto.conf`, and it
   contains two dangling symbols that never existed in this tree.
3. The built kernel is **not bootable for LEOS** in its current configuration:
   it supports neither the existing SquashFS/XZ ISO nor the current
   EROFS/microLZMA profile, and it lacks overlayfs, user namespaces, LXC
   networking, and all three VMware drivers.
4. Binder and vsock are genuinely built-in and are not part of the boot gap.
5. The module staging tree matches the `6.6.164-dirty` release but is
   incomplete for a distributable kernel; the repaired build will stage a
   complete versioned tree.

---

## 9. Verdict

| Question | Verdict |
|----------|---------|
| Is the source identity established? | **YES — VERIFIED** |
| Are the build artifacts genuine? | **YES — VERIFIED** |
| Is the live `.config` authoritative? | **NO — FAILED** |
| Does the kernel boot the existing ISO? | **NO — FAILED** (no SquashFS) |
| Does it boot the current EROFS profile? | **NO — FAILED** (no EROFS) |
| Does it support overlay/user namespaces? | **NO — FAILED** |
| Does it support VMware display/NIC/disk? | **NO — FAILED** |
| Is Binder built in? | **YES — VERIFIED (config)** |
| Is the module tree consistent? | **YES — VERIFIED** |

**Overall: baseline PARTIALLY VERIFIED; boot readiness FAILED.** The repair
target is defined in `KERNEL_CONFIG_REPAIR.md` and validated in
`KERNEL_CONFIG_DIFF.md`.

---

*End of kernel baseline audit.*
