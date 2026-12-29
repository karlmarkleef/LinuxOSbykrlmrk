# M4.18.9C — Deployment Risk and Rollback Plan

**Project:** Mark Linux / LEOS
**Audit date:** 2026-12-07
**Mode:** planning only. No deployment, rollback, or host change was performed.
**Scope:** the next implementation phase after M4.18.9B, assuming the kernel
configuration is fixed and a disposable validation VM is authorized.
**Verdict:** the current kernel is **NOT SAFE** to deploy to the LEOS target or
the VMware validation VM. Deployment is **BLOCKED** until the boot-critical
configuration is corrected and validated in a disposable environment.

---

## 1. Current Deployment Posture

| Item | State | Deployment risk |
|------|-------|-----------------|
| Custom kernel `6.6.164-dirty` | Built, not deployed | **HIGH** — cannot mount SquashFS/EROFS/overlayfs; no VMware drivers |
| Module tree | Staged under `kernel/install/`, not installed | **HIGH** — not in `/lib/modules`; initramfs not rebuilt |
| `/boot/vmlinuz-linux` | Existing 2026-11-27 kernel | Known-good baseline; do not overwrite casually |
| GRUB/EFI | Unchanged | Protected; a bad kernel entry can make the VM unbootable |
| LXC container | Running, privileged, unconfined | **HIGH** — not a security boundary; restart risk after `lxcfs` removal |
| AOSP tree | Partial, missing closure | **HIGH** — no build; cannot produce Android userspace |
| Existing ISOs | Dec 6 `M4.17.1-hotfix2` | Protected; do not overwrite |

The safe assumption is that **the current kernel will fail to boot the LEOS
ISO**. Any deployment must be treated as an experiment in a disposable VM with
a snapshot, not as a production change.

---

## 2. Risk Register

### R1 — Kernel cannot mount the live root filesystem

- **Severity:** Critical
- **Evidence:** existing ISO contains `AIROOTFS.SFS` (SquashFS); current
  profile uses EROFS; `CONFIG_SQUASHFS`, `CONFIG_EROFS_FS`, `CONFIG_OVERLAY_FS`
  are unset.
- **Impact:** boot stops at rootfs mount; no userspace, no container, no APK.
- **Mitigation:** enable the filesystems and overlay before building; test in a
  disposable VM.
- **Rollback:** boot the previous kernel/ISO; no data change if the VM is
  disposable.

### R2 — VMware validation environment has no display/network/disk drivers

- **Severity:** High
- **Evidence:** `CONFIG_DRM_VMWGFX`, `CONFIG_VMXNET3`,
  `CONFIG_VMWARE_PVSCSI` unset; `CONFIG_FB` unset.
- **Impact:** no graphical console, no vmxnet3 NIC, no PVSCSI disk in VMware;
  validation may appear “hung” even if the kernel boots.
- **Mitigation:** enable the VMware drivers, or validate in QEMU with
  virtio-gpu/virtio-net/virtio-blk.
- **Rollback:** revert to the existing Arch kernel/ISO in the VM snapshot.

### R3 — Module/initramfs mismatch

- **Severity:** High
- **Evidence:** modules are staged under `kernel/install/lib/modules`, not in
  `/lib/modules`; no initramfs was regenerated.
- **Impact:** boot may fail to find modules or the rootfs; `modprobe` failures.
- **Mitigation:** install modules to the target rootfs, run `depmod`, regenerate
  the initramfs with the target kernel, and verify the module vermagic.
- **Rollback:** restore the previous `/lib/modules` and initramfs from backup.

### R4 — Bootloader/EFI corruption

- **Severity:** High
- **Evidence:** any kernel deployment may edit GRUB/EFI entries; these are
  protected resources.
- **Impact:** VM/host unbootable.
- **Mitigation:** take a VM snapshot; back up `/boot` and the GRUB config; use a
  separate boot entry; never edit the host EFI.
- **Rollback:** restore the snapshot or the backed-up boot files; use a
  recovery ISO.

### R5 — Binderfs mount failure

- **Severity:** Medium
- **Evidence:** the 9B instructions use the wrong target (`/dev/binder`) and
  fixed minors; no runtime test.
- **Impact:** no Binder devices; Android `servicemanager` fails.
- **Mitigation:** mount on a directory (`/dev/binderfs`), verify
  `binder-control`, create devices, test a transaction.
- **Rollback:** unmount binderfs; no persistent state.

### R6 — Container restart failure after `lxcfs` removal

- **Severity:** Medium
- **Evidence:** `lxcfs` removed at 16:23:36; service inactive; container still
  running from before the removal.
