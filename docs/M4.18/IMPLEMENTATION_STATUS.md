# M4.18 — Implementation Status

**Project:** Mark Linux / LEOS
**Scope:** M4.18.9D → M4.18.10 (kernel repair, VM boot, container integration,
first real APK as an individual LEOS window)
**Updated:** 2026-12-09
**Rule:** statuses reflect observed evidence only. Configuration is not
compilation; compilation is not boot; a running container is not Android; an
installed APK is not a launched APK; a process is not a rendered window.

---

## 1. Milestone Summary

| Milestone | Status | Evidence | Blocker |
|-----------|--------|----------|---------|
| M4.18.9D — Kernel configuration repair | **COMPLETE** | validated fragment + config + 270-line diff + validation PASS | none |
| M4.18.9E — Disposable VM boot & Binder | **COMPLETE** (disposable-VM scope) | kernel boot, filesystems, VMware drivers, namespaces, Binder all PASS in two VM runs; **phase 2 LEOS live ISO boot PASS** (2026-12-07) | none for the kernel gate; container integration is F.3+ |
| M4.18.9F — Container security & graphics | **F.1–F.6 documentation COMPLETE; F.7 PARTIAL; F.9 source compiled, tests PASS, Clippy FAIL; runtime BLOCKED** | F.9 H:-only toolchain export PASS; `cargo check/test/fmt` PASS (245/245 tests); Clippy FAIL on pre-existing lint debt (330 denied items); audit Pass 2/xKCode NOT RUN | Android graphics producer/window path unverified; A1.0 NOT APPROVED; runtime gates unauthorized; Clippy cleanup and independent audit pending |
| M4.18.10 — Minimal Android userspace & first APK | **BLOCKED** | AOSP partial checkout audited | depends on 9F; needs additional AOSP sources and build authorization |

9D and 9E have build/runtime evidence. 9F has source/design/documentation
evidence through F.6 and partial source remediation in F.7, but no container or
Android application runtime evidence. MAI lifecycle behavior, Package Manager
installation/registry synchronization, and Android graphics still have open
verification gaps. 10 has not started. None of the remaining runtime claims is
complete.

### 1.1 Repository snapshot (2026-12-07; F.3 re-check in §6.3)

| Item | Value |
|------|-------|
| HEAD | `9718e29918c74126348dea7b0d939dce3a088e07` (`lol`) |
| Changed entries in working tree | 158 at the 2026-12-07 snapshot; F.3 added reports/source without committing |
| Rust toolchain | system rustc/cargo 1.85.1; F.3 used 1.89.0 (android) and stable 1.100.0 (root check) |
| `cargo fmt --all -- --check` | **PASS** (exit 0) |
| `cargo test --lib --workspace --offline` | **BLOCKED under 1.85.1** (locked deps require rustc 1.92); android workspace PASS under 1.89.0 (§6.3) |

The working tree contains user changes that postdate the M4.18.9C audit; they
are preserved and not reverted. F.3 made no commit or push.

---

## 2. M4.18.9D — Kernel Configuration Repair

**Status: COMPLETE** (validated configuration; the kernel build and boot were
executed under M4.18.9E).

### 2.1 Source state

| Item | Value |
|------|-------|
| Tree | `kernel/linux-gregkh` |
| Version | `v6.6.164-dirty` |
| Commit | `5988c32aec6c8c13172e7cbec889a6f68e1baf6c` |
| Dirty files | 13 (netfilter/UAPI/litmus), preserved untouched |
| Diffstat | 423 insertions / 796 deletions |

### 2.2 Produced artifacts

| Artifact | Path | State |
|----------|------|-------|
| Repair fragment | `kernel/configs/leos-m4.18.9d.fragment` | 20 options, validated |
| Validation script | `scripts/kernel/validate-m4.18.9d-config.sh` | reproducible, PASS |
| Base config | `kernel/build/m4.18.9d/config.base` | SHA-256 `c8fd8cf4…` |
| Validated config | `kernel/build/m4.18.9d/config.validated` | SHA-256 `bba5591c…` |
| Config diff | `kernel/build/m4.18.9d/config.diff` | 270 lines |
| Baseline audit | `docs/M4.18/M4.18.9D/KERNEL_BASELINE_AUDIT.md` | written |
| Repair report | `docs/M4.18/M4.18.9D/KERNEL_CONFIG_REPAIR.md` | written |
| Binder verification | `docs/M4.18/M4.18.9D/BINDER_KCONFIG_VERIFICATION.md` | written |
| FS/VMware matrix | `docs/M4.18/M4.18.9D/FILESYSTEM_AND_VMWARE_DRIVER_MATRIX.md` | written |
| Config diff report | `docs/M4.18/M4.18.9D/KERNEL_CONFIG_DIFF.md` | written |
| Build readiness | `docs/M4.18/M4.18.9D/BUILD_READINESS.md` | written |

### 2.3 Validation evidence

- 20 required symbols asserted; all `OK`.
- `CONFIG_ASHMEM` / `CONFIG_FS_BINDER` absent (0 matches).
- Live `.config`, `auto.conf`, `autoconf.h`, `vmlinux`, `bzImage` unchanged
  before/after validation.
- Delta: 15 changed values, 66 dependency-selected additions, 4 removals
  (2 dangling, 2 hidden bookkeeping), 0 existing `=y` features lost.
- Result line: `VALIDATION PASSED`.

### 2.4 What 9D alone did **not** prove

At the time 9D closed, none of the following had been demonstrated:

- The kernel was **not built**.
- BinderFS was **not mounted**.
- No Binder transaction had run.
- SquashFS/EROFS/overlay/VMware drivers were **not runtime-tested**.
- The existing ISO was not modified, and its stock kernel was still the only
  kernel present inside it.

All five were subsequently addressed by the authorized build and M4.18.9E VM
runs; see §3. The statements remain here as the accurate 9D-era scope.

### 2.5 Authorization and outcome

1. Kernel build (WSL, versioned output `kernel/build/m4.18.9e/`) — **approved
   and completed**.
2. Disposable VMware VM creation and boot — **approved and completed**.

Exact build results, runtime evidence, and limitations are in §3 and
`docs/M4.18/M4.18.9E/`.

---

## 3. M4.18.9E — Disposable VM Boot & Binder Verification

**Status: COMPLETE for the authorized disposable-VM scope.**

### 3.1 Kernel build

| Item | Value |
|------|-------|
| Source | pristine `v6.6.164` archive, commit `5988c32aec6c8c13172e7cbec889a6f68e1baf6c` |
| Why not the working tree | the 13 dirty netfilter/UAPI/litmus files are unrelated and were preserved untouched |
| Config | `kernel/build/m4.18.9d/config.validated`, byte-identical to `config.build` |
| Release | `6.6.164-leos-m4.18.9e` |
| bzImage | 13,739,008 bytes, SHA-256 `dd8796cb…` |
| vmlinux | 51,705,640 bytes, SHA-256 `8c2dc4d3…` |
| System.map | 7,688,254 bytes, SHA-256 `c78cb63f…` |
| Build time | 2026-12-07 21:18:43 +07, gcc 14.2.0, 0 errors |
| Output | `kernel/build/m4.18.9e/` (new path; existing artifacts unchanged) |

### 3.2 VM and media

| Item | Value |
|------|-------|
| VM | `MAI/VMs/m4189e-binder-test/` (new, disposable) |
| Hardware | 2 vCPU, 4096 MB, PVSCSI 16 GB sparse disk, vmxnet3 NAT, IDE CD-ROM, BIOS |
| Serial | file-backed, captured to `serial-run1.log` / `serial-run2.log` |
| Run 1 ISO | `builds/iso/Mark-Linux-M4.18.9E-binder-smoke.iso`, SHA-256 `81420f85…` |
| Run 2 ISO | `builds/iso/Mark-Linux-M4.18.9E-binder-smoke-r2.iso`, SHA-256 `96f95e1e…` |

