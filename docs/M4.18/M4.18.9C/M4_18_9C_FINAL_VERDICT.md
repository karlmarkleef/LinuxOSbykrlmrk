# M4.18.9C — Final Verdict

**Project:** Mark Linux / LEOS
**Milestone audited:** M4.18.9B
**Audit milestone:** M4.18.9C
**Audit date:** 2026-12-07
**Audit mode:** read-only
**Reports:** 10 independent audit reports in `docs/M4.18/M4.18.9C/`

---

## 1. Executive Verdict

**M4.18.9B is PARTIALLY VERIFIED as infrastructure work and FAILED as an
Android-readiness milestone.**

The milestone produced real pieces:

- LXC 6.0.4 with a working `lxcbr0` and a running Ubuntu 22.04.5 container.
- A genuine Linux 6.6.164 kernel build with Binder and vsock compiled in.
- A partial AOSP checkout whose 39 repositories are all pinned to
  `android-14.0.0_r30`.
- 149 host-side Rust unit tests passing.

But it did **not** produce:

- a kernel that can boot the LEOS live image,
- an operational Binder runtime,
- a buildable AOSP userspace,
- a graphics/audio/input runtime,
- an installed or launched APK.

Several 9B success claims are contradicted by primary evidence: ASHMEM and
FS_BINDER do not exist in Linux 6.6, the test total is 149 not 140, formatting
is not clean, `lxcfs` is not active, and the AOSP tree is ~36 GiB with a
missing dependency closure, not a ~12 GiB closed sync.

The milestone-level “all deliverables complete” declaration is **not
supportable**.

---

## 2. The Seven Required Answers

### 2.1 Is the kernel safe for a disposable boot?

**NO for the intended LEOS image.**

The kernel is a real, non-malicious artifact and can be handled safely, but it
cannot boot the LEOS live root filesystem:

- The existing ISO contains `AIROOTFS.SFS` (SquashFS, 2,078,416,896 bytes).
  `CONFIG_SQUASHFS` is **not set**.
- The current profile sets `airootfs_image_type="erofs"`. `CONFIG_EROFS_FS` is
  **not set**.
- `CONFIG_OVERLAY_FS` is **not set**, so the ArchISO writable-root overlay
  cannot work.
- `CONFIG_USER_NS` is **not set**, blocking unprivileged container/sandbox
  models.
- `CONFIG_DRM_VMWGFX`, `CONFIG_VMXNET3`, and `CONFIG_VMWARE_PVSCSI` are **not
  set**, so the VMware validation environment has no VMware display, NIC, or
  disk controller.

It is **conditionally safe to test in a fully isolated disposable VM with a
purpose-built ext4 rootfs and virtio devices**, but that would not validate
LEOS. It is **not safe to deploy** to the LEOS target or the existing VMware
VM in its current configuration.

**Verdict: FAILED for LEOS boot; deployment BLOCKED.**

### 2.2 Is Binder operational?

**NO — UNVERIFIED.**

What is verified:

- `CONFIG_ANDROID_BINDER_IPC=y`
- `CONFIG_ANDROID_BINDERFS=y`
- `CONFIG_ANDROID_BINDER_DEVICES="binder,hwbinder,vndbinder"`
- Binder symbols in `vmlinux`
- Binder built-in, not a module

What is not verified:

- binderfs was never mounted;
- no `/dev/binder`, `/dev/hwbinder`, `/dev/vndbinder`, or `binder-control`;
- no Android `servicemanager`;
- no Binder transaction has ever run;
- no container Binder mount is configured (the lines are commented out).

The 9B report’s ASHMEM/FS_BINDER claims are false: neither symbol exists in
Linux 6.6. Its mount command (`mount -t binder binder /dev/binder`) and fixed
minor numbers (10:232/233/234) are technically wrong. Binderfs needs a
directory target, and its minors are dynamic.

**Verdict: configuration PARTIALLY VERIFIED; operation FAILED/UNVERIFIED.**

### 2.3 Is LXC ready?

**PARTIALLY — the LXC runtime is ready; the Android container is not.**

Verified:

