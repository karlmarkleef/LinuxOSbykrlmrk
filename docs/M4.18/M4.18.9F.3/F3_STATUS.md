# M4.18.9F.3 — Final Status

**Date:** 2026-12-08
**Milestone:** M4.18.9F.3 — Container Kernel & Binder Deployment Decision
**Scope:** investigation, architecture, requirements, review, and authorization
preparation. **No privileged operation was performed.**

---

## 1. Verdict

| Question | Answer |
|----------|--------|
| Is the kernel execution model established? | **YES** — LXC runs on the host kernel; WSL has no Binder, LEOS 6.6.164 does |
| Is a Binder deployment architecture selected? | **YES — Option A: LXC inside LEOS, per-container BinderFS** |
| Is the architecture deployable today? | **NO** — LEOS lacks LXC and persistent storage; kernel lacks AppArmor/BPF device policy |
| Is Binder verified inside the container? | **NO — NOT VERIFIED** |
| Is the MAI preflight reviewed and improved? | **YES** — 15/15 unit tests pass |
| Are authorization items listed separately? | **YES** — A1–A4, B1–B4 (B4 split) |
| Did F.3 start M4.18.10 or sync AOSP? | **NO** |

**F.3 is COMPLETE in its read-only/design scope.** The runtime gate remains
closed.

---

## 2. Deliverables

| File | Content |
|------|---------|
| `KERNEL_EXECUTION_MODEL_AUDIT.md` | WSL vs LEOS kernels, LXC execution model, LEOS userspace gap, kernel-config consequences |
| `BINDER_DEPLOYMENT_ARCHITECTURE_COMPARISON.md` | Options A–E, comparison matrix, selected Option A, conditions |
| `BINDER_DEPLOYMENT_REQUIREMENTS.md` | Kernel, BinderFS, device, UID/GID, LSM, packaging, MAI and acceptance requirements |
| `MAI_BINDER_PREFLIGHT_REVIEW.md` | Source changes, 15 tests, correctness review, integration gaps |
| `CONTAINER_SECURITY_DEPLOYMENT_PLAN.md` | Current vs target posture, phased B1–B4 plan, rollback, validation matrix |
| `AUTHORIZATION_REQUIRED_OPERATIONS.md` | A1–A4/B1–B4 itemized approvals; none performed |
| `F3_STATUS.md` | This document |

---

## 3. Source changes (verified)

| File | Change |
|------|--------|
| `android/mai-android-platform/src/binder.rs` | Added `KernelSupport::DriverWithoutBinderfs`, `BinderReadiness::BinderfsUnavailable`, `PreflightReport.kernel_release`, single-probe verdict consistency, namespace-scope docs, 4 new tests |
| `android/mai-android-platform/examples/binder-preflight.rs` | New read-only JSON reporter; exit 0/1/2 semantics; explicitly warns that `BINDER_VERSION` is not IPC |
| `docs/M4.18/M4.18.9F.3/*` | Seven reports |
| `docs/M4.18/IMPLEMENTATION_STATUS.md` | Updated F.3 status, test accounting, authorization gates |

The working tree also contains prior F.1/F.2 changes
(`android/mai-android-platform/Cargo.toml`, `src/lib.rs`, `src/network.rs`) and
other user changes. F.3 did not modify them. No commit or push was made.

---

## 4. Test accounting (exact)

Toolchain: `/root/.rustup/toolchains/1.89.0-x86_64-unknown-linux-gnu/bin`
(`rustc 1.89.0`), because the android workspace pins dependencies requiring
1.89.

### 4.1 Binder crate

| Command | Exit | Result |
|---------|------|--------|
| `cargo fmt -p mai-android-platform -- --check` | 0 | PASS |
| `cargo check -p mai-android-platform` | 0 | PASS (warnings only) |
| `cargo check -p mai-android-platform --examples` | 0 | PASS (warnings only) |
| `cargo test -p mai-android-platform --lib binder` | 0 | **15 passed, 0 failed, 0 ignored** |

### 4.2 Android workspace

| Command | Exit | Result |
|---------|------|--------|
| `cargo check --workspace` | 0 | PASS |
| `cargo test --workspace --exclude mai-security-manager --no-fail-fast` | 0 | **185 passed, 0 failed, 0 ignored** |
| `cargo fmt --all -- --check` | 0 | PASS |

