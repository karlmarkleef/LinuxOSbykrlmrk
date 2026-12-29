# M4.18.9F.3 — Container Security Deployment Plan

**Date:** 2026-12-08
**Status:** PLAN ONLY. Nothing in this document was applied. Every operation
that changes the host, container, kernel or security policy requires the
authorization listed in `AUTHORIZATION_REQUIRED_OPERATIONS.md`.

---

## 1. Current posture (observed)

The live container configuration (`/var/lib/lxc/marklinux-android/config`,
non-comment lines) shows:

| Property | Current value | Security meaning |
|----------|---------------|------------------|
| Container state | `STOPPED` | No runtime claim |
| Privileged | yes (no `lxc.idmap`) | Container root is host root; no user-namespace isolation |
| AppArmor | `lxc.apparmor.profile = unconfined` | No LSM confinement |
| Seccomp | `lxc.seccomp.profile =` (empty) | No syscall filter |
| Capability drop | `mac_admin mac_override sys_time sys_module sys_rawio` | Partial; privileged still retains the rest |
| cgroup memory | `lxc.cgroup.memory.max = 4G` | cgroup-v1 key; inert on a cgroup2 host |
| cgroup CPU | `lxc.cgroup.cpu.max = "200000 100000"` | cgroup-v1 key; inert on a cgroup2 host |
| cgroup devices | `lxc.cgroup.devices.allow = ...` (226:*, 10:241, 254:0, standard nodes) | cgroup-v1 keys; inert on cgroup2 (LXC 6 ignores `lxc.cgroup.*` on a unified hierarchy). `common.conf` is included at line 5; any active policy would come from its cgroup2 eBPF rules, which require kernel BPF and were not measured |
| `/dev/dri` | optional bind mount | No verified cgroup2 allow rule |
| Bind mounts | no BinderFS, no Wayland/PipeWire socket | Graphics/audio not integrated |
| Rootfs | Ubuntu 22.04.5, 1.1 GiB | No Android userspace |
| Binder mount | none active | Binder unimplemented in the container |

Host context:

- WSL kernel has **no Binder**; cgroup2 and BPF are available; AppArmor is
  compiled but `enabled=N`.
- LEOS 9E kernel has **Binder**, seccomp, cgroup2 resource controllers, but
  **no AppArmor** and **no BPF syscall/cgroup BPF**.
- LEOS live root has **no LXC**.
- `/etc/subuid` and `/etc/subgid` contain duplicate `100000:65536` ranges for
  `karlmark1337` and `root`.

**Conclusion:** the current container is a functional prototype with
least-privilege not yet applied. It must not be presented as a hardened Android
runtime.

---

## 2. Target posture

| Property | Target |
|----------|--------|
| Container type | Unprivileged LXC with `lxc.idmap` |
| UID/GID | Non-overlapping subuid/subgid; container root maps to a subordinate host UID; Android UID ranges mapped deliberately |
| Capabilities | Minimal; no host-root capabilities; keep harmful-capability drop |
| `no_new_privs` | Enabled where Android compatibility allows |
| Seccomp | Reviewed denylist profile; `Seccomp: 2` inside the container |
| AppArmor | Confined profile (requires a kernel with AppArmor and an AppArmor userspace) |
| cgroup resources | `lxc.cgroup2.memory.max`, `lxc.cgroup2.cpu.max`, pids limit |
| cgroup devices | `lxc.cgroup2.devices.deny = a` + explicit allowlist for binder major (dynamic), DRM major, standard nodes; requires kernel BPF support |
| Filesystem | Rootfs read-only where practical; persistent `/data`; no host home; no host `/dev` |
| Network | Explicit decision; if enabled, no host network namespace and no unrestricted access |
| Bind mounts | BinderFS mounted inside the container; `/dev/dri` and Wayland/PipeWire sockets only as required |
| Android userspace | Provisioned separately (M4.18.10) |
| Lifecycle | MAI-controlled start/stop; preflight gate; honest unavailable errors |

**Target is not achievable on the 9E kernel as built.** AppArmor and cgroup2
device policy require kernel changes. Seccomp and resource limits are
achievable now.

---

## 3. Gap analysis

### 3.1 Kernel gaps (hard blockers for the full target)

| Gap | Evidence | Consequence | Resolution |
|-----|----------|-------------|------------|
| No AppArmor | `# CONFIG_SECURITY_APPARMOR is not set` in `config.build` line 4551; WSL `enabled=N` | LXC profile cannot be enforced anywhere currently | Build a kernel with AppArmor + userspace profiles; re-run 9E gate |
| No cgroup2 device controller | `# CONFIG_BPF_SYSCALL is not set` line 116; no `CONFIG_CGROUP_BPF`; LXC 6 uses eBPF on unified cgroup | `lxc.cgroup2.devices.*` cannot be enforced; device allowlists are not real | Build a kernel with `BPF_SYSCALL` + `CGROUP_BPF`; re-run device-policy test |
| cgroup-v1 keys on cgroup2 host | Container config uses `lxc.cgroup.*`; host is `cgroup2fs` | Container-specific memory/CPU/device limits are not applied; device policy can only come from `common.conf`'s cgroup2 rules, which need kernel BPF | Use `lxc.cgroup2.*` keys and verify |
| Legacy binder devices absent | `binder.c` skips legacy init when BinderFS is enabled | `/dev/binder` will not appear without a BinderFS mount + `CTL_ADD` | Mount BinderFS and create devices (A3) |

