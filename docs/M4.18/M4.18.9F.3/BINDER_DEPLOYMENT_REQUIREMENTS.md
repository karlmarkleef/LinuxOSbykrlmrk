# M4.18.9F.3 — Binder Deployment Requirements

**Date:** 2026-12-08
**Scope:** requirements for the selected architecture (LXC inside LEOS with a
per-container BinderFS). No requirement below was implemented in F.3.

Each requirement separates:

- **Observed** — directly verified in F.3 or earlier 9E evidence.
- **Required** — what the deployment must satisfy.
- **State** — current status.
- **Verification** — how it will be accepted.

---

## 1. Kernel requirements

### K1 — Binder driver and BinderFS built in

| Field | Value |
|-------|-------|
| Required | `CONFIG_ANDROID_BINDER_IPC=y`, `CONFIG_ANDROID_BINDERFS=y` |
| Observed on LEOS 9E | yes (`config.build` lines 4247–4248) |
| Observed on WSL | no (`# CONFIG_ANDROID_BINDER_IPC is not set`) |
| State | **PASS on LEOS 9E / FAIL on WSL** |
| Verification | `grep binder /proc/filesystems`; successful `mount -t binder` |

`CONFIG_ANDROID_BINDER_DEVICES="binder,hwbinder,vndbinder"` is present, but with
BinderFS enabled the driver does **not** create legacy `/dev/binder` nodes. In
`binder.c`, the legacy device creation path is guarded by
`!IS_ENABLED(CONFIG_ANDROID_BINDERFS)`; `init_binderfs()` is called
unconditionally. Do not treat the config string as proof that devices exist.

### K2 — Namespaces

| Field | Value |
|-------|-------|
| Required | `CONFIG_IPC_NS=y`, `CONFIG_USER_NS=y` (for per-container BinderFS and unprivileged migration), plus mount/pid/net/uts namespaces |
| Observed on LEOS 9E | `CONFIG_IPC_NS=y`, `CONFIG_USER_NS=y`; 9E ran user, mount and IPC namespace tests |
| State | **PASS for the tested namespace types** |
| Verification | `unshare`/LXC start; BinderFS mounted in a second IPC namespace |

9E proved a second BinderFS in a new IPC namespace. PID/UTS/NET namespace
behavior was configured but not separately exercised; LXC will exercise them.

### K3 — Security features for the hardening target

| Feature | Required for | LEOS 9E | WSL | State |
|---------|--------------|---------|-----|-------|
| `CONFIG_SECCOMP` + `CONFIG_SECCOMP_FILTER` | seccomp profile | `y` | present | **available** |
| `CONFIG_SECURITY_APPARMOR` | AppArmor profile | **not set** | compiled, `enabled=N` | **unavailable** |
| `CONFIG_BPF_SYSCALL` + `CONFIG_CGROUP_BPF` | cgroup2 eBPF device controller | **not set** | `y` | **unavailable on LEOS** |
| `CONFIG_MEMCG` / `CONFIG_CGROUP_SCHED` | memory/CPU cgroup2 limits | `y` | present | **available** |
| `CONFIG_SECURITY_SELINUX` | possible alternative LSM | `y` | — | compiled, but no LEOS policy |

**Required:** decide whether the product target includes AppArmor confinement
and cgroup2 device allowlists. If yes, build a new LEOS kernel with the missing
options and re-run the 9E boot gate. If no, document the accepted weaker
posture explicitly; do not claim confinement that the kernel cannot enforce.

**State:** **BLOCKED for AppArmor and cgroup2 device policy.** Seccomp and
resource limits are available.

### K4 — Kernel release identity

| Field | Value |
|-------|-------|
| Required | The running kernel release must be recorded in preflight/runtime evidence |
| Observed | `6.6.164-leos-m4.18.9e` in 9E; `6.18.54.1-microsoft-standard-WSL2` on the build host |
| State | Preflight now reports `kernel_release` |

A Binder report without the kernel release is not reproducible. The MAI
preflight records `/proc/sys/kernel/osrelease`.

---

## 2. BinderFS requirements

### BF1 — Mount inside the container's IPC namespace

**Required:** mount a new BinderFS instance from inside the container's IPC
namespace:

```sh
mkdir -p /dev/binderfs
mount -t binder binder /dev/binderfs
```

**Why:** BinderFS captures `current->nsproxy->ipc_ns` at mount time
(`binderfs.c`, `binderfs_fill_super`). A mount made in the host IPC namespace
belongs to the host, not the container. A per-container mount is what isolates
Binder contexts.

**Source evidence:**