- **Impact:** a restart may fail or expose host `/proc` values; unclear until
  tested.
- **Mitigation:** reinstall `lxcfs` and validate on a snapshot before restarting
  the only running container.
- **Rollback:** restore the container rootfs/config snapshot; reinstall
  `lxcfs`.

### R7 — Privileged/unconfined container security

- **Severity:** High
- **Evidence:** `UNPRIVILEGED false`, `apparmor=unconfined`, `Seccomp: 0`,
  `NoNewPrivs: 0`, 36 capabilities, no effective limits.
- **Impact:** an Android userspace or malicious APK could attack the host
  kernel with a large surface.
- **Mitigation:** recreate as unprivileged with a confined AppArmor profile,
  seccomp, reduced capabilities, and cgroup v2 limits before running untrusted
  code.
- **Rollback:** stop the container and restore the previous definition; no host
  data should be shared.

### R8 — Storage exhaustion

- **Severity:** Medium
- **Evidence:** H: 84.6 GiB free; AOSP tree ~36 GiB; no build yet. A minimal
  build may fit, a full build likely will not.
- **Impact:** build failures, partial artifacts, possible host instability.
- **Mitigation:** measure build output, free space, and set a quota; do not
  delete existing artifacts without authorization.
- **Rollback:** remove only newly created build output with explicit
  authorization; keep source and ISOs.

### R9 — AOSP build closure failure

- **Severity:** High
- **Evidence:** missing `libcore`, ICU, sqlite, AIDL, `system/media`, device
  configs; `out/` only microfactory.
- **Impact:** build cannot start; wasted time/space.
- **Mitigation:** complete the defined closure and run `m nothing` before a
  full build.
- **Rollback:** keep the source; remove only `out/` with authorization.

### R10 — Non-reproducible kernel build

- **Severity:** Medium
- **Evidence:** 13 dirty files, no patch/commit, no build log, `.config` edited
  after `auto.conf`.
- **Impact:** cannot reproduce or audit the exact kernel; rollback target is
  ambiguous.
- **Mitigation:** commit/patch the source, rebuild clean, preserve the config
  and log, record checksums.
- **Rollback:** keep the existing kernel artifact and its checksums; do not
  overwrite until the new one is verified.

### R11 — Overwriting a protected ISO

- **Severity:** High
- **Evidence:** existing ISOs in `builds/iso/`, including
  `M4.17.1-hotfix2` (2026-12-06).
- **Impact:** loss of a known-good recovery/validation artifact.
- **Mitigation:** write new ISOs to a new filename; never overwrite; verify
  checksums before/after.
- **Rollback:** restore from backup; do not delete the old ISO.

### R12 — Further unauthorized host changes

- **Severity:** Medium
- **Evidence:** M4.18.9B already exceeded scope with `lxcfs` removal,
  subuid/subgid edits, and `linux-source-6.12`.
- **Impact:** host drift, audit failure, security posture changes.
- **Mitigation:** maintain a change log; require explicit authorization for
  every package/config change; prefer disposable VMs.
- **Rollback:** documented per-change restoration, not ad-hoc reversal.

---

## 3. Pre-Deployment Checklist

Do not start until every item is checked:

### 3.1 Authorization

- [ ] New explicit authorization for kernel rebuild/deployment.
- [ ] Confirmation that the target is a **disposable VM**, not the main system.
- [ ] Confirmation that item 1 (H: expansion) remains denied.
- [ ] Confirmation that existing VMware VMs and ISOs are not modified.

### 3.2 Artifact integrity

- [ ] Kernel source is clean or the dirty diff is committed/patched.
- [ ] `.config` is regenerated with `make olddefconfig`.
- [ ] Required options are present: SquashFS, EROFS, overlayfs, user namespaces,
      VMware drivers (or QEMU virtio).
- [ ] `scripts/extract-ikconfig arch/x86/boot/bzImage` matches the intended
      config.
- [ ] `bzImage`, `vmlinux`, `System.map`, modules, and checksums are recorded.
- [ ] Build log is preserved.

### 3.3 Boot environment

- [ ] VM snapshot taken.
- [ ] Existing `/boot` and `/lib/modules` backed up.
- [ ] GRUB config backed up; a separate boot entry is used.
- [ ] Initramfs regenerated for the target kernel.
- [ ] Recovery ISO/USB available.

### 3.4 Runtime validation