### 3.2 Container gaps

- No `lxc.idmap`; privileged.
- No seccomp profile.
- No `no_new_privs`.
- Duplicate subordinate UID/GID ranges.
- No BinderFS mount.
- No Android userspace or device-permission policy.
- No verified DRM/Wayland/PipeWire integration.

### 3.3 LEOS gaps

- No LXC package.
- Ephemeral live root; no persistent container/Android data.
- No container lifecycle integration.
- No AppArmor userspace/profile (because the kernel lacks AppArmor).

---

## 4. Phased deployment plan

Each phase is separately authorized. No phase implies the next.

### Phase 0 — F.3 (this document)

**Actions:** read-only audit, architecture decision, requirements, review,
authorization list.

**Exit:** reports written; no host/container change; actual IPC still
`NOT VERIFIED`.

### Phase B1 — Build-environment seccomp dependency (separate authorization)

**Goal:** link and test `mai-security-manager` (`libseccomp` missing).

**Candidate command (not run):**

```sh
apt-get update
apt-get install -y libseccomp-dev
```

**Why:** the Rust `libseccomp` crate needs the native library to link; tests are
currently unlinkable. This does not change the container or the LEOS runtime.

**Risks:** modifies the WSL build environment; package/network access.

**Rollback:** remove the package if it causes a build conflict; the Rust
manifests are unchanged.

**Acceptance:** `cargo test -p mai-security-manager` links; test counts recorded.

### Phase B2 — subuid/subgid normalization (separate authorization)

**Goal:** give each account that may start an unprivileged container a
non-overlapping range.

**Current defect:**

```text
/etc/subuid: karlmark1337:100000:65536
             root:100000:65536
/etc/subgid: karlmark1337:100000:65536
             root:100000:65536
```

**Proposed target (from F.1; confirm the MAI service account first):**

```text
karlmark1337:100000:65536
root:200000:65536
```

**Safety:** back up both files; do not change them while an unprivileged
container is running; validate with `grep` and a disposable `newuidmap` test.

**Risks:** existing unprivileged containers/users could lose mappings. The
current container has no `lxc.idmap`, so it is not affected today, but the
change must still be treated as host-wide.

**Rollback:** restore the backup exactly.

**Acceptance:** ranges are unique; `newuidmap`/`newgidmap` work for the chosen
account; no current container mapping changes.

### Phase B3 — unprivileged migration (separate authorization)

**Goal:** convert `marklinux-android` from privileged to unprivileged without
losing the rootfs.

**Steps (all authorized only):**

1. Back up the container config and rootfs (or a tested snapshot).
2. Clone to a test container name (`marklinux-android-unpriv-test`).
3. Add `lxc.idmap` entries mapping container UID/GID 0 to the chosen subordinate
   range, plus the Android UID range.
4. Shift rootfs ownership to the mapped host UIDs (or use an idmapped mount).
5. Set the target AppArmor/seccomp keys **only if the kernel supports them**.
6. Start the test container; verify boot, `/proc/self/uid_map`, filesystem
   ownership, and that no host-root files are writable.
7. Cut over only after the test passes; keep the old config for rollback.

**Risks:** large ownership changes; start failure; data loss if the rootfs is
modified in place without a backup. This is the highest-risk phase after device
policy.

**Rollback:** stop the test container; restore the config and rootfs backup;
the original privileged container remains stopped/unchanged until cutover.

**Acceptance:** container runs unprivileged; `uid_map` shows the mapping; no
host root inside; original config restorable.

### Phase B4a — Seccomp (separate authorization)

**Goal:** load the reviewed denylist profile.

**Steps:** place the profile at the configured path; set
`lxc.seccomp.profile`; start the test container; verify `Seccomp: 2` and a
denied syscall returns the configured errno; run a normal userspace workload.

**Risks:** over-blocking can break Android init/services; start with logging and
a test container.

**Rollback:** remove the profile line; restart.

**Acceptance:** filter active; no silent fallback; documented allow/deny
behavior; Android userspace (when present) still starts.

### Phase B4b — cgroup2 resource limits (separate authorization)

**Goal:** replace inert cgroup-v1 keys with cgroup2 keys.

**Candidate keys:** `lxc.cgroup2.memory.max`, `lxc.cgroup2.cpu.max`,
`lxc.cgroup2.pids.max`.

**Verification:** read the container's cgroup files; stress memory/CPU; confirm
limits are applied.

**Risks:** OOM-killing Android services if limits are too low.

**Rollback:** restore previous keys; restart.

**Acceptance:** limits visible in the container's cgroup; no v1 keys relied on.

### Phase B4c — cgroup2 device policy (BLOCKED on kernel)

**Goal:** allowlist binder (dynamic major), DRM (226:*), standard nodes; deny
everything else.