- LXC 6.0.4, `lxcbr0` up at `10.0.3.1/24`, dnsmasq running;
- container `marklinux-android` RUNNING, PID 50265, IP `10.0.3.242`;
- Ubuntu 22.04.5, systemd, network working.

Not ready:

- privileged (`UNPRIVILEGED false`);
- `apparmor=unconfined`, no seccomp, `NoNewPrivs: 0`;
- 36 capabilities;
- `memory.max=max`, `cpu.max=max`, `pids.max=max` — the configured limits did
  not apply;
- no `/dev/dri`, no Wayland socket, no Weston process;
- no Binder nodes;
- no Android userspace;
- `lxcfs` was removed, so container restart behavior is untested and at risk.

**Verdict: LXC runtime VERIFIED; Android container readiness FAILED.**

### 2.4 Is graphics capable of per-app integration?

**NO — FAILED/UNVERIFIED.**

- Host `/dev/dri/card0` is the WSL `faux_driver`, not a real GPU.
- Host Weston 14.0.2 is installed but not running; no Hyprland.
- Container Weston 9.0.0 is installed but not running.
- Container has **no `/dev/dri`**, no `/run/user/0`, no Wayland socket.
- The LXC `/dev/dri` mount is `optional` without `create=dir`, so it silently
  fails.
- The graphics bridge has real GBM/Wayland/DMA-BUF code and 63 unit tests, but
  the tests use mock providers and negative paths. No real Android surface has
  been imported or presented.
- The designed “SurfaceFlinger → GBM → DMA-BUF → vsock → MAI → Wayland →
  Hyprland” path is not executed, and the vsock segment is the wrong transport
  for LXC (containers share the kernel; use Unix sockets with `SCM_RIGHTS`).

**Verdict: FAILED for per-app graphics integration.**

### 2.5 Is the AOSP closure sufficient?

**NO — FAILED/BLOCKED.**

Positive:

- 39 repositories are present;
- every HEAD matches `android-14.0.0_r30`;
- the revisions are consistent.

Fatal gaps:

- missing `libcore`, `external/icu`, `external/sqlite`,
  `external/conscrypt`, `external/junit`, `external/okhttp`,
  `external/protobuf`, `external/fmtlib`, `external/libcap`;
- missing `system/tools/aidl` (build-critical);
- missing `system/media`, `system/libziparchive`,
  `frameworks/hardware/interfaces`;
- missing `device/generic/x86_64` and `device/generic/goldfish` device configs;
- `out/` contains only the Soong microfactory bootstrap (20 KiB);
- tree is ~36 GiB (`.repo` 8.1G + `prebuilts` 25G), not ~12 GiB.

`lunch aosp_x86_64` / product configuration is expected to fail before
compilation.

**Verdict: FAILED as a source-closure claim; build BLOCKED.**

### 2.6 Can MAI launch a real APK?

**NO — FAILED.**

The host-side code paths are real:

- `mark-apk-inspector` parses APK metadata;
- `ApkInstaller` copies an APK and runs `lxc-attach … pm install -r`;
- `mai-android-runtime` runs `lxc-attach … am start -n <package>/<activity>`;
- graphics/window/input/audio bridges have real implementations.

But runtime evidence is zero:

- no Android `init`, `servicemanager`, `zygote`, `system_server`, `installd`,
  `pm`, or `am`;
- no Binder devices;
- no graphics/DRM/Wayland in the container;
- no real APK was installed or launched;
- all 149 tests are unit/negative-path tests, not integration tests.

**Verdict: 0 of 8 runtime capabilities verified; first APK FAILED/BLOCKED.**

### 2.7 What is the smallest next implementation step?

**Fix the kernel configuration and prove a disposable boot with Binderfs.**

This is smaller and more foundational than completing AOSP, and it directly
removes the first blocker.

Concrete next step (requires new authorization):

