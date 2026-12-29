# M4.18.9F.3 — Operations Requiring Authorization

**Date:** 2026-12-08
**Status:** NONE OF THESE OPERATIONS WERE PERFORMED. F.3 stayed within the
read-only + project-source boundary.

Each item is a **separate approval**. Approving one item does not approve any
other item, and no item authorizes M4.18.10, AOSP synchronization, an ISO
rebuild, a VM boot, or a host configuration change beyond what is written here.

---

## 1. Recommended order

1. **A1** — adopt/verify the runtime kernel. This is primarily a decision; any
   test-runtime preparation must be approved explicitly.
2. **A2** — start the container **on a Binder-capable LEOS runtime** (not WSL
   for Binder purposes).
3. **A3** — mount per-container BinderFS and create devices.
4. **A4** — verify device access and real Binder IPC.
5. **B1** — install `libseccomp-dev` in the build environment (independent).
6. **B2** — normalize subuid/subgid (before B3).
7. **B3** — migrate to unprivileged LXC (after B2).
8. **B4** — security policy, split into sub-items; B4c/B4d are blocked by
   kernel capabilities and need A1's kernel rebuild first.

B1 can run independently of A1–A4. B2 can run before A2, but B3 must wait for
B2 and a tested rollback.

---

## 2. A1 — Kernel/runtime decision and verification

### A1.0 Decision (no privileged operation)

**Requested decision:** adopt `6.6.164-leos-m4.18.9e` as the Android runtime
kernel, with LXC inside LEOS (Option A).

**Why:** it is the only verified Binder-capable kernel in the project; WSL's
kernel cannot provide Binder.

**Acceptance:** architecture decision recorded in
`BINDER_DEPLOYMENT_ARCHITECTURE_COMPARISON.md` and the tracker. No host change.

### A1.1 Prepare a Binder-capable test runtime (only if verification is to
proceed)

The current `marklinux-android` container lives in WSL, whose kernel has no
Binder. Starting it there cannot verify Binder. A Binder-capable test runtime
with LXC is required. Options:

| Option | What it entails | Risk / notes |
|--------|-----------------|--------------|
| **A1.1a — New LEOS test ISO with LXC** | Package LXC into a new, non-overwriting test ISO; boot it in a disposable VM; run the container there | ISO build + VM boot; existing ISOs untouched; requires separate build authorization |
| **A1.1b — Persistent LEOS test disk/VM** | Install/prepare a LEOS test system with LXC and persistent storage; boot in a disposable VM | Disk/VM changes; must not touch existing VMs/VHDX |
| **A1.1c — Minimal QEMU harness** | Boot the 9E `bzImage` with a test initramfs containing LXC and the rootfs | Test-only; not product; still requires a VM run and test artifacts |

**Recommendation:** A1.1a or A1.1b, because they validate the actual LEOS
userspace packaging path. A1.1c is a fallback if ISO/disk work is undesirable.

**Explicitly not covered:** building a new ISO, modifying existing ISOs,
starting a VM, or changing WSL. Each needs its own approval.

### A1.2 Optional kernel rebuild for the security target

**Requested only if B4's full target is pursued:** build a kernel with:

- `CONFIG_BPF_SYSCALL=y`
- `CONFIG_CGROUP_BPF=y`
- `CONFIG_SECURITY_APPARMOR=y` (plus required AppArmor options)
- retain Binder, namespaces, seccomp, cgroup2 resource controllers

**Why:** the 9E kernel lacks AppArmor and the cgroup2 eBPF device controller;
B4c/B4d cannot be enforced without them.

**Risks:** kernel changes can break boot, drivers, or the desktop; requires a
full 9E-style boot gate and a new artifact; do not overwrite existing kernels.

**Rollback:** keep the 9E kernel/artifact; boot the known-good kernel.

**Acceptance:** new kernel boots in a disposable VM; Binder still passes; BPF
device policy and AppArmor can be loaded and tested.

---

## 3. A2 — Start the container

**Command (target runtime):**

```sh
lxc-start -n marklinux-android
lxc-info -n marklinux-android
```

**Why:** the container is `STOPPED`; BinderFS cannot be mounted or tested
without a running container.

**Target:** a Binder-capable LEOS runtime (A1.1). Starting it in WSL is possible
but only verifies container boot; it cannot verify Binder because the WSL kernel
has no Binder. A2 presumes the target runtime already contains the container
rootfs and config; copying or recreating them must be explicitly described in
the A1.1 approval.

**Risks:** creates a veth/bridge state and container processes; may write
container logs; the current container is privileged. Low risk, but it changes
runtime state.

**Rollback:**

```sh
lxc-stop -n marklinux-android
```

**Acceptance:** container reaches a running state; `lxc-info` confirms; no
Android/Binder success is claimed from this step alone.

---