Both ISOs are new files. The existing LEOS ISO was not modified.

### 3.3 Runtime results

| Area | Result | Evidence |
|------|--------|----------|
| Kernel boot | **PASS** | `Linux version 6.6.164-leos-m4.18.9e`, 2 CPUs, 4 GB RAM, clean ACPI S5 power-off |
| SquashFS/XZ | **PASS** | mounted image + payload read |
| EROFS/microLZMA | **PASS** | mounted image + payload read; upstream `EXPERIMENTAL` warning recorded |
| OverlayFS | **PASS** | lower read, merged write, upperdir confirmed |
| User namespace | **PASS** | `unshare -U -r`, UID 0 inside |
| Mount namespace | **PASS** | tmpfs mount inside new namespace |
| Cgroup v2 + memory | **PASS** | `cgroup.controllers` includes `memory` |
| vmwgfx / DRM | **PASS** | `vmwgfx 2.20.0`, `/dev/dri/card0`, fbcon bound |
| vmxnet3 | **PASS** (probe/link) | `eth0`, link up 10 Gbps; no IP configured |
| PVSCSI | **PASS** | adapter rev 2, `sda` and `sr0` enumerated |
| vmmouse | **PASS** (probe) | two VMMouse input devices |
| BinderFS mount | **PASS** | `binder`, `hwbinder`, `vndbinder`, `binder-control`, `features` |
| Binder IPC | **PASS** | protocol 8; `BINDER_CTL_ADD` major 248/minor 4; real one-way `BR_TRANSACTION` with code/flags/payload; buffer freed |
| Binder namespace | **PASS** | second binderfs mounted in a new IPC namespace |

Runtime inventory: **14/14** `/init` step markers and **9/9** Binder ABI
operations passed, 0 failed, 0 ignored. Run 2 is authoritative; run 1 differed
only in a test-harness looper warning that run 2 fixed.

### 3.4 Evidence

| Document | Content |
|----------|---------|
| `M4.18.9E/VM_BOOT_RESULTS.md` | VM, media, boot identity, shutdown |
| `M4.18.9E/FILESYSTEM_RUNTIME_RESULTS.md` | SquashFS, EROFS, overlay |
| `M4.18.9E/VMWARE_DRIVER_RUNTIME_RESULTS.md` | vmwgfx, vmxnet3, PVSCSI, vmmouse |
| `M4.18.9E/BINDER_RUNTIME_RESULTS.md` | mount, version, allocation, transaction |
| `M4.18.9E/NAMESPACE_AND_CGROUP_RESULTS.md` | user/mount/IPC namespaces, cgroup v2 |
| `M4.18.9E/EVIDENCE_AND_CLEANUP.md` | hashes, inventory, rollback, phase 2 |
| `M4.18.9E/logs/serial-run1.log` | full serial evidence, run 1 |
| `M4.18.9E/logs/serial-run2.log` | full serial evidence, run 2 |
| `M4.18.9E/logs/serial-phase2.log` | full serial evidence, phase-2 LEOS ISO boot |

### 3.5 Limitations and phase 2

- **Phase 2 (2026-12-07, executed and PASS):** the LEOS live ISO was booted with the
  repaired kernel. The real ArchISO initramfs, live root, systemd, desktop, network,
  and clean shutdown were exercised against `6.6.164-leos-m4.18.9e`. See §3.6. Phase 2 is
  complete; the next integration gate before 9F was cleared.
- `/dev/fb0` is absent because `CONFIG_FB_DEVICE` is not set; fbcon and the
  kernel framebuffer themselves work.
- Network connectivity: **proved in phase 2** (NetworkManager/DHCP lease on
  `ens192`, address `192.168.84.179`).
- Absolute-pointer motion, seccomp filtering, and PID/NET/UTS namespace unsharing
  were not tested (phase 2 scope was kernel→live-root→systemd→session→network).
- This is a kernel/ABI Binder test, not Android libbinder or a container run.

### 3.6 Phase 2 — LEOS Live ISO Boot

**Status: PASS** (executed 2026-12-07; authorized phase-2 scope).

The conditional phase 2 — boot a *copy* of the LEOS live ISO with the repaired kernel —
was executed and passed. Details, artifacts, and evidence:
`docs/M4.18/M4.18.9E/PHASE_2_LEOS_ISO_BOOT_RESULTS.md`.

- Phase-2 output ISO: `builds/iso/Mark-Linux-M4.18.9E-leos-kernel-test.iso`, SHA-256
  `330a00c0…` (source `Mark-Linux-0.0.3_dev-021226_11911-M4.17.1-hotfix2.iso` unchanged,
  SHA-256 `1fd34359…`).
- Embedded kernel: `6.6.164-leos-m4.18.9e`, bzImage SHA-256 `dd8796cb…`.
- Boot evidence: kernel version/cmdline, vmwgfx/DRM init, real initramfs mount of
  `/marklinux/x86_64/airootfs.sfs`, systemd takeover, `Reached target Graphical Interface`,
  Wayland/Hyprland session, DHCP lease, clean shutdown.
- Serial evidence: `docs/M4.18/M4.18.9E/logs/serial-phase2.log`, SHA-256 `F72F6FC8…`.

### 3.7 Verdict

**PASS.** The built kernel boots a real VMware VM, mounts the required
filesystems, drives the VMware devices, provides the container prerequisites,
performs real Binder IPC, and — as of phase 2 — boots the real LEOS live ISO
with the repaired kernel, reaching the graphical session. The LEOS-ISO
integration is now **proven**, not merely open.

---

## 4. M4.18.9F — Android Container Security & Graphics

**Status: F.1, F.2 and F.3 are COMPLETE within source/design scope.
Container runtime remains BLOCKED.**

### 4.1 Current state (revalidated 2026-12-08)

| Item | Observed |
|------|----------|
| Container | `marklinux-android` |
| State | `STOPPED` |
| Rootfs | Ubuntu 22.04.5, 1.1 GiB; **no Android userspace** (`/system`, ART, `am`, `servicemanager`, `surfaceflinger`, APKs absent) |
| Privileged | yes (no `lxc.idmap`) |
| AppArmor | `lxc.apparmor.profile = unconfined` |
| Seccomp | empty (`lxc.seccomp.profile =`) |
| Cgroup keys | cgroup-v1 form (`lxc.cgroup.*`); inert on the cgroup2 host |
| Binder mount | none active |
| Host WSL kernel | `6.18.54.1-microsoft-standard-WSL2`; `# CONFIG_ANDROID_BINDER_IPC is not set` |
| LEOS kernel | `6.6.164-leos-m4.18.9e`; Binder + BinderFS `y`; **AppArmor not set**; **BPF syscall not set** |
| LEOS live root | no LXC binaries/packages; live `/etc/subuid`/`subgid` = `mark:100000:65536` |
| Host subuid/subgid | duplicate `karlmark1337:100000:65536` and `root:100000:65536` |

An LXC container runs on its host's kernel. In WSL that kernel has no Binder;
the current container therefore cannot pass a Binder test there. The LEOS kernel
does have Binder, but LEOS does not yet ship LXC and the live ISO is ephemeral.

### 4.2 F.1/F.2 outcomes (source/read-only)

- F.1 fixed the uinput ioctl base, `BUS_VIRTUAL`, capability numbering,
  duplicate capabilities/Location permission, and replaced the seccomp BPF
  placeholder with a libseccomp implementation. 170 tests passed; the
  `mai-security-manager` tests remain unlinkable without native `libseccomp`.
- F.2 added `android/mai-android-platform/src/binder.rs` (`BinderPreflight`),
  reported WSL as Binder-incapable and LEOS 6.6.164 as Binder-capable, and
  left container Binder IPC `NOT VERIFIED`.
- F.2 verification: 11 Binder tests, 181 android-workspace tests, fmt PASS.

