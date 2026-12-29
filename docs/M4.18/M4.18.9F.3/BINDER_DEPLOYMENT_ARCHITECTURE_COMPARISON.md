# M4.18.9F.3 — Binder Deployment Architecture Comparison

**Date:** 2026-12-08
**Status:** architecture decision made; no deployment performed.
**Related:** `KERNEL_EXECUTION_MODEL_AUDIT.md`,
`BINDER_DEPLOYMENT_REQUIREMENTS.md`,
`CONTAINER_SECURITY_DEPLOYMENT_PLAN.md`.

---

## 1. Decision summary

**Selected architecture: Option A — LXC inside LEOS, with a per-container
BinderFS instance mounted inside the container's IPC namespace.**

This is the only option that simultaneously:

1. runs on a kernel that actually has Binder (`6.6.164-leos-m4.18.9e`),
2. keeps Binder contexts isolated per container (no shared host binderfs),
3. integrates with the LEOS product rather than a development-only host,
4. avoids a second full operating-system image and its CPU/RAM/GPU overhead,
5. can be hardened incrementally once the kernel security features are enabled.

The decision is **conditional**. Before the architecture is deployable, LEOS
must ship LXC and provide persistent storage, and the security target requires
a kernel rebuild for AppArmor and cgroup-v2 device control. Those conditions do
not invalidate Option A; they define its remaining work.

---

## 2. Evaluation criteria

| Criterion | Why it matters |
|-----------|----------------|
| Kernel Binder capability | Binder is a kernel driver; userspace cannot substitute for it. |
| Isolation | One Android container must not see another container's Binder context or the host's. |
| Product fit | The runtime must ship in LEOS, not only in the build environment. |
| Graphics / audio / input | Android apps must appear as individual LEOS windows with audio and input. |
| Footprint | Mark Linux targets resource-constrained hardware; a second OS image is expensive. |
| Security | Least privilege, seccomp, device policy, LSM, UID/GID isolation. |
| Packaging effort | What must be added to LEOS and maintained. |
| Testability now | Can the option be verified with the existing 9E kernel/VM? |

---

## 3. Options

### Option A — LXC inside LEOS

**Model:** LEOS boots the `6.6.164-leos-m4.18.9e` kernel. LXC starts
`marklinux-android` as an unprivileged (target) container. The container mounts
its own BinderFS in its IPC namespace and creates `binder` (and optionally
`hwbinder`/`vndbinder`) through `binder-control`.

**Evidence for:**

- LEOS kernel has `CONFIG_ANDROID_BINDER_IPC=y` and
  `CONFIG_ANDROID_BINDERFS=y` (config lines 4247–4248).
- 9E proved BinderFS mount, protocol 8, a real one-way transaction, and a
  second BinderFS in a new IPC namespace (`serial-run2.log`).
- BinderFS is `FS_USERNS_MOUNT`; a user-namespace root can mount it, so the
  per-container model does not require a privileged host mount.
- LXC supplies user/mount/pid/net/ipc namespaces, cgroups, seccomp and a
  lifecycle API that MAI can drive.

**Evidence against / gaps:**

- The LEOS live ISO ships **no LXC** (`airootfs.sfs` file list; `lxc` path
  count = 0). LXC must be packaged.
- The live ISO is ephemeral; a persistent rootfs/data location is required.
- The current container is privileged, unconfined, has no seccomp profile and
  no idmap; it must be migrated.
- The 9E kernel lacks AppArmor and `BPF_SYSCALL`/`CGROUP_BPF`, so the strongest
  device/LSM policies cannot yet be enforced.
- Container-level Binder IPC has never been run on LEOS; only the kernel was
  proven.

**Verdict:** **SELECTED**, conditional on packaging, persistence, security
migration and a container-level authorized test.

### Option B — LXC inside WSL (the current container)

**Model:** keep `marklinux-android` in WSL and treat WSL as the Android runtime.

**Evidence against:**

- WSL kernel `6.18.54.1-microsoft-standard-WSL2` has
  `# CONFIG_ANDROID_BINDER_IPC is not set`; no Binder filesystem, devices,
  mounts or module.