The 185 includes the 15 Binder tests and the runtime/bridge/package tests.
`mai-security-manager` was excluded because it cannot link without
`libseccomp` (B1).

The pre-restart run of this suite also passed 185/185. A post-restart rerun hit
an incremental-compilation artifact (`failed to garbage collect finalized
incremental compilation session directory`); the final clean rerun with
`CARGO_INCREMENTAL=0` passed **185/185, exit 0**. The variable affects build
caching only, not test semantics.

### 4.3 Root workspace (separate from the android workspace)

| Command | Toolchain | Exit | Result |
|---------|-----------|------|--------|
| `cargo check --workspace` | pinned 1.89.0 | **101** | **FAIL** — dependency resolution: GTK4 0.11.5 stack requires rustc 1.92 |
| `cargo check --workspace` | installed stable 1.100.0 | 0 | PASS (warnings only) |
| `cargo fmt --all -- --check` | installed stable 1.100.0 | 0 | PASS |

The root `rust-toolchain.toml` pins 1.89.0, but `Cargo.toml` uses
`gtk4 = "0.11"` / `glib = "0.22"`, whose locked versions require 1.92+. This is
a pre-existing repository inconsistency; F.3 did not change the toolchain or
dependency versions. The root code itself compiles under the installed stable
toolchain.

### 4.4 Not run / blocked

| Item | State |
|------|-------|
| `mai-security-manager` tests | **BLOCKED** — missing native `libseccomp` |
| Root workspace test suite | not run (not required for F.3; toolchain mismatch) |
| Binder IPC inside the container | **NOT VERIFIED** — no authorization |
| AppArmor/cgroup2 device-policy tests | **BLOCKED** by 9E kernel capabilities |

---

## 5. Key findings

### 5.1 Observed facts

1. **WSL kernel has no Binder.** `6.18.54.1-microsoft-standard-WSL2`;
   `# CONFIG_ANDROID_BINDER_IPC is not set`; no Binder filesystem, device,
   mount or module.
2. **LXC shares the host kernel.** The `marklinux-android` container is
   `STOPPED`; under WSL it would run the WSL kernel and therefore cannot have
   Binder.
3. **LEOS 9E kernel has Binder.** `6.6.164-leos-m4.18.9e`;
   `CONFIG_ANDROID_BINDER_IPC=y`, `CONFIG_ANDROID_BINDERFS=y`; 9E proved
   BinderFS mount, protocol 8, a real one-way transaction, dynamic major 248,
   and a second BinderFS in a new IPC namespace.
4. **LEOS live root has no LXC.** `airootfs.sfs` contains no LXC binaries,
   libraries or units; it has libseccomp. Live `/etc/subuid`/`subgid` contain
   only `mark:100000:65536`.
5. **The container is not Android.** Rootfs is bare Ubuntu 22.04.5 (1.1 GiB);
   no `/system`, ART, `am`, `servicemanager`, `surfaceflinger` or APKs.
6. **The container is privileged and unconfined.** No `lxc.idmap`;
   `lxc.apparmor.profile = unconfined`; empty seccomp; cgroup-v1 keys.
7. **subuid/subgid ranges are duplicated.** Both files have
   `karlmark1337:100000:65536` and `root:100000:65536`.
8. **The 9E kernel lacks AppArmor and BPF.** `# CONFIG_SECURITY_APPARMOR is not
   set`; `# CONFIG_BPF_SYSCALL is not set`; no `CONFIG_CGROUP_BPF`.
9. **WSL AppArmor is disabled at runtime** (`enabled=N`) despite being
   compiled; WSL has BPF/cgroup2 support but no Binder.
10. **The Binder preflight is not integrated.** Scoped grep found no callers in
    the runtime/container crates.

### 5.2 Conclusions

1. Starting `marklinux-android` in WSL cannot verify Binder; a Binder-capable
   LEOS runtime with LXC is required.
2. Option A is the only architecture that uses the verified LEOS kernel,
   preserves per-container Binder isolation, and fits the product.
3. The 9E kernel is sufficient for Binder, seccomp and cgroup2 resource limits,
   but **not** for AppArmor or cgroup2 device allowlists. Those need a kernel
   rebuild, not a config edit.