## 4. A3 — Mount BinderFS and create devices

**Commands (inside the container's namespaces, after A2):**

```sh
mkdir -p /dev/binderfs
mount -t binder binder /dev/binderfs
ls -l /dev/binderfs
```

Create a device through `binder-control` using the reviewed static smoke tool:

```sh
leos-binder-smoke add /dev/binderfs/binder-control binder
```

The tool is source at `tools/leos-binder-smoke/leos-binder-smoke.c`; it is a
small static-libc binary, not a production Binder implementation. If the
binary is not present in the container, copying it in is part of this
authorized step.

**Why:** a fresh BinderFS contains only `binder-control`; Android needs a
`binder` device node. The per-container mount is what isolates the Binder
context.

**Scope:** the mount and devices must be created **inside the container's IPC
namespace**. Do not mount on the host and bind-mount it in.

**Risks:** confined to the container's IPC/mount namespace if done correctly;
a host-side mistake would affect the host. The current container is privileged,
so it starts with a broad device/capability surface; any cgroup2 policy present
is whatever the host actually applies and must be measured, not assumed.

**Rollback:** unmount the container BinderFS (or stop the container, which
destroys its namespace). No host BinderFS is touched.

**Acceptance:**

- `binder-control` exists;
- `BINDER_CTL_ADD` returns a major/minor;
- the created device opens;
- `BINDER_VERSION` returns protocol 8;
- the host's Binder mounts/devices are unchanged.

A3 does **not** prove real IPC.

---

## 5. A4 — Device access and real Binder IPC

**Command (inside the container):**

```sh
leos-binder-smoke self /dev/binderfs/binder /dev/binderfs/binder-control
```

The tool's `self` mode runs `BINDER_VERSION`, a one-way transaction, and a
`CTL_ADD`; the individual `version`, `transaction` and `add` modes may also be
used. Capture the full output and the container/kernel identity.

**Why:** the only way to move Binder from "NOT VERIFIED" to "VERIFIED" inside
the container.

**Risks:** test binary only; no production data. A4 proves Binder IPC, not device
policy: pair it with a negative open of a disallowed device to measure the
effective cgroup/LSM policy. Privileged status neither proves nor disproves a
cgroup2 device allowlist; record the measured result explicitly.

**Rollback:** stop the container; remove test artifacts if any.

**Acceptance:**

- all smoke steps pass inside the container;
- the log is archived with the kernel release and binder major/minor;
- the test proves the container's BinderFS is its own instance (IPC namespace
  separation), not the host's;
- if any step fails, A4 remains failed/blocked; no partial success claim.

---

## 6. B1 — Install `libseccomp-dev` in the build environment

**Command:**

```sh
apt-get update
apt-get install -y libseccomp-dev
```

**Why:** `android/mai-security-manager` depends on the Rust `libseccomp` crate;
its tests are currently unlinkable without the native library. This is a build
environment fix, not a runtime security change.

**Risks:** modifies the WSL build environment; package download/network access.

**Rollback:** remove the package if it conflicts; the Rust manifests are
unchanged.

**Acceptance:** `cargo test -p mai-security-manager` links and its tests run;
record exact counts. (If tests fail for code reasons, report them; do not claim
pass.)

---

## 7. B2 — Normalize `/etc/subuid` and `/etc/subgid`

**Current observed content (both files):**

```text
karlmark1337:100000:65536
root:100000:65536
```

**Proposed target (confirm the MAI service account first):**

```text
karlmark1337:100000:65536
root:200000:65536
```

**Why:** duplicate ranges make unprivileged UID/GID mappings ambiguous and
break isolation. B3 needs non-overlapping ranges.

**Risks:** host-wide account mapping change; existing unprivileged
containers/users could be affected. The current `marklinux-android` has no
`lxc.idmap`, so it does not use these ranges today, but that does not make the
change risk-free.

**Procedure (only if authorized):**

1. Back up both files with timestamps.
2. Edit the root line to a non-overlapping range.
3. Verify with `cat`/`grep`.
4. Validate `newuidmap`/`newgidmap` for the chosen account in a disposable test.
5. Do not start an unprivileged container until the ranges are verified.

**Rollback:** restore the exact backups.

**Acceptance:** no duplicate ranges; mapping test passes; no running container
is disrupted.

---

## 8. B3 — Migrate LXC to unprivileged

**Why:** the current container is privileged; least privilege requires a user
namespace and an idmap.

**Steps (only after B2):**

1. Back up `/var/lib/lxc/marklinux-android/config` and the rootfs (or a tested
   snapshot).
2. Clone to a test container.
3. Add `lxc.idmap` entries for container root and the Android UID range.
4. Shift rootfs ownership to the mapped host UIDs (or use an idmapped mount).
5. Keep AppArmor `unconfined` until a capable kernel exists; do not pretend it
   is confined.