### 4.3 F.3 outcomes (read-only/design)

- **Architecture selected: Option A — LXC inside LEOS, with a per-container
  BinderFS mounted in the container's IPC namespace.**
- WSL is rejected for Binder; a dedicated runtime VM is rejected as the product
  architecture; host BinderFS bind-mounting is rejected for isolation; Waydroid
  remains reference-only.
- **Critical kernel finding:** the 9E kernel cannot enforce AppArmor
  (`CONFIG_SECURITY_APPARMOR` not set) or the cgroup-v2 eBPF device controller
  (`CONFIG_BPF_SYSCALL`/`CONFIG_CGROUP_BPF` not set). The existing
  `lxc.cgroup.devices.*` keys are cgroup-v1-only and inert on the cgroup2 host.
  Privileged status does not by itself prove the effective device policy: a
  BPF-capable host can still apply a cgroup2 allowlist to a privileged
  container, while the 9E kernel cannot enforce one at all.
- **BinderFS finding:** a fresh mount contains only `binder-control`; devices
  are created via `BINDER_CTL_ADD`; the character major is dynamic (9E allocated
  248) and must be read from `/proc/devices`, never hardcoded. Nodes are created
  `0600` owned by the userns root, so Android userspace must set permissions.
- **LEOS gap:** LXC is absent from the live root and the live ISO has no
  persistent container/data storage.
- **Preflight improvements:** `KernelSupport::DriverWithoutBinderfs`,
  `BinderReadiness::BinderfsUnavailable`, `kernel_release` reporting,
  single-probe verdict consistency, namespace-scope documentation, and a
  read-only example. **15/15 Binder tests pass.**
- **Full android workspace:** 185 tests passed, 0 failed (excluding
  `mai-security-manager`); fmt PASS.
- **Container Binder IPC remains NOT VERIFIED.**

Reports: `docs/M4.18/M4.18.9F.3/` (`KERNEL_EXECUTION_MODEL_AUDIT.md`,
`BINDER_DEPLOYMENT_ARCHITECTURE_COMPARISON.md`,
`BINDER_DEPLOYMENT_REQUIREMENTS.md`, `MAI_BINDER_PREFLIGHT_REVIEW.md`,
`CONTAINER_SECURITY_DEPLOYMENT_PLAN.md`,
`AUTHORIZATION_REQUIRED_OPERATIONS.md`, `F3_STATUS.md`).

### 4.4 Required authorizations (separate approvals)

- **A1.0** adopt the LEOS 6.6.164 kernel / Option A (decision).
- **A1.1** prepare a Binder-capable LEOS test runtime with LXC (test ISO,
  persistent test system, or minimal QEMU harness).
- **A1.2** optional kernel rebuild with AppArmor and BPF/cgroup2 device support.
- **A2** start the container on the Binder-capable runtime.
- **A3** mount per-container BinderFS and create devices.
- **A4** verify device access and real Binder IPC.
- **B1** install `libseccomp-dev` in the build environment.
- **B2** normalize `/etc/subuid` and `/etc/subgid`.
- **B3** migrate LXC to unprivileged operation.
- **B4a–B4d** seccomp, cgroup2 resource limits, cgroup2 device policy,
  AppArmor. B4c/B4d are additionally blocked by the 9E kernel.

No blanket approval is requested. Details, commands, risks and rollback are in
`docs/M4.18/M4.18.9F.3/AUTHORIZATION_REQUIRED_OPERATIONS.md`.

### 4.5 Not yet performed

- LXC packaging into LEOS, persistent storage, container start on LEOS,
  BinderFS mount/device creation, container Binder IPC, unprivileged migration,
  seccomp/AppArmor/cgroup2 policy, Android userspace provisioning, graphics
  integration and window lifecycle tests.

---

## 5. M4.18.10 — Minimal Android Userspace & First APK

**Status: BLOCKED** (depends on 9E/9F).

### 5.1 Known state

- AOSP checkout: `aosp-minimal` (~39 repos, ~36 GiB) plus
  `/var/lib/android-source`.
- Previously identified missing dependencies: libcore, ICU, SQLite,
  AIDL-related components, `system/media`, device configuration.
- These are historical findings; not revalidated in this status update.

### 5.2 Not yet performed

- Dependency-closure graph, phased userspace build, Bionic/ART/system_server
  startup, Package Manager/Activity Manager verification, APK inspection,
  installation, launch, window rendering, input, close/reopen, uninstall.

### 5.3 Required authorizations

- Additional AOSP repository downloads (storage preflight first).
- Any large build; any privileged runtime operation.

---

## 6. Test Inventory

### 6.1 M4.18.9E runtime

| Inventory | Discovered | Passed | Failed | Ignored | Blocked |
|-----------|-----------|--------|--------|---------|---------|
| `/init` step markers | 14 | 14 | 0 | 0 | 0 |
| Binder ABI operations | 9 | 9 | 0 | 0 | 0 |

Both VM runs ended with `M4189E_RESULT=PASS`. The authoritative log is
`docs/M4.18/M4.18.9E/logs/serial-run2.log` (SHA-256 `d093527a…`). Run 1 is
retained as history. Informational findings (`/dev/fb0` absent, `Seccomp: 0`,
PCI bridge-window warnings, missing `regulatory.db`) are not counted as passes
and are documented in the 9E reports.

### 6.2 Host Rust suite

Canonical baseline command from M4.18.9C:

```bash
cargo test --lib --workspace --offline
```

| Metric | 9C baseline | Current (2026-12-07) |
|--------|-------------|----------------------|
| Discovered | 149 | **not reached — dependency resolution failed** |
| Passed | 149 | **0 executed** |
| Failed | 0 | **0 executed** |
| Ignored | 0 | **0 executed** |
| Blocked | 0 | **entire suite blocked** |

Current failure (verbatim summary):

```
gdk4-sys@0.11.5 requires rustc 1.92
gtk4@0.11.5 requires rustc 1.92
zbus@6.6.0 requires rustc 1.89
...
Either upgrade rustc or select compatible dependency versions
```

Environment for that 2026-12-07 snapshot (system toolchain, not the
rustup-managed WSL toolchains used in §6.3): `rustc 1.85.1 (4eb161250
2025-03-15)`, `cargo 1.85.1`, no `rustup` on that PATH. The workspace declares
`gtk4 = "0.11"` and `glib = "0.22"`, whose locked versions require rustc 1.92.
The 9C result is therefore **not reproducible on that 1.85.1 toolchain**; it is
retained as history, not presented as the current count. F.3 later used
rustup-installed 1.89.0 for the android workspace and stable 1.100.0 for the
root check (§6.3).

Formatting:

```bash
cargo fmt --all -- --check
```

| Metric | 9C baseline | Current (2026-12-07) |
|--------|-------------|----------------------|
| Exit | 1 | **0** |
| Diff count | 41 | **0** |
| Location | `android/mai-core/src/app_registry.rs` | none |

The 9C formatting defect is resolved in the current tree. The 9C test-total
discrepancy (149 vs 140) is resolved as **149 was the historical count**. The
android workspace was later executed in F.3 with rustc 1.89.0; see §6.3. The
root workspace still has a pinned-toolchain/dependency mismatch (GTK4 0.11
requires rustc 1.92); reconciling it is M4.18.10 work and requires a toolchain
decision.

9D made **no Rust source changes**. Host-side Rust tests do not verify Android
runtime behavior and are not counted as such.

### 6.3 F.3 verification (2026-12-08)

Toolchain: `1.89.0-x86_64-unknown-linux-gnu` for the android workspace;
installed stable `1.100.0` for the root workspace check. Exact commands and
exit codes:

