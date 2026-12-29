# M4.18.9F.2 — Final Status

**Date:** 2026-12-08
**Scope:** read-only infrastructure audit + project-owned source work.
**Authorization boundary:** respected throughout — no BinderFS mount, no
device node creation, no permission change, no container state change, no
package installation, no host configuration change.

## 1. Deliverables

| File | Content |
|------|---------|
| `BINDER_KERNEL_AUDIT.md` | Running-kernel audit (WSL host has **no** Binder support) vs LEOS 6.6.164 (compiled-in + 9E runtime evidence) |
| `BINDERFS_LINUX_6_6_COMPATIBILITY.md` | Linux 6.6 BinderFS interface verified from `kernel/linux-gregkh` source |
| `BINDER_DEVICE_DISCOVERY.md` | Device inventory (none on build host) + runtime discovery method |
| `LXC_BINDER_ACCESS_ANALYSIS.md` | Container config analysis; per-container BinderFS selected over host bind-mount; no security weakening |
| `MAI_BINDER_PREFLIGHT_IMPLEMENTATION.md` | New Rust preflight module, verified with 11 passing tests |
| `BINDER_IPC_VERIFICATION_PLAN.md` | Reproducible staged test plan (not executed) |
| `F2_AUTHORIZATION_REQUIRED_OPERATIONS.md` | Itemized operations still needing authorization |

## 2. Source changes (verified)

| File | Change |
|------|--------|
| `android/mai-android-platform/src/binder.rs` | NEW: `BinderPreflight` detector + `PreflightReport` + `BinderReadiness` ladder + `BINDER_VERSION` probe + 11 unit tests |
| `android/mai-android-platform/src/lib.rs` | `pub mod binder;` |

### Verification commands and results (WSL `MarkLinuxBuildTools`)

| Command | Exit code | Result |
|---------|-----------|--------|
| `cargo check -p mai-android-platform` | 0 | PASS (warnings are pre-existing in the crate) |
| `cargo test -p mai-android-platform --lib binder` | 0 | **11 passed; 0 failed; 0 ignored** |
| `cargo fmt -p mai-android-platform -- --check` | 0 | PASS |

## 3. Key findings

1. **The WSL build host kernel (`6.18.54.1-microsoft-standard-WSL2`) has no
   Binder support at all** — `# CONFIG_ANDROID_BINDER_IPC is not set`, no
   filesystem registration, no mounts, no device nodes, no module. Binder can
   never run under this kernel.
2. **The LEOS kernel `6.6.164-leos-m4.18.9e` does provide real Binder** —
   verified at runtime in the 9E disposable VM (BinderFS mounted, protocol 8,
   real one-way IPC transaction). That evidence does NOT extend to the
   `marklinux-android` container, which has never had Binder tested inside
   it.
3. **The container is STOPPED** and its Binder mount lines are commented out.
   The legacy host-bind-mount model (Waydroid style) is rejected in favor of
   per-container BinderFS (works with `FS_USERNS_MOUNT`, IPC-namespace
   isolated).
4. `hwbinder`/`vndbinder` are **not unconditionally required**; only `binder`
   is mandatory for the minimal userspace. `vndbinder` is not needed for the
   single-partition model.
5. The decisive open question is **which kernel runs the container** (A1 in
   `F2_AUTHORIZATION_REQUIRED_OPERATIONS.md`). Under the current WSL kernel
   Binder is impossible regardless of any container configuration.

## 4. Verdicts per completion criterion

| Criterion | Status |
|-----------|--------|
| Kernel capabilities accurately documented | **DONE** |
| BinderFS requirements verified | **DONE** (from 6.6.164 source) |
| Container access constraints understood | **DONE** |
| MAI preflight implemented and tested | **DONE** (11/11 tests) |
| Reproducible Binder IPC test plan | **DONE** |
| Actual Binder runtime | **NOT VERIFIED / BLOCKED** (no authorized real IPC test has succeeded in the container) |

**F.2 read-only scope: COMPLETE.** Actual Binder runtime remains BLOCKED as
required. F.3 (graphics) and M4.18.10 (AOSP sync) were not started.

## 5. Outstanding blockers (carried forward)

1. **A1 — runtime kernel decision** for the container (blocks all Binder
   runtime work).
2. **A2–A4 — container start + binderfs mount + smoke test** (authorization).
3. **B1 — `libseccomp-dev`** install (blocks `mai-security-manager` tests;
   from F.1).
4. **B2–B4 — subuid/subgid normalization, unprivileged LXC migration,
   AppArmor binder-mount rule** (from F.1).