- `binder_fs_type.fs_flags = FS_USERNS_MOUNT` (`binderfs.c:795`), so a
  user-namespace root can mount it.
- The mount clears `SB_I_NODEV` and sets `SB_I_NOEXEC`; the kernel comment
  states userns root is explicitly allowed to create binder devices through
  `binder-control` (`binderfs.c` around the `binderfs_fill_super` comment).
- A fresh BinderFS contains only `binder-control`; it does not auto-create
  `binder`, `hwbinder` or `vndbinder` (Kconfig help; `binderfs_binder_ctl_create`).

**State:** **NOT VERIFIED inside a container.** Kernel-level mount and a second
IPC-namespace mount passed in 9E.

### BF2 — Create devices through `binder-control`

**Required:** allocate the binder device(s) with `BINDER_CTL_ADD` on
`binder-control` (the 9E smoke tool does this), or an equivalent userspace
helper. The minimal Android runtime needs `binder`; `hwbinder` and `vndbinder`
are optional and not required for the single-partition model.

**Source evidence:**

- `binder_ctl_ioctl` handles `BINDER_CTL_ADD` and calls
  `binderfs_binder_device_create` (`binderfs.c`).
- The created node is `S_IFCHR | 0600`, owned by the BinderFS superblock's
  root UID/GID in the mounting user namespace.
- The only `capable(CAP_SYS_ADMIN)` check in this path is for the `stats_mode`
  mount option (`binderfs.c:298`), not for device creation. Access to
  `binder-control` is controlled by its `0600` ownership.
- `req->major = MAJOR(binderfs_dev)` and the minor comes from a global IDA
  (`binderfs.c`).

**State:** **NOT VERIFIED inside a container.** 9E `CTL_ADD` succeeded in the
VM (`name=leos-test major=248 minor=4`).

### BF3 — Dynamic major, never hardcoded

**Required:** read the binder character major at runtime from `/proc/devices`
(or from the `BINDER_CTL_ADD` result) and use that value in device policy and
diagnostics. Never hardcode `248` or any other observed value.

**Why:** `init_binderfs()` calls `alloc_chrdev_region(&binderfs_dev, 0,
BINDERFS_MAX_MINOR, "binder")` once at driver initialization
(`binderfs.c:815`). The major is dynamically assigned per boot and is visible in
`/proc/devices`; the 9E boot happened to allocate `248`. Minors are allocated
per device from a global IDA.

**State:** documented; no runtime consumer yet.

### BF4 — Device permissions for Android users

**Required:** after device creation, the container's Android init/userspace must
set the ownership/mode its services and apps need. BinderFS creates nodes
`0600` owned by the userns root; a non-root Android app cannot open them until
the runtime grants access (for example, an init `chown`/`chmod` step or a
group-based policy).

**State:** **NOT DESIGNED.** No Android init exists in the current rootfs.

### BF5 — No host BinderFS bind mount

**Required:** do not bind-mount the host's BinderFS or host binder devices into
the container. Each container gets its own mount.

**Why:** a host mount shares the host Binder context and defeats per-container
isolation (see the architecture comparison, Option D).

**State:** the current container config has no active binder mount entries.

---

## 3. Device-access and cgroup requirements

### D1 — Device cgroup policy must match the cgroup hierarchy

**Observed:**

- Host cgroup filesystem: `cgroup2fs`.
- LXC 6 `common.conf` applies `lxc.cgroup2.devices.deny = a` plus an allowlist
  (null/zero/full/tty/console/ptmx/random/urandom/pts/fuse).
- The container uses `lxc.cgroup.devices.allow` (cgroup-v1 keys), which do not
  provide cgroup2 policy on a unified host. The LXC 6 `lxc.container.conf(5)`
  man page states that LXC ignores `lxc.cgroup.*` settings on systems that only
  use the unified hierarchy. The container is also privileged, but that does
  not by itself establish the effective device policy: on a BPF-capable host
  LXC can apply a cgroup2 allowlist to a privileged container; on LEOS 9E it
  cannot apply one at all.
- LXC 6's unified device controller is an eBPF
  `BPF_PROG_TYPE_CGROUP_DEVICE` program (LXC 6 man page).
- LEOS 9E has `CONFIG_CGROUP_DEVICE=y` (v1) but **not**
  `CONFIG_BPF_SYSCALL`/`CONFIG_CGROUP_BPF`.

**Required:** on a kernel with BPF support, generate cgroup2 allow rules for:

| Device | Rule | Notes |
|--------|------|-------|
| Binder major | `c <dynamic-major>:* rwm` | Major from `/proc/devices` at start; covers `binder-control` and created devices |
| DRM | `c 226:* rwm` | Verify the DRM major at runtime; `/dev/dri` bind mount required |
| Standard nodes | from `common.conf` | null, zero, full, tty, console, ptmx, random, urandom, pts, fuse |