| Command | Workspace | Toolchain | Exit | Result |
|---------|-----------|-----------|------|--------|
| `cargo fmt -p mai-android-platform -- --check` | android | 1.89.0 | 0 | PASS |
| `cargo check -p mai-android-platform` | android | 1.89.0 | 0 | PASS (warnings only) |
| `cargo check -p mai-android-platform --examples` | android | 1.89.0 | 0 | PASS (warnings only) |
| `cargo test -p mai-android-platform --lib binder` | android | 1.89.0 | 0 | **15 passed, 0 failed, 0 ignored** |
| `cargo check --workspace` | android | 1.89.0 | 0 | PASS |
| `cargo test --workspace --exclude mai-security-manager --no-fail-fast` | android | 1.89.0 | 0 | **185 passed, 0 failed, 0 ignored** |
| `cargo fmt --all -- --check` | android | 1.89.0 | 0 | PASS |
| `cargo check --workspace` | root | pinned 1.89.0 | **101** | **FAIL** — locked GTK4 0.11.5 stack requires rustc 1.92 |
| `cargo check --workspace` | root | stable 1.100.0 | 0 | PASS (warnings only) |
| `cargo fmt --all -- --check` | root | stable 1.100.0 | 0 | PASS |

`mai-security-manager` tests remain **BLOCKED** on native `libseccomp` (B1) and
are not counted. The root workspace test suite was not run; it is outside the
F.3 check set and is affected by the same toolchain mismatch. No Binder IPC test
was run against the container; that remains **NOT VERIFIED**.

The android workspace suite passed 185/185 both before and after the doc-only
F.3 edits. A post-restart rerun hit an incremental-compilation artifact
(`failed to garbage collect finalized incremental compilation session
directory`); the final clean rerun used `CARGO_INCREMENTAL=0` and passed
185/185, exit 0. That variable affects build caching only, not test semantics.

---

## 7. Standing Constraints

- No commits or pushes without approval.
- No `git clean`, `git reset --hard`, or destructive cleanup.
- No changes to existing ISOs, kernel artifacts, VMs, WSL registration/VHDX,
  disks/partitions, EFI/GRUB, or Windows boot configuration.
- No host package/service changes without authorization.
- No `/etc/subuid`/`/etc/subgid` edits without authorization.
- No privileged container operations without authorization.
- No large AOSP downloads without storage preflight and authorization.
- Do not use mocks/Noop backends for production success claims.
- Preserve the existing LEOS compositor and keyboard shortcuts; do not use
  WayVNC as a compositor.

---

## 8. Next Action

M4.18.9E and M4.18.9F.1–F.3 are complete in their respective scopes. Further
work requires explicit authorization, in this order:

1. **Phase 2 / kernel integration** — **DONE (PASS, 2026-12-07)**. The LEOS live
   ISO was booted with the repaired kernel in a disposable VM and the desktop
   session was verified; see
   `docs/M4.18/M4.18.9E/PHASE_2_LEOS_ISO_BOOT_RESULTS.md`. The phase-2 output is
   a new file (`builds/iso/Mark-Linux-M4.18.9E-leos-kernel-test.iso`); the
   existing LEOS ISO was not modified.
2. **M4.18.9F.3 decision** — **DONE (design)**. Option A (LXC inside LEOS,
   per-container BinderFS) is selected; the kernel execution model, requirements,
   preflight review and authorization list are documented in
   `docs/M4.18/M4.18.9F.3/`. Container Binder IPC remains **NOT VERIFIED**.
3. **Authorized runtime gates** — A1.0 (architecture decision), A1.1
   (Binder-capable test runtime), A2 (start container), A3 (mount BinderFS/create
   devices), A4 (device access + real IPC). B1–B4 are separate host/security
   approvals; B4c/B4d additionally require a kernel rebuild with BPF and
   AppArmor support.
4. **M4.18.10** — AOSP storage preflight, dependency closure, additional
   downloads/builds, Android userspace provisioning and Rust toolchain
   reconciliation. **Do not start before the Binder deployment architecture and
   the container-level IPC gate are resolved.**

No host package, container, bootloader, disk, VM, ISO or AOSP operation starts
without the corresponding approval. The root workspace check passes with the
installed stable toolchain but fails with the pinned 1.89.0 because locked GTK4
dependencies require rustc 1.92; this is recorded as a toolchain inconsistency,
not as a Binder result. Host-side Rust tests are not Android runtime evidence.

---

## M4.18.9F.3 Independent Review Reconciliation — 2026-12-09

F.3 is **COMPLETE — Reconciled for design/documentation scope**. This status
means the existing dossier now records the independent review and separates
saved evidence from prior-agent observations; it does not mean the runtime is
ready. Binder IPC inside Android LXC remains **NOT VERIFIED**.

- **VERIFIED from saved artifacts:** LEOS 9E config enables Binder/BinderFS;
  the disposable VM serial log records protocol 8, Binder transaction and a
  second IPC namespace. This does not prove Binder inside LXC.
- **REPORTED:** WSL live kernel/procfs, LXC configuration/state, LEOS live-root
  inventory, and container rootfs observations. Their raw outputs are not
  retained in the repository and were not reproduced in this review.
- **Reported test totals:** F.2's 11 Binder / 181 Android workspace tests and
  F.3's 15 / 185 totals, Rust 1.89.0 vs 1.100.0 root outcomes, and the clean
  `CARGO_INCREMENTAL=0` rerun are preserved as prior-session reports. No raw
  Cargo transcripts were found in `docs/M4.18`; no build/test was run during
  reconciliation. `mai-security-manager` remains reported blocked by missing
  native `libseccomp`.
- **Preflight review:** device open creates transient Binder kernel state;
  unreadable `/proc/filesystems` is conflated with absence; `ModuleState::Unknown`
  is unreachable; and no production lifecycle caller was found. See the
  addendum in `M4.18.9F.3/MAI_BINDER_PREFLIGHT_REVIEW.md`.

Option A remains the design recommendation. All deployment/security gates
remain separate and unauthorized; see `M4.18.9F.3/F3_STATUS.md` and
`M4.18.9F.3/AUTHORIZATION_REQUIRED_OPERATIONS.md`.

## M4.18.9F.4 — Evidence & Runtime Readiness Gate (2026-12-09)

**Status: COMPLETE — Evidence/readiness documentation completed; runtime remains unverified.** F.3 remains complete within design/documentation scope; Option A is a proposal, not implementation approval. Binder IPC inside Android LXC remains **NOT VERIFIED**.

- Saved 9E config and disposable-VM serial log independently support Binder/BinderFS, protocol 8, one transaction and a second IPC namespace in that VM only.
- WSL capability, current LXC version/config/state, rootfs inventory, subuid/subgid observation, and historical Cargo outcomes are **REPORTED** where raw outputs are absent. F.4 did not reproduce or rerun them.
- Saved config explicitly disables AppArmor and `CONFIG_BPF_SYSCALL`; `CONFIG_CGROUP_BPF` is absent from the saved config text but is not upgraded to VERIFIED-absent based only on that missing line.
- Runtime acceptance tests T01–T10 are specified, not executed. A1.0–A1.2, A2–A4 and B1–B4 remain **NOT AUTHORIZED**; B4c/B4d are blocked on the saved 9E kernel capabilities.
- Deliverables: `M4.18.9F.4/F4_STATUS.md`, `EVIDENCE_INVENTORY.md`, `BINDER_RUNTIME_PREREQUISITES.md`, `RUNTIME_ACCEPTANCE_TEST_MATRIX.md`, `AUTHORIZATION_GATE.md`, `KERNEL_CAPABILITY_GAP_ANALYSIS.md`, and `NEXT_MILESTONE_RECOMMENDATION.md`.

No infrastructure action, runtime test, build, package operation, WSL/VM/container action, ISO/kernel build, AOSP sync, commit or push was performed in F.4.

## M4.18.9F.5 — Disposable Runtime Authorization Package (2026-12-09)

**Status: COMPLETE — Authorization package prepared; awaiting user approval.** This is planning only. F.3 and F.4 remain complete in their documented scopes; Option A remains proposed. Binder IPC inside Android LXC is **NOT VERIFIED**.