1. **Reconcile the config.**
   - Work from the clean `v6.6.164` source or commit the 13-file dirty diff.
   - Run `make olddefconfig`; do not hand-add nonexistent symbols.
   - Enable at minimum:
     - `CONFIG_SQUASHFS=y`
     - `CONFIG_EROFS_FS=y`
     - `CONFIG_OVERLAY_FS=y`
     - `CONFIG_USER_NS=y`
     - `CONFIG_DRM_VMWGFX=y`, `CONFIG_VMXNET3=y`, `CONFIG_VMWARE_PVSCSI=y`
       (for VMware), or use QEMU virtio-gpu/virtio-net/virtio-blk.
   - Keep `CONFIG_ANDROID_BINDER_IPC=y`, `CONFIG_ANDROID_BINDERFS=y`, and the
     `binder,hwbinder,vndbinder` device list.
   - Do not enable ASHMEM; Android 14 uses memfd.

2. **Rebuild cleanly.**
   - Preserve `.config`, `auto.conf`, `autoconf.h`, `vmlinux`, `bzImage`,
     `System.map`, modules, and the build log.
   - Record SHA-256 checksums.
   - Verify the built config with
     `scripts/extract-ikconfig arch/x86/boot/bzImage`.

3. **Boot a disposable VM.**
   - Use a snapshot; do not touch the existing VMware VM or the main system.
   - Verify:
     - `uname -a` matches the new kernel;
     - the live rootfs mounts (SquashFS or EROFS);
     - the overlay writable root works;
     - `mkdir -p /dev/binderfs && mount -t binder binder /dev/binderfs`
       succeeds;
     - `ls -l /dev/binderfs` shows `binder-control`.

4. **Only after Gate 1 passes**, mount binderfs into the container and run a
   Binder transaction test.

5. **Then** complete the AOSP closure and build a minimal userspace.

If the goal is specifically to validate the existing ISO with the least work,
use the stock Arch kernel or rebuild the custom kernel with SquashFS/overlayfs
first; do not deploy the current artifact.

---

## 3. Verdict Table

| # | Question | Verdict |
|---|----------|---------|
| 1 | Kernel safe for disposable LEOS boot? | **NO — FAILED** |
| 2 | Binder operational? | **NO — UNVERIFIED** |
| 3 | LXC ready? | **PARTIALLY — runtime VERIFIED, Android container FAILED** |
| 4 | Graphics capable of per-app integration? | **NO — FAILED/UNVERIFIED** |
| 5 | AOSP closure sufficient? | **NO — FAILED/BLOCKED** |
| 6 | Can MAI launch a real APK? | **NO — FAILED** |
| 7 | Smallest next step? | **Fix kernel config + disposable boot + binderfs smoke test** |

---

## 4. What Is Actually Verified

| Item | Evidence | Confidence |
|------|----------|------------|
| Kernel identity `6.6.164-dirty` | `git describe`, commit `5988c32a…`, `uname` strings, build ID `044b64ac…` | High |
| Kernel checksums | bzImage `54afcb6a…`, vmlinux `7e02aaf5…`, System.map `539a13e9…` | High |
| Binder built-in | `auto.conf`, `autoconf.h`, `nm vmlinux`, `modules.builtin` | High |
| vsock built-in | `auto.conf`, `autoconf.h`, module metadata | High |
| Module tree matches | `6.6.164-dirty` vermagic; 9 `.ko` | High |
| LXC runtime | 6.0.4, `lxcbr0`, dnsmasq, container PID 50265 | High |
| Container network | `10.0.3.242`, `lxcbr0` 10.0.3.1/24 | High |
| AOSP revisions | 39 repos, all `android-14.0.0_r30` | High |
| Host unit tests | 149 passed, 0 failed, 0 ignored, exit 0 | High |
| `lxcfs` removed | APT/dpkg logs, package `rc`, service inactive | High |
| Authorization overreach | 3 host changes outside items 2–10 | High |

These are real achievements. They are infrastructure groundwork, not Android
runtime completion.

---

## 5. What Is Not Verified or Failed