**State:** **BLOCKED on LEOS 9E** (no BPF). Do not add cgroup2 rules to the
current kernel and claim enforcement.

### D2 — DRM/GPU access

**Required:** bind-mount `/dev/dri` (or the specific render node) into the
container and allow the DRM major in device policy. The current config has an
optional `/dev/dri` bind mount but no effective cgroup2 rule.

**State:** container has no verified graphics path; graphics integration is
outside F.3.

### D3 — Input and audio

**Required:** do not give the container raw input devices. MAI's input bridge
creates a virtual uinput device on the host and injects translated events;
audio uses the PipeWire socket. These are integration requirements for later
milestones, not Binder prerequisites.

**State:** not verified; the current container config does not mount Wayland or
PipeWire sockets.

### D4 — Network

**Required:** decide whether the Android container needs network access. The
current config uses `lxcbr0` + veth. A runtime that only installs/launches local
APKs may not need unrestricted network; if network is enabled, apply the same
seccomp/device posture. This is a product decision, not a Binder requirement.

**State:** current config has veth; not validated.

---

## 4. UID/GID requirements

### U1 — Non-overlapping subordinate ranges

**Observed:** `/etc/subuid` and `/etc/subgid` both contain:

```text
karlmark1337:100000:65536
root:100000:65536
```

The ranges are identical. The live LEOS ISO contains only
`mark:100000:65536`.

**Required:** assign non-overlapping ranges to every account that may start an
unprivileged container. The F.1 proposal (`root:200000:65536`) is a starting
point; confirm the account MAI uses before editing.

**State:** **NOT AUTHORIZED / NOT CHANGED.**

### U2 — `lxc.idmap` for unprivileged operation

**Observed:** the container has no `lxc.idmap`; it is privileged.

**Required:** add an idmap that maps container root to a host subordinate UID
and maps the Android UID range without exposing host root. Shift the rootfs
ownership to the mapped range before starting. Back up the rootfs/config first.

**State:** **NOT CONFIGURED.** Subuid edits alone would not change the current
container.

### U3 — Rootfs and data ownership

**Required:** the rootfs and `/data` volume must be owned by the mapped host
UIDs; no host-root-owned writable files inside the container. Validate with a
non-root host user and with `lxc-usernsexec`/idmapped mounts as appropriate.

**State:** not designed; current rootfs is host-root-owned.

---

## 5. LSM and seccomp requirements

### S1 — Seccomp profile

**Required:** a reviewed LXC seccomp profile loaded at container start,
preferably denylist for Android compatibility, with explicit handling of
syscalls Android needs. The profile must not silently disable itself.

**Verification:** `Seccomp: 2` in the container's `/proc/self/status`; a
known-denied syscall returns the configured errno; a normal Android/userspace
process still starts.

**State:** **NOT CONFIGURED** (empty profile). Kernel support is present.

### S2 — AppArmor profile

**Required:** load an AppArmor profile (for example LXC's default profile or a
generated MAI profile) and set `lxc.apparmor.profile`. Verify with
`/proc/self/attr/current` inside the container.

**State:** **IMPOSSIBLE on the 9E kernel** (`CONFIG_SECURITY_APPARMOR` not set).
WSL has AppArmor compiled but disabled (`enabled=N`). A kernel rebuild and
userspace policy are prerequisites. The current `unconfined` setting must not be
described as confinement.

### S3 — Capability drop

**Required:** keep the existing harmful-capability drop
(`mac_admin mac_override sys_time sys_module sys_rawio`) and review the full
capability set after unprivileged migration. An unprivileged container should
not retain host-root capabilities.

**State:** partial (the current drop list is present, but the container is
privileged).

### S4 — No new privileges

**Required:** set `no_new_privs` for the container where compatible with
Android; verify `/proc/self/status` inside the container.

**State:** not configured.

---

## 6. LEOS packaging and storage requirements

### P1 — LXC runtime in LEOS

**Observed:** the 9E live SquashFS contains no LXC binaries, libraries or
systemd units; `lxc` path count = 0. `libseccomp` is present.

**Required:** package LXC and its runtime dependencies for LEOS, including the
configuration templates, hooks and a supported start path. Decide whether to
use `lxc.service`/`lxc-net` or an MAI-managed lifecycle.

**State:** **NOT PACKAGED.**

### P2 — Persistent writable storage

**Observed:** the 9E ISO is a live SquashFS with a small writable cowspace; the
container rootfs is 1.1 GiB and Android data will grow.