**Blocker:** LEOS 9E has no `CONFIG_BPF_SYSCALL`/`CONFIG_CGROUP_BPF`; LXC 6's
unified device controller is eBPF. The rules cannot be enforced.

**Prerequisite:** a new kernel build with the required BPF options and a
successful 9E-style boot/device-policy test.

**Do not:** add `lxc.cgroup2.devices.*` to the current kernel and claim the
container is device-restricted. It is not.

**When unblocked:**

1. Read the binder major from `/proc/devices` at container start; never hardcode
   it.
2. Generate `lxc.cgroup2.devices.allow = c <major>:* rwm` for that major.
3. Allow the DRM major (verify at runtime; commonly 226).
4. Keep `common.conf`'s deny-all baseline and standard-node allows.
5. Negative test: opening a non-allowed device must fail with `EPERM`.

**Acceptance:** binder-control and binder devices open; a disallowed device
open fails; the rule uses the runtime major.

### Phase B4d — AppArmor (BLOCKED on kernel)

**Goal:** confine the container with an AppArmor profile.

**Blocker:** `CONFIG_SECURITY_APPARMOR` is not set in the 9E kernel; WSL
AppArmor is disabled (`enabled=N`). An `unconfined` profile is the only working
setting today.

**Prerequisite:** kernel rebuild with AppArmor, AppArmor userspace, and a
reviewed profile; re-run the 9E gate. SELinux is compiled but has no LEOS
policy and is not a drop-in substitute.

**Do not:** describe the current container as AppArmor-confined.

### Phase L1 — LEOS integration (separate authorization; not in F.3)

**Goal:** make Option A deployable.

- Package LXC and dependencies into LEOS.
- Provide persistent storage for the rootfs and Android data.
- Add deterministic lifecycle/autostart and recovery.
- Add AppArmor/BPF kernel features when B4 requires them.
- Provision Android userspace (M4.18.10).

This phase is outside F.3 and outside the A/B authorization list; it needs its
own plan and approval.

---

## 5. Device-policy detail: dynamic binder major

The binder character major is allocated once per boot by `init_binderfs()`:

```c
ret = alloc_chrdev_region(&binderfs_dev, 0, BINDERFS_MAX_MINOR, "binder");
```

The major is visible in `/proc/devices`; the 9E boot allocated `248`. A
container policy that hardcodes `248` will break on another boot. The start
sequence must:

1. read `/proc/devices` for the `binder` major,
2. fail closed if absent (binder driver not loaded/built),
3. generate the cgroup2 allow rule (only on a BPF-capable kernel),
4. start the container,
5. verify the major inside the container matches.

The minor space is global; a per-container BinderFS mount only exposes its own
nodes. Allowing `c <major>:* rwm` within the container's cgroup is therefore
acceptable, but the architecture must still ensure the container sees only its
own BinderFS mount.

---

## 6. Seccomp profile strategy

- **Mode:** denylist, because Android uses a broad syscall surface; a whitelist
  is brittle and can silently break ART/zygote.
- **Format:** LXC seccomp profile v2 (supported by LXC 6).
- **Test:** start with a test container, verify `Seccomp: 2`, run a shell and a
  representative service, then attempt a denied syscall.
- **Do not:** disable seccomp silently on failure; if the profile cannot load,
  fail the deployment instead of falling back to unconfined.

The F.1 draft at `android/security/marklinux-android.seccomp.conf` is a starting
point, not approved policy; it must be revalidated against the actual Android
userspace once that exists.

---

## 7. Validation matrix

| Check | Current | Target | Status |
|-------|---------|--------|--------|
| Container unprivileged | no | yes | NOT DONE |
| `uid_map` / `gid_map` correct | no | yes | NOT DONE |
| subuid/subgid unique | no (duplicate) | yes | NOT DONE |
| Seccomp active | no | `Seccomp: 2` | NOT DONE |
| AppArmor active | no | profile in `/proc/self/attr/current` | **BLOCKED (kernel)** |
| cgroup2 memory/CPU limits | v1 keys inert | v2 files applied | NOT DONE |
| cgroup2 device allowlist | v1 keys inert; effective policy not measured | eBPF allowlist enforced | **BLOCKED (kernel)** |
| BinderFS mount inside container | no | yes | NOT DONE |
| Binder device creation | no | `CTL_ADD` succeeds | NOT DONE |
| Binder IPC inside container | no | smoke test passes | **NOT VERIFIED** |
| Android userspace | no | selected AOSP subset | M4.18.10 |
| LXC in LEOS | no | packaged | NOT DONE |
| Persistent storage | no | yes | NOT DONE |

---

## 8. What this plan does not claim

- It does not claim the container is hardened today.
- It does not claim AppArmor or cgroup2 device policy works on the 9E kernel.
- It does not claim Binder IPC works inside the container.
- It does not claim the bare Ubuntu rootfs is Android.
- It does not authorize any phase. Authorization is itemized separately.

**Plan status: COMPLETE as a design; execution is BLOCKED on authorization and,
for B4c/B4d, on kernel capabilities.**