4. `lxc.cgroup.devices.*` lines are inert on the cgroup2 host; the effective
   device policy is not verified. Privileged status is not a device-cgroup
   exemption: on a BPF-capable host LXC can enforce a cgroup2 allowlist for a
   privileged container, while the 9E kernel cannot enforce one at all.
5. BinderFS creates only `binder-control`; devices are created via
   `BINDER_CTL_ADD`; the major is dynamic and must be read from `/proc/devices`.
6. BinderFS nodes are created `0600` owned by the userns root; Android
   userspace must set permissions before non-root apps can open them.

### 5.3 Recommendations

1. Adopt Option A; package LXC into LEOS and provide persistent storage.
2. Prepare a Binder-capable test runtime (A1.1) before A2–A4; do not use WSL for
   Binder verification.
3. Rebuild the kernel for B4 with BPF/cgroup2 device support and AppArmor, or
   explicitly accept the weaker posture and document it.
4. Normalize subuid/subgid (B2), then migrate to unprivileged LXC (B3).
5. Wire `BinderPreflight` into the MAI lifecycle and run it inside the container;
   gate app launch on `ProtocolVerified` + a real IPC smoke test.
6. Do not claim Android support until M4.18.10 provisions a real userspace.

### 5.4 Unverified / assumptions

| Item | State |
|------|-------|
| Container BinderFS mount and device creation | **NOT VERIFIED** |
| Container Binder IPC | **NOT VERIFIED** |
| LXC start on the LEOS kernel | **NOT VERIFIED** |
| Unprivileged container behavior | **NOT VERIFIED** |
| Seccomp profile compatibility with Android | **NOT TESTED** |
| cgroup2 device policy on a rebuilt kernel | **NOT TESTED** |
| AppArmor on a rebuilt kernel | **NOT TESTED** |
| Android userspace boot | **NOT STARTED** |

---

## 6. Readiness matrix

| Layer | State |
|-------|-------|
| Kernel execution model | **VERIFIED** |
| WSL Binder | **ABSENT** |
| LEOS kernel Binder | **VERIFIED (9E VM)** |
| LEOS per-IPC-ns BinderFS | **VERIFIED (9E VM)** |
| LXC in LEOS | **ABSENT** |
| Persistent LEOS storage | **NOT DESIGNED** |
| Container on LEOS kernel | **NOT VERIFIED** |
| BinderFS in container | **NOT VERIFIED** |
| Binder IPC in container | **NOT VERIFIED** |
| Unprivileged LXC | **NOT CONFIGURED** |
| Seccomp | **NOT CONFIGURED** (kernel supports) |
| AppArmor | **IMPOSSIBLE on 9E** (kernel lacks) |
| cgroup2 device policy | **IMPOSSIBLE on 9E** (kernel lacks BPF) |
| cgroup2 resource limits | **NOT CONFIGURED** (kernel supports) |
| Android userspace | **ABSENT** (M4.18.10) |

---

## 7. Authorization state

All operations are **NOT AUTHORIZED** and were **NOT PERFORMED**:

| ID | Item | State |
|----|------|-------|
| A1.0 | Adopt LEOS kernel / Option A | **PROPOSED** |
| A1.1 | Prepare Binder-capable test runtime | **NOT AUTHORIZED** |
| A1.2 | Kernel rebuild for AppArmor/BPF | **NOT AUTHORIZED** |
| A2 | Start container | **NOT AUTHORIZED** |
| A3 | Mount BinderFS/create devices | **NOT AUTHORIZED** |
| A4 | Device access + real IPC | **NOT AUTHORIZED** |
| B1 | `libseccomp-dev` | **NOT AUTHORIZED** |
| B2 | subuid/subgid normalization | **NOT AUTHORIZED** |
| B3 | Unprivileged LXC migration | **NOT AUTHORIZED** |
| B4a | Seccomp | **NOT AUTHORIZED** |
| B4b | cgroup2 resource limits | **NOT AUTHORIZED** |
| B4c | cgroup2 device policy | **BLOCKED (kernel)** |
| B4d | AppArmor | **BLOCKED (kernel)** |

No blanket approval is requested. See
`AUTHORIZATION_REQUIRED_OPERATIONS.md` for commands, risks, rollback and
acceptance criteria.