- Primary environment recommendation: a newly defined isolated VMware disposable VM booting a copied LEOS ISO; existing VMware artifacts remain untouched. QEMU/minimal harness is a conditional, unverified fallback.
- A read-only H: volume query on 2026-12-09 observed approximately 75.1 GiB free. One LEOS ISO copy is approximately 2.02 GiB; prior design provisions a 16 GiB sparse VM disk. Android rootfs size, current host RAM/CPU headroom and snapshot/log growth are unresolved; the package sets a proposed 20 GiB reserve and requires a fresh preflight.
- A1.0–A1.2, A2–A4, B1–B4 are all **NOT AUTHORIZED**. The package defines separate scopes, dependencies, risks, rollback and evidence for each.
- Deliverables: `M4.18.9F.5/F5_STATUS.md`, `TEST_ENVIRONMENT_COMPARISON.md`, `RESOURCE_PREFLIGHT_PLAN.md`, `SECURITY_ISOLATION_DESIGN.md`, `AUTHORIZATION_SEQUENCE.md`, `DISPOSABLE_RUNTIME_RUNBOOK.md`, `ROLLBACK_AND_RECOVERY.md`, `M4.18.10_ENTRY_GATE.md`, and `NEXT_MILESTONE_RECOMMENDATION.md`.

No infrastructure operation, VM/container action, Binder probe, build/test, package or policy change, ISO/kernel build, AOSP sync, commit or push was performed. F.5 does not authorize or start M4.18.10.

## M4.18.9F.6 — Architecture Decision & Approval Package (2026-12-09)

**Status: COMPLETE — decision package prepared; architecture adoption awaits explicit approval.** The recommendation is Option A (LXC inside LEOS, per-container BinderFS), conditional on security/kernel, packaging/persistence and F.8 runtime evidence. It is not adopted by this entry. Binder IPC inside Android LXC remains **NOT VERIFIED**.

- Compared LXC in LEOS, direct Android host integration, dedicated Android VM, and host BinderFS bind-mount. Direct host integration and host BinderFS sharing are not recommended for isolation; a dedicated Android VM is not the proposed product architecture.
- Set saved 6.6.164 LEOS config/log as the investigation baseline only. AppArmor and `CONFIG_BPF_SYSCALL` are explicitly disabled; `CONFIG_CGROUP_BPF` absence remains reported/unresolved. No running target was queried.
- Specified BinderFS namespace lifecycle, unprivileged container/security requirements, minimum Android userspace, and fail-closed MAI contracts.
- Reviewed current MAI source: Binder preflight has no confirmed production caller; lifecycle state/driver, APK metadata and pause/resume gaps are recorded for later bounded implementation/review.
- Deliverables: `M4.18.9F.6/F6_STATUS.md`, `ARCHITECTURE_DECISION.md`, `KERNEL_BASELINE_DECISION.md`, `BINDER_NAMESPACE_DESIGN.md`, `CONTAINER_SECURITY_REQUIREMENTS.md`, `MAI_RUNTIME_CONTRACTS.md`, `OPEN_DECISIONS.md`.

**A1.0, A1.1, A1.2, A2–A4 and B1–B4 remain NOT AUTHORIZED.** F.7 runtime preparation and F.8 Binder verification have not started. No source implementation, tests, VM/container/WSL action, package/policy change, build, AOSP sync, ISO/kernel operation, commit or push was performed in F.6.

## M4.18.9F.6 Revision — MAI Lifecycle, APK Pipeline & Graphics (2026-12-09)

**Status: COMPLETE — documentation revision only.** Revision baseline verified: branch `main`, HEAD `9718e29918c74126348dea7b0d939dce3a088e07`. HEAD is unchanged. The tree was already heavily modified with untracked files; none were cleaned, reset, staged or overwritten. Only F.6 documentation and this tracker entry were changed in this revision. No source/API, build/test, runtime, VM/WSL/LXC/BinderFS, package/policy, disk/EFI, ISO/kernel, AOSP, commit or push action was performed.

- **Lifecycle — source-reviewed, runtime not verified:** `mai-core` Start can become Running without a driver, errors can leave transitional states, Android launch accepts shell success without requiring a stable process identity, and pause/resume only update local state. Contracts require readiness fail-closed, confirmed process/service outcomes, recoverable errors and explicit unsupported states.
- **APK — partial implementation; install not runtime verified:** inspector walks classic ZIP metadata for ABI entries and attempts package extraction, but discards package identity and does not extract version/version code, SDK levels or requested permissions. Validation can accept an incomplete central-directory walk. Installer incorrectly feeds full ZIP bytes to the AXML package parser, can synthesize `unknown.<uuid>`, publishes placeholder metadata and `installed=true` without checking the package-list command result/identity. Split sets are unsupported; failed-install cleanup and post-uninstall absence confirmation are gaps.
- **Graphics — source plumbing exists; end-to-end rendering not verified:** receiver/SCM_RIGHTS, DMA-BUF service/import and runtime presentation API exist, and the runtime reserves and destroys graphics surface IDs. No production listener startup or Android producer was found in searched Rust paths. The window manager creates internal records and leaves Hyprland surface-to-window matching as a placeholder. No real Android GUI render was tested.
- `M4.18.9F.6/MAI_RUNTIME_CONTRACTS.md` now contains source evidence classifications and future acceptance criteria for lifecycle, package install/registry correctness, and real Android app frame presentation/window lifecycle. `F6_STATUS.md` and `OPEN_DECISIONS.md` summarize the revision and retain unresolved choices.
- **A1.0 is NOT APPROVED.** F.7, F.8 and M4.18.10 were not started. Existing approvals remain separate and unauthorized.

## M4.18.9F.7 — MAI Lifecycle, APK Pipeline & Android Graphics Remediation (2026-12-09)

**Status: PARTIAL.** Source remediation and regression cases were added, but focused Cargo tests did not reach compilation, Package Manager command paths have no injectable fake backend, and end-to-end Android graphics is unavailable without a producer and authorized runtime. Do not mark F.7 or its subsystems fully complete.

- Lifecycle rejects missing drivers and forged `SetState`, makes authoritative `AppHandle` state private, requires positive process IDs, confirms `am start -W` plus Android `pidof`, uses bounded commands with child kill-on-drop, and represents unsupported pause/resume explicitly. Cancellation detaches the state-finalizing operation; the caller receives no result if its wait is canceled and must read state/events. Confirmed-still-running stop restores the prior Running/Paused state; unknown stop remains Stopping.
- APK inspection now reads the actual `AndroidManifest.xml` ZIP entry with classic ZIP/raw-DEFLATE handling, bounds and CRC checks, and parses package/version/SDK/label/requested permissions. ZIP64/encryption/split APK input and malformed archives are rejected. APK reads are bounded at 512 MiB; manifest data is capped at 16 MiB. Runtime ABI compatibility is queried from the configured container when native libraries exist.
- The installer requires an explicit complete permission-review set for permission-bearing APKs, stages bytes at a unique path, checks SHA-256, verifies Package Manager success and exact package presence, and confirms uninstall absence. `PackageInfo` unknown metadata is optional; requested permissions are labeled separately from granted permissions.
- Graphics source received stricter surface ID/geometry/header and listener-config validation. Existing DMA-BUF receiver/SCM_RIGHTS, bounded queue, peer UID/GID verification, service import and Wayland presentation remain source-level implementations. No production listener owner, Android-side buffer producer/SurfaceFlinger integration, or completed Hyprland surface/window association is demonstrated. No Android frame was rendered in this task.
- PackageInfo API fields changed to `Option` for unknown version/SDK/permissions, with parsed Android-specific metadata represented separately. No production Package Manager-to-AppRegistry/Launcher caller was found. PM query checks package identity, but does not compare installed version/signature/SDK/permissions with the APK. A successful replacement followed by failed verification may leave an updated package installed without an API success result; rollback is not implemented.
- Independent review found and drove fixes for lifecycle cancellation/stop truthfulness, direct state mutation, ZIP counting and bounds, unbounded CLI reads, and staging writer cancellation. Review was source-only.
- Verification environment: direct existing stable toolchain `rustfmt 1.10.0-stable` `--check --edition 2024` passed for the changed Rust files; targeted `git diff --check` passed. `cargo test --offline --locked -p mark-apk-inspector`, `-p mai-package-manager`, and the graphics crate attempt all exited 1 during dependency resolution because locked `ipnet 2.12.3` is absent locally (only 2.12.2 and earlier are cached). No tests executed. No online fetch, WSL launch, VM/container/runtime operation, BinderFS, AOSP, kernel, ISO, or disk operation was performed.
- One Rustup proxy invocation started synchronizing the repository-pinned Rust 1.89 toolchain and began downloading components; it was interrupted immediately before any test/build. No follow-up cleanup or toolchain repair was performed. This is reported as an interrupted toolchain-sync attempt, not a successful upgrade.
- **A1.0 remains NOT APPROVED.** F.7 does not authorize F.8, M4.18.10, LXC/BinderFS or runtime verification.