**Required:** a persistent location for the container rootfs, Android `/data`,
logs and upgrades. The live ISO is not a product data store.

**State:** **NOT DESIGNED.**

### P3 — Boot and lifecycle

**Required:** start the container deterministically after the LEOS graphical
session and required mounts; stop it cleanly on shutdown; handle crash recovery;
do not block the desktop if the container fails.

**State:** not designed.

### P4 — Reproducible artifacts

**Required:** LXC version, container config, seccomp profile, kernel release and
rootfs image must be recorded in the build artifacts. No hand-edited live
system as the only source of truth.

**State:** not designed.

---

## 7. Android userspace requirements (M4.18.10, not F.3)

Binder devices are necessary but not sufficient. The container rootfs must
eventually contain:

- `/system` with the selected AOSP libraries and binaries,
- `servicemanager` (Binder context manager),
- `libbinder`/Bionic/ART,
- Android init/ueventd or an equivalent that sets device permissions,
- the framework services needed to install and launch APKs,
- a graphics/audio/input bridge compatible with the MAI model.

**Observed current state:** the rootfs is bare Ubuntu 22.04.5; none of the
above exists. No Android runtime claim is made.

**State:** **NOT STARTED.**

---

## 8. MAI integration requirements

### M1 — Preflight in the container's namespaces

`BinderPreflight` must run inside the container (or via `lxc-attach`) so its
mount/IPC/PID view is the container's, not the host's. A host-only report does
not prove container readiness.

**State:** detector implemented; example exists; **not wired into MAI**.

### M2 — Honest readiness states

MAI must not equate "device node exists" with "Binder works". The minimum gate
for advertising Android capability is:

1. `ProtocolVerified` (BINDER_VERSION passed) **and**
2. an external real-IPC smoke test (`tools/leos-binder-smoke`) passed inside the
   container, recorded with its log.

Until then, app launch must return a structured `ResourceUnavailable`-style
error, not fake success.

**State:** runtime currently has no preflight call; existing runtime tests use
explicit unavailability paths, which is the correct behavior.

### M3 — Kernel release and dynamic major in the report

The report must include the probed kernel release and observed binder
major/minor; the deployment scripts must derive the cgroup rule from the same
value.

**State:** kernel release added; cgroup integration blocked by kernel BPF gap.

---

## 9. Acceptance matrix

| ID | Requirement | Current state | Gate |
|----|-------------|---------------|------|
| K1 | Binder driver + BinderFS | PASS on LEOS 9E; FAIL on WSL | A1 |
| K2 | IPC/user namespaces | PASS (tested types) | A1 |
| K3a | Seccomp | available | B4 |
| K3b | AppArmor | **kernel lacks it** | A1/B4 kernel rebuild |
| K3c | cgroup2 device policy | **kernel lacks BPF** | A1/B4 kernel rebuild |
| K4 | Kernel release recorded | PASS (preflight field) | done |
| BF1 | BinderFS mount in container | NOT VERIFIED | A3 |
| BF2 | Device creation via binder-control | NOT VERIFIED (container) | A3 |
| BF3 | Dynamic major | documented | A3 |
| BF4 | Android device permissions | NOT DESIGNED | M4.18.10 |
| BF5 | No host BinderFS bind mount | architecture decision | done |
| D1 | cgroup2 device policy | **BLOCKED** | B4 |
| D2 | DRM access | not verified | later |
| D3 | Input/audio | not verified | later |
| U1 | subuid/subgid | duplicate ranges | B2 |
| U2 | idmap | absent | B3 |
| U3 | rootfs ownership | host-root | B3 |
| S1 | seccomp profile | empty | B4 |
| S2 | AppArmor profile | **impossible on 9E** | A1/B4 |
| S3 | capability drop | partial | B3 |
| S4 | no_new_privs | absent | B4 |
| P1 | LXC in LEOS | **absent** | LEOS integration |
| P2 | persistent storage | not designed | LEOS integration |
| P3 | lifecycle | not designed | LEOS integration |
| M1 | preflight in container | not wired | source work |
| M2 | honest IPC gate | design only | source work |
| M3 | release/major in report | release done; cgroup blocked | B4 |

---

## 10. Verdict

The Binder requirements are **satisfied at the kernel level on LEOS 9E** and
**not satisfied at the container, security-policy or Android-userspace levels**.
The two hard kernel gaps are AppArmor and the cgroup-v2 eBPF device controller;
both require a new kernel build, not a container configuration change. LXC
packaging and persistent storage are LEOS integration prerequisites. Actual
Binder IPC inside the container remains **NOT VERIFIED**.