---

## 8. Files and repository state

- No commits or pushes.
- HEAD remains `9718e29918c74126348dea7b0d939dce3a088e07`.
- `.gitignore` untouched.
- Existing ISOs, kernels, VMs, WSL VHDX, AOSP trees and user changes untouched.
- No ISO build, VM boot, container start/stop, BinderFS mount, device creation,
  package installation, `/etc/subuid`/`/etc/subgid` edit, AppArmor/seccomp/
  systemd/LXC change, or AOSP sync in F.3.

---

## 9. Next step

1. User reviews the seven reports and decides on A1.0 (architecture) and, if
   desired, A1.1 (test runtime).
2. Only after explicit approval: execute the approved item, capture exact
   commands/output, and update the tracker.
3. Do not start M4.18.10 or sync AOSP until the Binder deployment architecture
   and the container-level IPC gate are resolved.

**Final status: F.3 COMPLETE (read-only/design). Container Binder IPC remains
NOT VERIFIED.**

## 10. Independent Review Addendum — 2026-12-09

### Reconciliation verdict

**M4.18.9F.3: COMPLETE — Reconciled (design/documentation scope).** This means
the recorded findings and their evidence limits have been reconciled in this
dossier. It does not upgrade any prior live observation to independently
verified and does not change the runtime gate. Binder IPC inside Android LXC
remains **NOT VERIFIED**.

### Evidence classification

- **VERIFIED from saved artifacts:** the LEOS 9E build config has Binder and
  BinderFS enabled; `serial-run2.log` records BinderFS mount, protocol 8,
  transaction and second IPC namespace in the disposable VM. These artifacts
  do not prove LXC or Android-container behavior.
- **REPORTED, not independently reproduced:** WSL kernel/procfs observations,
  live LXC state/configuration, LEOS live-root inventory and container rootfs
  inspection. Raw console outputs/inventories were not retained in this report
  bundle.
- **RECOMMENDED:** Option A, LXC inside LEOS with per-container BinderFS. It is
  the design choice; packaging, persistence, policy enforcement and a real
  container test remain prerequisites.
- **NOT VERIFIED / BLOCKED:** container BinderFS/device/IPC; runtime lifecycle;
  AppArmor and cgroup2 eBPF device enforcement on the reported 9E config.

### BinderPreflight review reconciliation

The source comments describing BinderPreflight as read-only/side-effect-free
were too broad. In the bundled 6.6.164 Binder source, opening the device allocates and
registers transient `binder_proc` state; close schedules its cleanup. The ioctl
does not submit a Binder transaction and creates no persistent configuration,
so describe it as a non-transactional diagnostic probe with transient kernel
state.

`filesystem_registered()` conflates unreadable `/proc/filesystems` with
`DriverWithoutBinderfs` or `Missing`; that is not evidence that BinderFS is
absent. `ModuleState::Unknown` is declared but unreachable because unreadable
sysfs and `/proc/modules` are converted to “not present” booleans. These are
concrete source limitations for a later code change; only the inaccurate
probe-related documentation comments were corrected, without changing behavior
or API. No production MAI lifecycle caller was found, so the
preflight is diagnostic only. Container readiness requires running it inside
the container's relevant namespaces after BinderFS setup.

### Test evidence accounting

All Cargo command results in §§4 and 6.3, and the earlier F.2 totals, are
**REPORTED from the prior session**, not independently verified in this
reconciliation. The repository contains the serial VM logs but no raw Cargo
console transcript for these results. Thus the reported change from 11 to 15
Binder tests and 181 to 185 Android workspace tests is consistent with the
recorded four added tests, but the pass counts, toolchain outcomes, stale
incremental failure, and `CARGO_INCREMENTAL=0` rerun are not independently
reproducible from retained logs here. `mai-security-manager` remains **BLOCKED**
in the prior report by missing native `libseccomp`; no suite including it was
verified here. No build or test was run during reconciliation.

### Remaining blockers and authorization

No A1.0, A1.1, A1.2, A2–A4, or B1–B4 item is approved by this addendum. The
existing authorization table remains authoritative. No container, WSL, VM,
BinderFS, security policy, package, ISO, or AOSP state was changed.