## M4.18.9F.7 Multi-Agent Handoff Review (2026-12-09)

**Status remains PARTIAL; no source implementation files were changed in this handoff review.** HEAD/branch remain `9718e29918c74126348dea7b0d939dce3a088e07` / `main`; the existing dirty tree remains preserved.

- The implementation owner reviewed Tasks A–D and made no speculative changes. H:-only inspection found the lock pin `ipnet 2.12.3`, the manifest requirement `ipnet = "2"`, prebuilt `ipnet` target artifacts, but no H-local Cargo registry/index/source cache in checked locations. Existing compiled artifacts do not prove offline source resolution. A controlled H:-resident Cargo home populated from an approved trusted source is **PROPOSED only**; no download or Cargo command was run in this handoff.
- Independent audit confirms unresolved PM version/signature verification, update rollback/partial outcome, runtime SDK compatibility, PM→AppRegistry/Launcher wiring, exact activity/task confirmation, and graphics producer/listener/window lifecycle gaps. Lifecycle audit found no further defect in the current state privacy/cancellation/stop handling.
- Selective graphics research documents required AHardwareBuffer export/lifetime, DMA-BUF per-plane metadata and fence semantics, compositor format/modifier negotiation, and xdg-toplevel configure/commit. References and the proposed dependency path are in `M4.18.9F.7/F7_STATUS.md`; no producer architecture or runtime PASS is claimed.
- Current subsystem statuses: Lifecycle **PARTIAL**; APK Inspector **PARTIAL**; Package Manager **PARTIAL/BLOCKED**; Registry **BLOCKED**; Graphics **BLOCKED**; Cargo recovery **BLOCKED**; regression tests **NOT RUN**.
- **A1.0 remains NOT APPROVED.** The only C:-path read was the handoff attachment explicitly supplied by the user. No project, toolchain, Cargo-cache or runtime files on C: were accessed or changed. No Cargo/Rustup invocation, dependency download, VM/WSL/LXC/BinderFS/runtime operation, AOSP/kernel/ISO/disk action, commit, or push occurred during this handoff review.



## M4.18.9F.8 — Dependency Recovery, Integration Closure & Graphics Feasibility (2026-12-09)

**Status: PARTIAL.** Source fixes for duplicate registration and known APK minSdk preflight were independently reviewed; tests were not run. Cargo offline recovery remains blocked. Graphics is source-researched only; no app frame/window was runtime-verified. A1.0 remains **NOT APPROVED**.

- Cargo lock pins `ipnet 2.12.3`; checked H: locations lack the matching registry source/index. Existing Android target artifacts do not prove offline resolution. No Cargo/Rustup command or download occurred in F.8. Any artifact provisioning requires prior approval and must reside on H:.
- Atomic check-and-insert now prevents duplicate app registration from replacing the winning handle in both lifecycle managers. Concurrent regression tests were authored, not run. Known APK `minSdk` is compared to a timed runtime SDK query; unknown minSdk remains unknown. Only parser tests were added for SDK parsing, not an install-path fake backend test.
- Independent audit found no regression in these patches. Remaining gaps include signature/version verification, rollback or partial-update result after install/query failure, production PM-to-AppRegistry/Launcher wiring, and registry-aware uninstall.
- Graphics source includes host FD listener/import and Android-owned/ImageReader buffer source components, but no app-connected renderer, full multi-plane metadata, fence/reuse feedback, or xdg-toplevel lifecycle. No real frame or Hyprland window was verified. Detailed evidence and references: `M4.18.9F.8/F8_STATUS.md`.
- Git HEAD remains `9718e29918c74126348dea7b0d939dce3a088e07` on `main`; existing dirty worktree preserved. No C: project/toolchain/cache/runtime access, Cargo/Rustup invocation, dependency download, build/test/runtime/infrastructure/disk operation, commit, or push occurred. The only C:-path read was the user-supplied F.8 attachment.
## M4.18.9F.9 — PM↔Registry Transactions, Source Defect Closure & Graphics Contract (2026-12-10)

**Status: PARTIAL (Clippy gate failed).** Journaled Package Manager↔Registry transactions, fail-closed high-level PackageManager paths, Registry persistence hardening, APK installer fixes, and a graphics producer/presentation contract were authored. The approved H:-only export of the WSL Rust 1.89.0 toolchain and Cargo cache was executed on 2026-12-10; `cargo check`, `cargo test`, and `cargo fmt --check` PASS (245 tests passed, 0 failed). `cargo clippy -- -D warnings` FAILS on pre-existing workspace lint debt (330 denied items in 9 crates). Signature verification has no backend and fails closed. Graphics remains BLOCKED (no app-connected producer, no fence/multi-plane path, no `xdg_toplevel` lifecycle). A1.0 remains **NOT APPROVED**.

- Source: `android/mai-package-manager/src/transaction.rs` implements install/update/uninstall/verify/reconcile/recover with a durable journal, per-package locks, exact package-manager confirmation, version/downgrade checks, and conservative recovery. `AppRegistry` gained `apk_path` (serde-default), atomic save, commit/restore/mark helpers with save-failure rollback, and duplicate/empty-package guards. The high-level `PackageManager` install/remove/show/verify paths now fail closed instead of fabricating success; dead placeholder helpers were removed.
- Signature policy: `SignatureVerification::Unsupported` is never treated as verified. Default transactions reject it; `TransactionPolicy::allowing_unverified_signatures()` is an explicit, recorded opt-out. No real verifier backend exists, so this capability remains BLOCKED.
- Crash recovery: journals are written before package-manager mutation and removed only after PM and Registry agree. Unknown PM state retains the journal. Both-unknown update version codes restore the last known-good snapshot. `ensure_no_pending_transactions` resolves or blocks a prior journal before a new operation. Cross-package persistence is not atomic and is documented as a limitation.
- Tests: 23 transaction tests, 17 APK-installer tests, and 15 Registry tests were compiled and executed with the H:-resident toolchain; **55/55 passed**. Whole-workspace result: 245 passed, 0 failed, 0 ignored. No test was removed, ignored, or weakened.
- Cargo: the approved `APPROVE H-ONLY EXPORT` operation copied the existing WSL toolchain and Cargo cache to `H:\MarkLinuxRust` (all commands exit 0; sizes and six SHA-256 hashes verified). Offline resolution succeeded with 456/514 locked registry sources present and 58 absent; none of the absent sources was needed for `x86_64-unknown-linux-gnu`, and no `cargo fetch` or download occurred. A user-approved H:-only `libseccomp.so` shim and `TMPDIR=/tmp` were used for test linking/socket tests; `libpulse` linked through its documented fallback.
- Verification fixes: `apk.rs` `usize`/`u16::MAX` compile fix; `permissions.rs` now classifies `READ_MEDIA_*` as dangerous and seeds default-granted policies for the remaining non-dangerous Mark permissions (fixing the failing regression test); `app_lifecycle.rs` received rustfmt-only changes. `Cargo.lock` remained byte-identical (`06BCDC…526E`).
- Graphics: contract and evidence are in `M4.18.9F.9/GRAPHICS_PRODUCER_CONTRACT.md`. The existing agent-owned/ImageReader sources are not app-connected; protocol v1 carries one fd with no fence/damage/multi-plane data; no `xdg_toplevel`/configure code exists. Graphics source was not modified (Antigravity ownership).
- Audit: Pass 1 independent subagent completed (1 Critical, 1 High, 4 Medium, 5 Low; all fixed in source). Pass 2 failed on a provider usage limit and produced no findings; xKCode was unavailable (**NOT RUN**). An internal re-audit fixed unused imports/dead fields, corrected an inaccurate test claim, added three tests, and documented the cross-package persistence limitation. The audit remains PARTIAL; a fresh independent audit must review the compiled state and the permissions change. Details: `M4.18.9F.9/INDEPENDENT_AUDIT.md`.
- Git HEAD remains `9718e29918c74126348dea7b0d939dce3a088e07` on `main`; 185 dirty entries (40 modified tracked, 144 untracked, 1 pre-existing deleted VMX) were preserved. No reset/clean/stash/checkout/commit/push, no C: toolchain access, no dependency/toolchain download, and no WSL/VM/LXC/BinderFS/AOSP/kernel/ISO/disk operation occurred. Detailed evidence: `M4.18.9F.9/F9_STATUS.md`, `VERIFICATION_LOG.md`, `CARGO_INVENTORY.md`, `PM_REGISTRY_TRANSACTION_DESIGN.md`.