- The kernel is Microsoft's; a custom Binder-enabled WSL kernel would be a WSL
  configuration/kernel change, is outside the product architecture, and is not
  authorized.
- WSL AppArmor is disabled at runtime (`enabled=N`); WSL is a development
  environment, not the LEOS product.
- WSLg and WSL device/audio integration are not the LEOS desktop model.

**Verdict:** **REJECTED for Binder.** WSL remains a build/test environment only.
The current container can still be used to test LXC mechanics, but a Binder
pass there is impossible.

### Option C — Dedicated runtime VM

**Model:** LEOS runs a separate Linux VM (KVM/VMware/VirtualBox) whose guest
kernel is configured for Binder and Android; the container or Android runtime
lives in that VM.

**Evidence for:**

- The guest kernel can enable Binder, AppArmor, BPF and any required config.
- Strong isolation boundary between Android and the LEOS host.
- Could serve as a test vehicle for LXC + Binder if a product-environment test
  is not yet possible.

**Evidence against:**

- A second kernel/OS image consumes RAM/CPU/storage on a 24 GB target and adds
  boot/lifecycle complexity.
- GPU acceleration, DMA-BUF sharing, Wayland surface export, PipeWire audio and
  input injection across a VM boundary are significantly more complex than
  inside the host kernel.
- Nested virtualization/GPU passthrough is hardware-dependent and conflicts
  with the goal of a lightweight integrated runtime.
- It duplicates the kernel-security work instead of fixing the LEOS kernel.

**Verdict:** **REJECTED as the product architecture.** May be considered as a
temporary verification vehicle only if A1 authorization explicitly chooses it;
it is not the selected design.

### Option D — Host BinderFS bind-mounted into the container

**Model:** mount BinderFS once on the LEOS host and bind-mount `/dev/binderfs`
(or individual binder devices) into the container (Waydroid-style host Binder).

**Evidence against:**

- All containers share the host Binder context; per-container isolation is lost.
- A container with access to the host binder devices can interact with host
  binder clients/servers, depending on IPC namespace and device ownership.
- It requires a host-level mount and device policy, expanding the privileged
  surface.
- F.2 already selected per-container BinderFS over this model; the kernel source
  confirms BinderFS is designed for per-IPC-namespace instances
  (`FS_USERNS_MOUNT`, `binder-control`).

**Verdict:** **REJECTED** for isolation and least privilege.

### Option E — Waydroid as the product runtime

**Model:** use Waydroid's host-Binder + LXC + Android image stack directly.

**Evidence for:** it is a working reference implementation of Android-on-Linux
and demonstrates the kernel/container mechanics.

**Evidence against:**

- It is explicitly a reference, not the product architecture.
- It relies on host Binder and its own image/session model, which conflicts with
  the per-container isolation and MAI-controlled lifecycle goals.
- Product requirements (individual LEOS windows, MAI install/launch/uninstall,
  custom AOSP subset) are not satisfied by adopting it wholesale.

**Verdict:** **REFERENCE ONLY.** Useful for study; not selected.

---

## 4. Comparison matrix

Legend: **+** good, **0** neutral/conditional, **−** poor/blocking.

| Criterion | A: LXC in LEOS | B: LXC in WSL | C: Dedicated VM | D: Host binderfs | E: Waydroid |
|-----------|:---:|:---:|:---:|:---:|:---:|
| Kernel has Binder | + (9E verified) | − (config off) | + (if configured) | + (LEOS) | + (host) |
| Per-container Binder isolation | + | − (kernel absent) | + | − (shared) | − (shared) |
| Product fit (ships in LEOS) | + | − | 0 | 0 | − |
| Graphics/audio/input integration | 0 (work, but native) | − (WSL model) | − (VM boundary) | 0 | 0 |
| Footprint on 24 GB target | + | + (dev only) | − (second OS) | + | 0 |
| Security hardening path | 0 (kernel rebuild needed) | − (dev host) | + (guest kernel) | − (host mount) | − (host Binder) |
| Packaging effort | 0 (LXC + storage) | + (already there) | − (VM image) | 0 | − (image/session) |
| Testable with existing 9E evidence | + (kernel proven) | − | 0 | 0 | 0 |
| **Decision** | **SELECTED** | **REJECTED** | **REJECTED (product)** | **REJECTED** | **REFERENCE** |