6. Start the test container; verify `uid_map`/`gid_map`, file ownership, and
   normal boot.
7. Cut over only after the test passes; keep the old config for rollback.

**Risks:** large ownership changes; start failure; data loss if modified in
place without a backup. This is a high-impact operation.

**Rollback:** stop the test container; restore the config and rootfs backup;
the original container remains available (stopped).

**Acceptance:** unprivileged container starts; mappings correct; no host root
inside; BinderFS mount still works (A3/A4 may need re-running); rollback
verified.

---

## 9. B4 — AppArmor, seccomp and cgroup device configuration

B4 is **not one approval**. It is split because two sub-items are blocked by
kernel capabilities.

### B4a — Seccomp profile

**Action:** install the reviewed LXC seccomp profile, set
`lxc.seccomp.profile`, start a test container, verify `Seccomp: 2` and a denied
syscall.

**Why:** the current profile is empty.

**Risk:** over-blocking can break userspace; test before cutover.

**Rollback:** remove the profile line; restart.

**Acceptance:** filter active; no silent fallback; documented behavior.

### B4b — cgroup2 resource limits

**Action:** replace `lxc.cgroup.memory.max` / `lxc.cgroup.cpu.max` with
`lxc.cgroup2.memory.max` / `lxc.cgroup2.cpu.max`; add pids limit; verify the
container cgroup files.

**Why:** the v1 keys are inert on a cgroup2 host.

**Risk:** too-low limits kill Android services.

**Rollback:** restore previous keys; restart.

**Acceptance:** limits visible and enforced.

### B4c — cgroup2 device policy (BLOCKED)

**Action (only after a BPF-capable kernel):** generate
`lxc.cgroup2.devices.allow = c <binder-major>:* rwm` from `/proc/devices`, allow
the DRM major, retain the deny-all baseline, and negative-test a disallowed
device.

**Why blocked:** LEOS 9E has no `CONFIG_BPF_SYSCALL`/`CONFIG_CGROUP_BPF`; LXC 6's
unified device controller is eBPF. The container-specific cgroup-v1 keys are
inert on a cgroup2 host. Privileged status does not by itself prove that no
device allowlist exists (a BPF-capable host can apply one to a privileged
container), but on the 9E kernel no cgroup2 allowlist can be enforced at all.

**Prerequisite:** A1.2 kernel rebuild + a successful device-policy test.

**Do not:** apply cgroup2 rules on the current kernel and claim enforcement.

**Acceptance:** binder/DRM access works; a disallowed device open fails; the
rule uses the runtime major.

### B4d — AppArmor (BLOCKED)

**Action (only after an AppArmor-capable kernel):** load a reviewed profile,
set `lxc.apparmor.profile`, verify `/proc/self/attr/current`.

**Why blocked:** `CONFIG_SECURITY_APPARMOR` is not set in the 9E kernel; WSL
AppArmor is disabled (`enabled=N`).

**Prerequisite:** A1.2 kernel rebuild + AppArmor userspace/profile.

**Do not:** describe the current `unconfined` container as confined.

**Acceptance:** profile loaded and enforced; container still functions;
rollback to unconfined is documented.

---

## 10. Explicitly not authorized by any item above

- Starting a VM or building an ISO (unless A1.1a/A1.1b is separately approved).
- Modifying existing ISOs, kernels, bootloader/EFI, disks/partitions, or
  Windows/WSL configuration.
- `wsl --shutdown`, WSL unregister/import/export/resize.
- Installing any package other than B1's `libseccomp-dev`.
- Editing AppArmor, systemd, LXC, or security policy beyond the specific B4
  sub-item approved.
- Mounting BinderFS on the host or creating host device nodes.
- AOSP synchronization, builds, or M4.18.10 work.
- Commits or pushes.

---

## 11. Authorization state

| Item | State |
|------|-------|
| A1.0 architecture decision | **PROPOSED — awaiting approval** |
| A1.1 test runtime | **NOT AUTHORIZED** |
| A1.2 kernel rebuild | **NOT AUTHORIZED** |
| A2 start container | **NOT AUTHORIZED** |
| A3 mount BinderFS/create devices | **NOT AUTHORIZED** |
| A4 device access + real IPC | **NOT AUTHORIZED** |
| B1 `libseccomp-dev` | **NOT AUTHORIZED** |
| B2 subuid/subgid | **NOT AUTHORIZED** |
| B3 unprivileged migration | **NOT AUTHORIZED** |
| B4a seccomp | **NOT AUTHORIZED** |
| B4b cgroup2 resources | **NOT AUTHORIZED** |
| B4c cgroup2 devices | **BLOCKED (kernel) + NOT AUTHORIZED** |
| B4d AppArmor | **BLOCKED (kernel) + NOT AUTHORIZED** |