*End of implementation status.*

## M4.18.9F.10 - Independent Security Audit & Clippy Triage (2026-12-10)

**Status: PARTIAL (documentation-only audit).** F.10 made no Rust source, manifest, or lock file changes; it produced the nine required reports under `M4.18.9F.10/` and appended this status only. HEAD/branch unchanged: `9718e29918c74126348dea7b0d939dce3a088e07` / `main`; 185 dirty entries (40 modified tracked, 144 untracked, 1 pre-existing deleted VMX) preserved; `git diff --check` exit 0.

- xKCode was present (2.5.2) and authenticated (xKiro), but the headless plan-mode audit failed: provider HTTP 521, no model available. xKCode audit: **NOT RUN (BLOCKED)**. The two supplementary read-only subagent audits also did not run (free usage limit reached). The independent-audit gate therefore remains PARTIAL; internal source-level review results are documented in `M4.18.9F.10/INDEPENDENT_SECURITY_AUDIT.md` but are not counted as independent evidence.
- Targeted tests for the audited crates (`cargo test -p mai-core -p mai-package-manager -p mai-security-manager --locked --offline`) exited 0: 78 passed (34 mai-core, 40 mai-package-manager, 4 mai-security-manager), 0 failed.
- Clippy rerun (`--message-format=json`) exited 101 with 330 findings (lower bound; 3 of 12 crates never linted: mai-graphics-bridge, mai-android-runtime, mai-package-manager), 45 files, 9 crates. Baseline attribution: 310 `LINE_MATCHES_HEAD`, 10 `CHANGED_OR_NEW_LINE`, 10 `NEW_FILE_NOT_IN_HEAD`. Details: `M4.18.9F.10/CLIPPY_TRIAGE.md`.
- Audit findings (internal source-level, not independent): cross-package persistence race can persist a rolled-back transitional registry state (journal cannot recover it); registry mutation APIs without rollback on save failure; low-level `ApkInstaller` public install APIs bypass the signature policy; permission revoke/persistence broken and several invalid permission mappings; no signature verifier backend (BLOCKED); lifecycle gaps (no launch timeout, transition-table disagreement, dual registries).
- F.9 reports were not modified. Details: `M4.18.9F.10/` (F10_STATUS, INDEPENDENT_SECURITY_AUDIT, PERMISSION_POLICY_AUDIT, TRANSACTION_CONCURRENCY_AUDIT, APK_SIGNATURE_DESIGN, CLIPPY_TRIAGE, LIFECYCLE_AUDIT, REMEDIATION_PLAN, VERIFICATION_LOG). F.11 (concurrency/security remediation, clippy cleanup, APK signature verifier, graphics workstream) is proposed in `M4.18.9F.10/REMEDIATION_PLAN.md` and requires explicit user approval before any source change.

## M4.18.9F.11 - Registry Atomicity, Permission Policy, Lifecycle & Clippy Remediation (2026-12-11)

**Status: PARTIAL.** Source remediation for the F.10 findings was implemented. Workspace check PASS; workspace tests PASS (19 test binaries, 246 passed, 0 failed, 0 ignored). Formatting gate FAIL (125 files need reformatting; pre-existing repo-wide debt). Clippy gate FAIL (~152 findings remain). Real APK Signature v2/v3 verifier BLOCKED (no offline dependency path). Independent audit NOT RUN (xKCode HTTP 521); audit gate PARTIAL. All F.11 reports are under `M4.18.9F.11/`.

- Registry atomicity: `save_lock` renamed to `persist_lock`; `save()` split into `save_snapshot()` with fsync (temp file `sync_all`, rename, parent dir `sync_all`); every mutating registry method holds the persist lock across mutation + save; rollback on save failure for previously asymmetric methods. Journal writes are durable (temp file, `sync_all`, rename, parent dir `sync_all`).
- APK bypass closure: low-level `ApkInstaller` install/update entry points demoted to `pub(crate)`; only the journaled transaction path is public.
- Permissions: mappings corrected (NotificationAccess/BluetoothAccess/UsbAccess/VpnAccess -> MAI capability names); `initialize()` seeds explicit policy for every permission; least-privilege defaults (only NetworkAccess and AudioPlayback default-granted); revoke records an explicit deny; unknown permission strings fail closed (`PolicyViolation`).
- Permission persistence: `PermissionManager::save()`/`load()` with atomic durable replacement; mutations persist and roll back on save failure; load wired into `initialize()`.
- Capability isolation: `get_app_capabilities` no implicit capability set; `get_filter_for_app` and `get_sandbox_info` resolve per `app_id`.
- Lifecycle: `AppState::can_transition_to` unified with `valid_next_states` (transition superset preserved: `Resuming -> Paused`, `Crashed -> {Stopped, Starting, Stopping, Running}`); dropped `subscribe` future in `window_manager.rs` is now awaited.
- Clippy: `cargo fix` and repeated `cargo clippy --fix` removed machine-applicable findings; ~152 findings remain (dead code, unused variables in stubs, `ptr_arg`, `arc_with_non_send_sync`, `await_holding_lock`, `field_reassign_with_default`, type complexity, deprecated `base64::encode`).
- Tests: 246 passed, 0 failed (19 test binaries), including the new permission persistence regression test.
- Remaining: real APK signature verifier BLOCKED; clippy and fmt gates FAIL; independent audit PARTIAL; A1 concurrency tests and lifecycle launch-timeout tests not added.
- Git HEAD remains `9718e29918c74126348dea7b0d939dce3a088e07` on `main`; dirty worktree preserved. Details: `M4.18.9F.11/` (F11_STATUS, IMPLEMENTATION_REPORT, REGISTRY_ATOMICITY_REPORT, APK_SIGNATURE_VERIFICATION_REPORT, PERMISSION_SECURITY_REPORT, LIFECYCLE_REMEDIATION_REPORT, CLIPPY_REMEDIATION_REPORT, INDEPENDENT_AUDIT, VERIFICATION_LOG, REMAINING_BLOCKERS).

## M4.18.9F.12 - Registry/Permission/Lifecycle Closure & Clippy Correctness (2026-12-11)