| Item | Status |
|------|--------|
| LEOS boot with the custom kernel | **FAILED** (SquashFS/EROFS/overlayfs missing) |
| VMware display/NIC/disk | **FAILED** (vmwgfx/vmxnet3/pvscsi missing) |
| Binderfs mount/devices/transaction | **NOT PERFORMED / UNVERIFIED** |
| Android userspace | **ABSENT** |
| AOSP build closure | **FAILED** |
| AOSP build | **NOT PERFORMED** |
| Graphics per-app integration | **FAILED/UNVERIFIED** |
| Audio/input per-app integration | **UNVERIFIED** |
| APK install/launch | **NOT PERFORMED / FAILED** |
| Security boundary of the container | **FAILED** (privileged/unconfined/no limits) |
| Reproducible kernel build | **FAILED** (dirty tree, no log, post-build `.config`) |
| “140/140 tests” | **FAILED** (149/149) |
| “Format PASS” | **FAILED** (41 diffs) |
| “ASHMEM/FS_BINDER built-in” | **FAILED** (symbols do not exist) |
| “lxcfs active” | **FAILED** (removed) |
| “AOSP ~12 GiB / 35–38 modules” | **FAILED** (~36 GiB / 39 repos) |

---

## 6. Authorization and Compliance Summary

- **Authorized:** items 2–10, “minimal only.”
- **Denied:** item 1, H: expansion.
- **Out-of-scope actions found:**
  1. `apt remove -y lxcfs` at 16:23:36 — container restart risk; service
     inactive.
  2. `/etc/subuid` and `/etc/subgid` edits at 16:22:07 — duplicate
     `100000:65536` ranges; host identity-map drift.
  3. `apt install linux-source-6.12` at 15:05:48 — unused for the 6.6 target;
     storage burden.
- **No destructive changes observed:** H: not expanded; no WSL VHDX/VMware/
  GRUB/EFI changes; no kernel deployment; no binderfs mount; no AOSP build; no
  commits/pushes; existing ISOs intact.
- **Overall compliance:** **PARTIALLY COMPLIANT / FAILED for “minimal only.”**

The audit did not reverse any operation. Remediation requires new
authorization.

---

## 7. Milestone-Level Findings

### Critical

1. Kernel cannot mount the LEOS root filesystem.
2. AOSP closure is not buildable.
3. No Android userspace, Binder runtime, or graphics runtime exists.

### High

4. Multiple false completion/verification claims (ASHMEM, FS_BINDER, 140,
   Format PASS, `lxcfs`, Weston versions, module counts, AOSP size).
5. `.config` is not authoritative; it was edited after `auto.conf` and contains
   dangling symbols.
6. Container is privileged, unconfined, no seccomp, no effective resource
   limits.
7. Three host changes exceeded the authorized scope.

### Medium

8. Kernel build is not reproducible (13 dirty files, no patch/log).
9. Binder mount/minor documentation is wrong.
10. vsock is the wrong transport for LXC container↔host integration.
11. Storage accounting is contradictory (23 GiB vs 85 GiB).
12. `lxcfs` removal makes container restart unverified.

---

## 8. Recommended Next Milestone

**M4.18.10 — Disposable Boot and Binder Gate**

Scope:

1. Kernel config reconciliation and clean rebuild.
2. Disposable-VM boot with the LEOS rootfs.
3. Binderfs mount and transaction smoke test.
4. Container binderfs visibility.
5. Only then AOSP closure completion.

Exit criteria:

- [ ] Kernel boots the LEOS live image in a disposable VM.
- [ ] `uname -a` matches the built kernel.
- [ ] Rootfs and overlay mount successfully.
- [ ] Binderfs mounts; `binder-control` exists.
- [ ] A Binder transaction succeeds.
- [ ] Container sees the binder devices.
- [ ] No host/VM protected resource is modified.
- [ ] Build log and checksums are recorded.

Do not claim “Android ready,” “Binder operational,” or “APK launchable” until
the corresponding gate passes with captured evidence.

---

## 9. Final Statement

M4.18.9B did real work: it installed LXC, started a container, built a Binder-
enabled kernel, partially synced AOSP, and kept the host-side Rust test suite
green. But it did not cross the Android runtime boundary. The kernel cannot
boot the LEOS image, Binder has never run, AOSP cannot build, graphics are not
integrated, and no APK has been installed or launched.

**The correct verdict is PARTIALLY VERIFIED infrastructure, FAILED Android
readiness.** The next step is not a broader claim; it is a disposable boot test
with a corrected kernel configuration.

---

*End of M4.18.9C final verdict.*