- [ ] `uname -a` shows the expected kernel.
- [ ] The live rootfs mounts (SquashFS or EROFS).
- [ ] Overlay writable root works.
- [ ] `mkdir -p /dev/binderfs && mount -t binder binder /dev/binderfs` works.
- [ ] `ls -l /dev/binderfs` shows `binder-control`.
- [ ] Container starts; `/dev/binderfs` is visible inside.
- [ ] `dmesg` has no Binder/DRM/rootfs errors.

### 3.5 Security

- [ ] Container is unprivileged or explicitly isolated.
- [ ] AppArmor/seccomp are confined.
- [ ] cgroup v2 limits are effective (`memory.max`, `cpu.max`, `pids.max`).
- [ ] No untrusted APK is installed.

---

## 4. Rollback Plan

### 4.1 Kernel rollback

1. Reboot and select the previous kernel entry in GRUB (or restore the VM
   snapshot).
2. Restore `/boot/vmlinuz-*`, `/boot/initramfs-*`, and `/lib/modules/*` from
   the backup.
3. Re-run `depmod` and the initramfs generator for the restored kernel.
4. Verify `uname -a` and boot logs.
5. Do not delete the new kernel artifact until the rollback is confirmed; keep
   it for forensics.

### 4.2 Container rollback

1. Stop the container only after a snapshot/backup.
2. Restore `/var/lib/lxc/marklinux-android/config` and rootfs from the
   pre-change backup.
3. Reinstall `lxcfs` if the restart fails.
4. Verify `lxc-info`, network, and `/proc/meminfo` inside the container.
5. Do not restart the only running container without a backup.

### 4.3 Binderfs rollback

1. Unmount `/dev/binderfs`.
2. Remove any binder device nodes created for the test.
3. Restart the container if it was configured with binder mounts.
4. No persistent data is expected; verify no stale mounts remain.

### 4.4 AOSP rollback

1. Keep the source tree; do not delete repos.
2. Remove only newly created `out/` content with explicit authorization.
3. Restore the manifest revision if it was changed.
4. Preserve build logs and checksums for diagnosis.

### 4.5 Host configuration rollback

| Change | Rollback | Authorization |
|--------|----------|---------------|
| `lxcfs` removed | `apt install lxcfs`, verify service | Required |
| `/etc/subuid`/`subgid` edited | Restore from backup; normalize ranges | Required |
| `linux-source-6.12` installed | `apt remove linux-source-6.12` | Required |
| Build deps installed | Leave installed (harmless) or remove with authorization | Optional |
| LXC/Weston installed | Leave installed; they are approved infrastructure | N/A |

Do not reverse any change during the audit. The audit’s role is to record, not
to repair.

---

## 5. Validation Gates

### Gate 1 — Disposable boot

- Kernel boots in a disposable VM.
- Rootfs mounts; overlay works.
- `uname -a` matches.
- No kernel panic, no missing-rootfs error.

### Gate 2 — Binder runtime

- binderfs mounts on a directory.
- `binder-control` exists; devices can be created.
- A Binder transaction test passes.
- `dmesg` is clean.

### Gate 3 — Container runtime

- Container starts with the fixed config.
- `/dev/binderfs` and `/dev/dri` are visible.
- cgroup limits are effective.
- Weston/Hyprland or a headless Wayland compositor is reachable.

### Gate 4 — Android userspace

- `init`, `servicemanager`, `zygote`, `system_server`, `installd` start.
- `pm` and `am` are available.
- `pm list packages` works.

### Gate 5 — First APK

- A known-good APK installs via `pm install`.
- `am start` launches it.
- `dumpsys activity` shows it.
- A surface/frame or log proves execution.

No gate may be skipped. A failure at Gate 1 blocks all later gates.

---

## 6. Verdict

| Question | Verdict |
|----------|---------|
| Is the current kernel safe to deploy to LEOS? | **NO — FAILED** |
| Is it safe to test in a disposable VM? | **Only after config fixes and with a snapshot** |
| Is the VMware validation environment ready? | **NO — missing vmwgfx/vmxnet3/pvscsi** |
| Is the container ready for untrusted Android apps? | **NO — privileged/unconfined/no limits** |
| Is AOSP ready to build? | **NO — closure missing** |
| Is a rollback plan feasible? | **YES — with snapshots, backups, and a recovery ISO** |
| Can deployment proceed without new authorization? | **NO** |

**Overall: deployment is BLOCKED.** The correct next action is a disposable-VM
kernel fix and boot validation, not a deployment to the LEOS target or the
existing VMware VM. All rollback steps require explicit authorization and must
preserve the existing ISOs, bootloader, and VM state.

---

*End of deployment risk and rollback plan.*