**Status: PARTIAL.** F.12 fixed the remaining F.10/F.11 source defects (Registry C-1/H-1, permission persistence H-3, lifecycle timeout/panic, APK policy bypass H-2), and remediation of the supplementary audit findings F-1..F-5, added 25 deterministic library tests plus 5 doctests, and ran full offline verification. Check PASS; tests PASS (19 binaries, 271 passed, 0 failed, 0 ignored); doctests PASS (5/5). Android-workspace formatting FAIL on 17 pre-existing files outside F.12 (none F.12-touched; root workspace fmt PASS); Clippy exits 0 with 7 deferred lints, while `-D warnings` exits 101 on pre-existing dead-code debt. Real APK Signature v2/v3 verifier remains BLOCKED (fail-closed). xKCode NOT RUN (provider HTTP 521); Antigravity NOT RUN (CLI absent). No Android runtime capability is claimed COMPLETE. The read-only supplementary audit initially FAILed; F-1..F-5 were fixed, F-6..F-9 remain documented residuals.

- Registry: handles for the same canonical registry directory now share one process-wide `RegistryShared` (apps map + persist lock); every persistent mutation holds the lock across mutation + save and rolls back on failure. 9 regression tests include the original C-1 cross-handle scenario; a negative control (disabling shared-state reuse) produced 3 deterministic failures, proving the tests catch the defect. Cross-process concurrency is not claimed.
- Permissions: per-instance async persist lock across mutation + save with rollback; corrupt files fail closed; `Permission::from_name` resolves short aliases and exact canonical `android_name()` values and rejects unknown/unmodeled names (`PolicyViolation`). Alias and canonical names now resolve to the same variant (`fine_location`->Location, `record_audio`->Microphone, `contacts`->ReadContacts); load/initialize hold the persist lock. 10 new tests (15 total in the crate).
- Lifecycle: 30 s launch timeout; `Running` requires a confirmed positive PID; panicked launch/resume tasks return `ResourceUnavailable` and fall back to `Crashed`/`Paused`; Stop after failed launch reaches `Stopped`, including when the driver reports `AppNotFound`. 6 new tests, including paused-time timeout coverage with no sleeps.
- APK boundary: low-level `ApkInstaller` install/update entry points remain `pub(crate)`; mutating `PackageBackend` methods require a crate-minted `TransactionAuthorization` token; doctests (4 compile-fail + 1 ordinary) lock the boundary. Signature policy fails closed; no fake `Verified`.
- Clippy: 161 -> 132 warning lines; 29 -> 7 Clippy-lint instances (22 fixed, no blanket `#[allow]`, no unsafe `Send/Sync`). Remaining: 6 `arc_with_non_send_sync` and 1 `large_enum_variant`, both DEFERRED with rationale.
- Formatting: `rustfmt` applied only to the 16 F.12-touched files; none appears in the Android fmt diff (17 pre-existing files / 45 diff entries remain).
- Git HEAD remains `9718e29918c74126348dea7b0d939dce3a088e07` on `main`; 226 dirty entries (81 modified, 144 untracked, 1 deleted) preserved; `git diff --check` exit 0. No reset/clean/stash/checkout/commit/push, no C: toolchain/cache access, no download/`cargo fetch`, no WSL/VM/LXC/BinderFS/AOSP/kernel/ISO/disk operation.
- Runtime statuses remain separate and NOT RUNTIME VERIFIED: Binder IPC, ART, SurfaceFlinger/Wayland, and real install/launch/uninstall. Details: `M4.18.9F.12/` (F12_STATUS, IMPLEMENTATION_REPORT, REGISTRY_ATOMICITY_REPORT, PERMISSION_SECURITY_REPORT, LIFECYCLE_REMEDIATION_REPORT, APK_SIGNATURE_VERIFICATION_REPORT, CLIPPY_REMEDIATION_REPORT, INDEPENDENT_AUDIT, VERIFICATION_LOG, REMAINING_BLOCKERS).


## M4.18.9F.13 - Residual Security Closure, Authorization Audit, Cross-Process Registry & Verification (2026-12-12)

**Status: PARTIAL.** F.13 closed the residual source-level findings F-6..F-9 and the authorization boundary, with the real APK signature verifier, all Android runtime capabilities, and the mandated independent audits remaining BLOCKED/NOT RUN. All required reports are under `M4.18.9F.13/`.

- Residual findings F-6..F-9 dispositions: F-6 (cancellation/persistence) CLOSED; F-7 (persistence error semantics) CLOSED; F-8 (lifecycle crash/timeout/resume) CLOSED; F-9 (signature trust boundary) TRUST BOUNDARY CLOSED, REAL VERIFIER BLOCKED. M-2/M-3 (unknown version codes) CLOSED.
- Authorization boundary audit: PASS (source). Public API inventory in `M4.18.9F.13/AUTHORIZATION_BOUNDARY_AUDIT.md`; `ApkInstaller` install/update/remove are `pub(crate)`; `remove_package` is reachable only via the token-gated `PackageBackend::uninstall`; `TransactionAuthorization` is bound to operation/package/digest/transaction id with private fields and `pub(crate)` constructor; 7 compile-fail doctests lock the boundary.
- Cancellation and error semantics: commit point is the atomic rename; rollback guards restore memory on cancellation/failure before commit; post-commit parent-sync failure is a distinct typed error; journals are published before any package-manager mutation and deleted only after a defined recovery outcome; `.json.tmp` files are ignored.
- Lifecycle: no `Running` without a positive confirmed PID; Resume checks PID presence before and after the driver call; launch timeout runs bounded cleanup then `Crashed`; panic recovery is scoped to unwinding dev/test builds (release uses `panic = "abort"`).
- Signature trust: `VerifiedSignature` sealed (private field, no public constructor), `SignatureVerification::Verified` cannot be deserialized or forged; default policy fails closed on unverified APKs; downgrade/unknown-version checks fail closed; real v2/v3 verifier and signer continuity BLOCKED.
- Cross-process Registry: OS advisory file lock (`std::fs::File::lock`) plus reload-before-write under the lock; real two-process test `registry_cross_process_writes_merge` passed. Package transaction journal coordination remains one coordinator per journal directory (documented); permission persistence has no cross-process lock (documented).
- Verification (exact exits; logs in `android/target/f13-logs/`, summary in `summary-final.txt`): check exit 0; test exit 0 (304 passed, 0 failed, 1 ignored, 20 test binaries); doctest exit 0 (8 doctests: 1 normal + 7 compile-fail); fmt exit 1 (17 pre-existing files need reformatting; none F.13-touched); clippy exit 0 (133 warning lines); clippy `-D warnings` exit 101 (73 error lines); git diff --check exit 0.
- Verification environment note: the specified H: target dir (`android/target/f13-verify`) hung in an uninterruptible 9p RPC during the wayland-protocols build script; the compile/test gates used the ext4 target `/var/tmp/f13-verify` as a documented fallback. Logs remain under `android/target/f13-logs/`.
- Independent audit: xKCode NOT RUN (provider HTTP 403 `permission_denied`, premium model requires paid plan); Antigravity NOT RUN (CLI absent); supplementary subagent NOT RUN (free usage limit). Internal acceptance review completed (not independent).
- A1.0 decision: source/architecture handoff READY_WITH_BLOCKERS; A1.0 runtime execution NOT_READY. See `M4.18.9F.13/A1.0_READINESS_DECISION.md`. Android Runtime is NOT COMPLETE.
- Git HEAD remains `9718e29918c74126348dea7b0d939dce3a088e07` on `main`; 226 dirty entries (81 modified, 144 untracked, 1 deleted) preserved; no reset/clean/stash/checkout/commit/push, no C: toolchain/cache access, no download/`cargo fetch`, no WSL/VM/LXC/BinderFS/AOSP/kernel/ISO/disk operation.
- F.12 reports and earlier milestone documents were not modified.