---

## 5. Why Option A wins

1. **It uses the kernel that already passed the Binder gate.** The 9E kernel is
   the only verified Binder-capable kernel in the project. Running LXC inside
   LEOS reuses that work instead of creating a second kernel path.
2. **It preserves isolation.** A BinderFS instance is tied to the IPC namespace
   in which it is mounted; a per-container mount gives each Android container
   its own binder context. A host bind-mount does not.
3. **It matches the product.** MAI is a LEOS component; the runtime should be a
   LEOS-managed container, not a WSL artifact or a separate OS.
4. **It leaves a credible hardening path.** Once LEOS ships a kernel with
   AppArmor and BPF/cgroup-device support, the same container can be migrated
   to unprivileged operation with seccomp and device allowlists. The
   architecture does not need to be replaced.
5. **It is testable in stages.** Kernel-level Binder is already proven; the next
   gates (start container, mount BinderFS, run IPC) are discrete authorized
   operations.

---

## 6. Conditions attached to the decision

The architecture is **selected but not deployable** until these are resolved:

| # | Condition | Owner milestone | State |
|---|-----------|-----------------|-------|
| 1 | Package LXC and runtime dependencies into LEOS | LEOS integration (new) | NOT DONE |
| 2 | Provide persistent storage for rootfs/Android data | LEOS integration (new) | NOT DESIGNED |
| 3 | Provide a Binder-capable test vehicle with LXC | A1 authorization | NOT AUTHORIZED |
| 4 | Start the container on the LEOS kernel | A2 | NOT AUTHORIZED |
| 5 | Mount per-container BinderFS + create devices | A3 | NOT AUTHORIZED |
| 6 | Prove device access + real Binder IPC inside the container | A4 | NOT AUTHORIZED |
| 7 | Normalize subuid/subgid | B2 | NOT AUTHORIZED |
| 8 | Migrate to unprivileged LXC | B3 | NOT AUTHORIZED |
| 9 | Add seccomp + cgroup2 resource limits | B4 | NOT AUTHORIZED |
| 10 | Enable cgroup2 device policy (BPF) and AppArmor (kernel rebuild) | A1/B4 prerequisite | KERNEL LACKS SUPPORT |
| 11 | Provision Android userspace (`/system`, servicemanager, ART) | M4.18.10 | NOT STARTED |

Condition 10 is the important correction from F.3: the 9E kernel cannot enforce
the full B4 policy. It is not a reason to choose a different architecture; it
is a required kernel change before the security claims are made.

---

## 7. What would change the decision

The decision should be revisited if any of the following becomes true:

- LEOS cannot ship or maintain LXC (packaging/size/policy blocker).
- The LEOS kernel cannot be rebuilt with AppArmor/BPF within the product's
  constraints, and the security target cannot be relaxed.
- Graphics/audio/input integration inside LXC proves unworkable and a VM
  boundary becomes necessary.
- Per-container BinderFS fails inside a real unprivileged container on the
  LEOS kernel (an A3/A4 failure), not merely because of WSL.

Absent such evidence, Option A remains the correct architecture.

---

## 8. Verdict

| Question | Answer |
|----------|--------|
| Which architecture is selected? | **Option A: LXC inside LEOS, per-container BinderFS** |
| Is it deployable today? | **No** — LXC is not in LEOS; storage and security work remain |
| Is the kernel capable? | **Binder yes (9E verified); AppArmor and cgroup2 device policy no** |
| Is container Binder IPC verified? | **No — NOT VERIFIED** |
| Is WSL a valid runtime? | **No — Binder impossible** |
| Is a dedicated VM the product? | **No — rejected as product architecture** |
| Is Waydroid the product? | **No — reference only** |
