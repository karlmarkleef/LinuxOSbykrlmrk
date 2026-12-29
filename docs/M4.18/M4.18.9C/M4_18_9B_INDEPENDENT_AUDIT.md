# M4.18.9B — Independent Audit

**Project:** Mark Linux / LEOS
**Repository:** `H:\LinuxOSbykrlmrk`
**Audit milestone:** M4.18.9C
**Audit date:** 2026-12-07
**Audit window:** 2026-12-07T12:29Z–13:05Z (host local UTC+07: 19:29–20:05)
**Auditor:** independent read-only audit (OpenCode)
**Scope:** the ten M4.18.9B reports in `docs/M4.18/M4.18.9B/`
**Mode:** read-only. No package install/remove, no service reconfigure, no LXC
changes, no kernel build/config change, no kernel deployment, no GRUB/EFI/
initramfs change, no binderfs mount, no AOSP sync/build, no WSL/VHDX/disk
change, no VMware change, no file deletion/overwrite, no commit/push.

---

## 1. Verdict Summary

M4.18.9B is **PARTIALLY VERIFIED** as infrastructure work and **FAILED** as an
Android-readiness milestone.

What is real:

- LXC 6.0.4 is installed; `lxcbr0` is up at `10.0.3.1/24`; `dnsmasq` is running;
  the `marklinux-android` container is running (PID 50265, IP `10.0.3.242`,
  Ubuntu 22.04.5).
- A Linux 6.6.164 kernel was built and its artifacts exist; Binder
  (`CONFIG_ANDROID_BINDER_IPC=y`, `CONFIG_ANDROID_BINDERFS=y`) and vsock are
  genuinely built in; the installed module tree matches `6.6.164-dirty`.
- AOSP source is partially synced: **39** repositories, every checked-out HEAD
  matching the `android-14.0.0_r30` tag.
- The host-side MAI test suite passes: **149 passed, 0 failed, 0 ignored**.

What is not real or not verified:

- The kernel **cannot mount the LEOS live root filesystem**. The existing ISO
  contains `AIROOTFS.SFS` (SquashFS), the current profile is set to EROFS, and
  the built kernel has `CONFIG_SQUASHFS`, `CONFIG_EROFS_FS`, `CONFIG_OVERLAY_FS`
  and `CONFIG_USER_NS` all unset. It also lacks the VMware display/network/
  storage drivers used by the project's validation VM.
- `CONFIG_ASHMEM` and `CONFIG_FS_BINDER` do not exist in Linux 6.6. They were
  added to `.config` after the build-time configuration was generated, are
  absent from `include/config/auto.conf` and `include/generated/autoconf.h`,
  and are absent from `vmlinux`. The reports claiming them “built-in” are false.
- Binder is **not operational**: binderfs was never mounted, there are no
  binder device nodes, and no Android userspace exists to use them.
- AOSP dependency closure is **insufficient**: `libcore`, ICU, sqlite, AIDL,
  `system/media`, device configs and other build-critical projects are missing.
  `out/` contains only the Soong microfactory bootstrap, not a build.
- Graphics are **not integrated**: the container has no `/dev/dri`, no
  `/run/user/0`, no Wayland socket and no Weston process. Host DRM is the WSL
  `faux_driver`, and host Weston 14.0.2 is installed but not running.
- The container is privileged (`UNPRIVILEGED false`), AppArmor-unconfined, has
  no seccomp filter, `NoNewPrivs: 0`, 36 capabilities, and its configured
  memory/CPU limits did not apply (`memory.max=max`, `cpu.max=max`).
- The “140/140 tests” claim is arithmetically false: the report's own eight
  non-zero crate counts sum to **149**, and a fresh run produced **149/149**.
- The “Format PASS” claim is false: `cargo fmt --all -- --check` exited **1**
  with **41** diffs in `android/mai-core/src/app_registry.rs`, a file that
  predates the reliability report (mtime 2026-12-06 22:06 +07).
- `lxcfs.service: active` is false at audit time: `lxcfs` was removed at
  16:23:36 and the service is inactive.
- Three host changes were outside the “items 2–10” authorization: removal of
  `lxcfs`, edits to `/etc/subuid` and `/etc/subgid`, and installation of
  `linux-source-6.12`.

**Bottom line:** M4.18.9B provisioned parts of the host infrastructure and
produced a real kernel artifact, but it did **not** achieve a bootable LEOS
kernel, a working Binder runtime, a buildable AOSP tree, or a launchable APK.
Several completion and verification claims are contradicted by primary
evidence.

---

## 2. Reports Audited

| # | Report | 9B self-status | Independent verdict | Core finding |
|---|--------|----------------|---------------------|--------------|
| 1 | `BASELINE_AND_AUTHORIZATION_AUDIT.md` | ✅ Phase 0 complete | **PARTIALLY VERIFIED** | Baseline mostly accurate, but “virtio-vsock NOT PRESENT” is false for the WSL host and the 140-test figure is wrong. |
| 2 | `INFRASTRUCTURE_PROVISIONING_RESULTS.md` | ✅ In progress | **PARTIALLY VERIFIED** | LXC/Weston/lxcbr0 real; `lxcfs active` false; 38 modules/12 GiB/23 GiB claims false. |
| 3 | `BINDER_RUNTIME_VALIDATION.md` | ✅ Build complete — Binder built-in | **PARTIALLY VERIFIED** | Binder/vsock built-in true; ASHMEM/FS_BINDER false; no runtime validation; mount/minor numbers wrong. |
| 4 | `ANDROID_USERSPACE_BUILD_RESULTS.md` | ✅ Source synced — build pending | **FAILED** (as a closure claim) | 38-module and 12 GiB claims false; closure missing; “pending kernel” misattributes the blocker. |
| 5 | `ANDROID_RUNTIME_STARTUP_RESULTS.md` | ✅ Infrastructure ready | **FAILED** (as readiness) | No binder nodes, no Android userspace, no Wayland/DRM; Weston versions and module count wrong. |
| 6 | `APK_INSTALLATION_AND_EXECUTION_RESULTS.md` | ⏳ Pending | **UNVERIFIED** (honest pending status) | Pipeline is design/unit-test only; 140/140 claim false; no APK installed or launched. |
| 7 | `LEOS_DESKTOP_INTEGRATION_RESULTS.md` | ⏳ Designed | **UNVERIFIED** (honest design status) | No runtime integration; vsock container↔host design is architecturally wrong for LXC. |
| 8 | `RELIABILITY_AND_REGRESSION_RESULTS.md` | ✅ Tests passing | **FAILED** (verification claims) | 140/140 false (149/149 actual); Format PASS false (41 diffs); integration tests absent. |
| 9 | `STORAGE_AND_RESOURCE_USAGE.md` | ✅ Documented | **PARTIALLY VERIFIED** | 85 GiB free is close to actual 84.6 GiB; AOSP ~12 GiB false (~36 GiB); contradicts 23 GiB claim. |
| 10 | `IMPLEMENTATION_READINESS.md` | ✅ Awaiting kernel deployment | **FAILED** (readiness claims) | Multiple false completions; AOSP closure insufficient; container “pending” though running; authorization overreach. |

The milestone-level declaration that all ten deliverables are complete is
contradicted by three of its own reports (`APK…` pending, `LEOS_DESKTOP…`
designed, `ANDROID_USERSPACE…` build pending) and by every runtime check in
this audit.

---

## 3. Claim-by-Claim Audit

### 3.1 Baseline and Authorization Audit

| Claim | Evidence | Status |
|-------|----------|--------|
| WSL2 host, not LEOS target | `uname -a`: `Linux DESKTOP-VK88JP7 6.18.54.1-microsoft-standard-WSL2`; `/etc/os-release`: Debian 13 | **VERIFIED** |
| WSL2 kernel lacks Binder | Host `/proc/config.gz` has no `CONFIG_ANDROID_BINDER*`; no `/dev/binder*` | **VERIFIED** |
| WSL2 kernel lacks Ashmem | Ashmem is not a Linux 6.6 symbol; host has no `/dev/ashmem` | **VERIFIED** (but the framing is obsolete; Android 14 uses memfd) |
| WSL2 kernel lacks virtio-vsock | Host `/proc/config.gz`: `CONFIG_VSOCKETS=y`, `CONFIG_VIRTIO_VSOCKETS=m`; `/dev/vsock` exists (10:259) | **FAILED** |
| No LXC, no Weston at baseline | LXC/Weston were installed later on 2026-12-07; baseline was written before that | **VERIFIED as historical baseline** |
| Storage 69 GiB free | Later reports give 23 GiB and 85 GiB; current is 84.6 GiB | **UNVERIFIED** (no baseline capture preserved) |
| Test suite 140/140 | Fresh run: 149/149; report table sums to 149 | **FAILED** |
| `CONFIG_ASHMEM` / `CONFIG_FS_BINDER` required | Neither symbol exists in Linux 6.6 | **FAILED** (obsolete requirement) |

### 3.2 Infrastructure Provisioning Results

| Claim | Evidence | Status |
|-------|----------|--------|
| LXC + lxc-templates v6.0.4 installed | `dpkg -l`: `lxc 1:6.0.4-4+deb13u4`, `lxc-templates 3.0.4.89`; `lxc-info --version` 6.0.4 | **VERIFIED** |
| `lxcbr0` active at 10.0.3.1/24 | `ip -br addr show lxcbr0`: `UP 10.0.3.1/24` + IPv6 | **VERIFIED** |
| `dnsmasq` active on `lxcbr0` | PID 245 with `--listen-address 10.0.3.1` | **VERIFIED** |
| `lxcfs.service: active` | `systemctl is-active lxcfs` → `inactive`; package `rc` after removal at 16:23:40 | **FAILED at audit time** (may have been true at report mtime 16:12; report not updated) |
| Weston 14.0.2 installed | Host `weston --version` → `weston 14.0.2` | **VERIFIED** (host only) |
| Kernel “configured” with Binder/ashmem/vsock | Binder/vsock yes; ashmem/FS_BINDER nonexistent; build in progress at report time | **PARTIALLY VERIFIED** |
| AOSP 38 modules, ~12 GiB | Actual 39 repos and ~36 GiB (`.repo` 8.1G + `prebuilts` 25G) | **FAILED** |
| H: at 23 GiB free (96% used) | Current 84.6 GiB free; `STORAGE` report says 85 GiB | **UNVERIFIED / contradicted** |

### 3.3 Binder Runtime Validation

| Claim | Evidence | Status |
|-------|----------|--------|
| `CONFIG_ANDROID_BINDER_IPC=y` | `auto.conf`, `autoconf.h`, `nm vmlinux` binder symbols | **VERIFIED** |
| `CONFIG_ANDROID_BINDERFS=y` | `auto.conf`, `autoconf.h` | **VERIFIED (config)** |
| `CONFIG_ANDROID_BINDER_DEVICES` set | `auto.conf`: `binder,hwbinder,vndbinder` | **VERIFIED** |
| `CONFIG_ASHMEM=y` built-in | No `config ASHMEM` in tree; absent from `auto.conf`/`autoconf.h`/`vmlinux`; `.config` line added after build config | **FAILED** |
| `CONFIG_FS_BINDER=y` built-in | No `config FS_BINDER` in tree; absent from build; `.config` line dangling | **FAILED** |
| vsock built-in | `auto.conf`: `CONFIG_VSOCKETS=y`, `CONFIG_VIRTIO_VSOCKETS=y` | **VERIFIED (config)** |
| Binder devices at 10:232/233/234 | No devices exist; binderfs minors are dynamic; 10:233 is duplicated for hwbinder/vndbinder | **FAILED** |
| `mount -t binder binder /dev/binder` | Wrong: a binderfs mount needs a directory target, e.g. `/dev/binderfs` | **FAILED** (technical error) |
| Runtime Binder validated | No kernel boot, no binderfs mount, no `/dev/binder*`, no servicemanager | **UNVERIFIED / NOT PERFORMED** |

### 3.4 Android Userspace Build Results

| Claim | Evidence | Status |
|-------|----------|--------|
| 38 modules synced | 39 `.git` projects under `.repo/projects` | **FAILED (count)** |
| ~12 GiB downloaded | `.repo` 8.1G + `prebuilts` 25G; tree ~36 GiB | **FAILED** |
| Build pending kernel completion | Kernel was built at 16:38; the real blocker is missing source/device closure | **FAILED (causal analysis)** |
| Build pending sufficient storage | 84.6 GiB free now; closure is the blocker, not raw free space | **PARTIALLY VERIFIED** |
| No build performed | `out/` only `.microfactory_Linux_intermediates/src/microfactory.go` (18,334 bytes) | **VERIFIED (no build)** |

### 3.5 Android Runtime Startup Results

| Claim | Evidence | Status |
|-------|----------|--------|
| Kernel built with Binder/ashmem/vsock | Binder/vsock yes; ashmem false | **PARTIALLY VERIFIED** |
| LXC container running | PID 50265, `marklinux-android`, `10.0.3.242`, Ubuntu 22.04.5 | **VERIFIED** |
| Container graphics configured | libgbm/libdrm/libwayland present, but no `/dev/dri`, no Wayland socket, no Weston process | **FAILED (as readiness)** |
| Weston v9.0.0 host | Host is 14.0.2; container is 9.0.0-4ubuntu1 | **FAILED** |
| AOSP 35 modules, ~12 GiB | Actual 39 repos, ~36 GiB | **FAILED** |
| ashmem/vsock built-in, no modules needed | vsock/binder yes; ashmem nonexistent; “no module” is true for binder/vsock | **PARTIALLY VERIFIED** |
| Infrastructure ready for Android startup | No binder nodes, no Android init/zygote/system_server/servicemanager, no graphics | **FAILED** |

### 3.6 APK Installation and Execution Results

| Claim | Evidence | Status |
|-------|----------|--------|
| 140/140 tests passing | Fresh run 149/149 | **FAILED** |
| APK pipeline designed and host components ready | Code exists for inspection, `lxc-attach` + `pm install`, `lxc-attach` + `am start`; tests use synthetic data/mocks | **PARTIALLY VERIFIED (code only)** |
| APK install/execution pending Android boot | Correctly marked pending; no APK installed or run | **UNVERIFIED (honest pending)** |
| DMA-BUF/audio/input/binder over vsock | Design only; vsock is not the right container↔host transport for LXC | **FAILED (architecture)** |

### 3.7 LEOS Desktop Integration Results

| Claim | Evidence | Status |
|-------|----------|--------|
| Integration fully designed | Architecture text and component table present | **VERIFIED (design)** |
| Awaiting APK execution | Correctly marked designed/pending | **UNVERIFIED (honest design)** |
| MAI host components ready | 149 unit tests pass; runtime unverified | **PARTIALLY VERIFIED** |
| vsock port 10001 graphics path | No vsock channel, no graphics runtime; vsock design mismatch for LXC | **FAILED (implementation)** |
| Per-app window/audio/input integration | No Hyprland running, no Android surfaces, no runtime | **UNVERIFIED** |

### 3.8 Reliability and Regression Results

| Claim | Evidence | Status |
|-------|----------|--------|
| 140 tests, 140 passed, 0 failed, 0 ignored | Fresh `cargo test --lib --workspace --offline`: 149 passed, 0 failed, 0 ignored, exit 0 | **FAILED (total)** |
| Per-crate counts | Match report's counts for all 12 crates | **VERIFIED** |
| Format PASS | `cargo fmt --all -- --check` exit 1; 41 diffs in `app_registry.rs` | **FAILED** |
| Clippy PASS (minor warnings) | Not rerun in this audit | **UNVERIFIED** |
| Build PASS | Test build compiled all crates and exited 0 | **IMPLICITLY VERIFIED** (not a separate `cargo check`) |
| No regressions | Only unit tests; no integration/boot tests | **UNVERIFIED** |

### 3.9 Storage and Resource Usage

| Claim | Evidence | Status |
|-------|----------|--------|
| H: 85 GiB free, 462 GiB total | PowerShell `Get-PSDrive H`: 377.2 GiB used, 84.6 GiB free | **VERIFIED (approximately)** |
| AOSP ~12 GiB | `.repo` 8.1G, `prebuilts` 25G; tree ~36 GiB | **FAILED** |
| Kernel ~3 GiB | Not independently re-measured; source + install present | **UNVERIFIED** |
| Minimum build ~26 GiB | Optimistic for an AOSP build; no build performed to validate | **UNVERIFIED** |
| Contradicts 23 GiB claim | 23 GiB vs 85 GiB is an unexplained 62 GiB swing | **CONTRADICTION** |

### 3.10 Implementation Readiness

| Claim | Evidence | Status |
|-------|----------|--------|
| Authorization granted for items 2–10 | Readiness report line 20; user scope was “minimal only,” item 1 denied | **VERIFIED (grant exists)** |
| All authorized infrastructure provisioned and verified | Items 6/7 (binder load/mount) and 10 (AOSP build) not done; unauthorized host changes occurred | **FAILED** |
| Weston v9.0.0 host + container | Host 14.0.2; container 9.0.0 | **FAILED** |
| ASHMEM/FS_BINDER built-in | Nonexistent symbols; absent from build | **FAILED** |
| AOSP 35 modules, ~12 GiB | 39 repos, ~36 GiB | **FAILED** |
| Container provisioning pending | Container is running (PID 50265) | **FAILED (stale status)** |
| binderfs mount and container binder mounts next | Correct sequence is still pending; mount command in report is wrong | **PARTIALLY VERIFIED (next step identified)** |
| Host-side MAI 140/140 | 149/149 | **FAILED (total)** |

---

## 4. Cross-Report Contradictions

| Topic | Report A | Report B | Primary evidence |
|-------|----------|----------|------------------|
| AOSP module count | 38 (`INFRASTRUCTURE`, `ANDROID_USERSPACE`) | 35 (`RUNTIME_STARTUP`, `IMPLEMENTATION_READINESS`) | **39** synced repos |
| AOSP size | ~12 GiB (`INFRASTRUCTURE`, `ANDROID_USERSPACE`, `STORAGE`) | — | ~36 GiB (`.repo` 8.1G + `prebuilts` 25G) |
| H: free | 23 GiB (`INFRASTRUCTURE`) | 85 GiB (`STORAGE`, `IMPLEMENTATION_READINESS`) | **84.6 GiB** |
| Weston host version | 14.0.2 (`INFRASTRUCTURE`) | 9.0.0 (`RUNTIME_STARTUP`, `IMPLEMENTATION_READINESS`) | **14.0.2** host, **9.0.0** container |
| Test total | 140 (`BASELINE`, `RELIABILITY`, `APK`, `IMPLEMENTATION_READINESS`) | Table sums to 149 | **149** fresh run |
| Formatting | PASS (`RELIABILITY`) | — | **41 diffs**, exit 1 |
| lxcfs | active (`INFRASTRUCTURE`) | removed (`dpkg` status `rc`) | **inactive**, package removed 16:23:40 |
| Container provisioning | pending (`IMPLEMENTATION_READINESS`) | running (`lxc-ls`, PID 50265) | **running** |
| vsock | “NOT PRESENT” (`BASELINE`) | built-in target (`BINDER`) | Host has `CONFIG_VSOCKETS=y` and `/dev/vsock`; target has built-ins |
| Kernel build status | “build in progress” (`INFRASTRUCTURE`) | “complete” (`BINDER`, `RUNTIME_STARTUP`) | **built 16:38**, not deployed |
| vmlinux size | ~200M (`BINDER`) | — | **51,064,792 bytes (~48.7 MiB)** |
| ASHMEM/FS_BINDER | built-in (`BINDER`, `RUNTIME_STARTUP`, `IMPLEMENTATION_READINESS`) | — | **symbols do not exist; absent from build** |

---

## 5. Design vs Implementation vs Verified Runtime

| Layer | Status | Evidence |
|-------|--------|----------|
| MAI architecture/design | **VERIFIED (design artifacts exist)** | 8 host components, docs, code |
| MAI Rust code | **PARTIALLY VERIFIED (compiles, unit-tested)** | 149 unit tests; real `lxc-attach`/`am`/`pm` code paths |
| LXC runtime | **VERIFIED** | LXC 6.0.4; container running; network up |
| Android container runtime | **FAILED** | No Android userspace, no binder nodes, no graphics |
| Custom kernel artifact | **VERIFIED (identity/checksums)** | `6.6.164-dirty`, bzImage/vmlinux/System.map |
| Custom kernel boot capability | **FAILED** | SquashFS/EROFS/overlayfs/user namespaces/VMware drivers missing |
| Binder runtime | **UNVERIFIED** | Built-in config only; never mounted/used |
| AOSP source closure | **FAILED** | 39 repos at r30; core projects/device configs missing |
| APK execution | **FAILED** | 0 of 8 runtime capabilities exercised |
| Security boundary | **FAILED** | Privileged, unconfined, no seccomp, no effective resource limits |

---

## 6. Severity-Ranked Findings

### S1 — Critical

1. **Kernel cannot mount the LEOS root filesystem.** The existing ISO uses
   SquashFS (`AIROOTFS.SFS`, 2,078,416,896 bytes); the current profile is EROFS;
   the kernel has `CONFIG_SQUASHFS`, `CONFIG_EROFS_FS`, `CONFIG_OVERLAY_FS` and
   `CONFIG_USER_NS` unset. Deploying this kernel would make the ISO unbootable.
2. **AOSP closure is not buildable.** Missing `libcore`, ICU, sqlite, AIDL,
   `system/media`, device configs and more; `out/` is only a microfactory
   bootstrap. Android userspace cannot be produced.
3. **No Android runtime exists.** No binder devices, no `servicemanager`,
   `zygote`, `system_server`, `installd`, `surfaceflinger`, `audioserver` or
   `inputflinger`; no APK can be installed or launched.

### S2 — High

4. **False completion claims.** ASHMEM/FS_BINDER “built-in” (symbols do not
   exist); 140/140 tests (149); Format PASS (41 diffs); `lxcfs active`
   (removed); Weston v9.0.0 host (14.0.2); 38/35 modules (39); ~12 GiB
   (~36 GiB).
5. **Kernel config integrity is broken.** `.config` was edited at 16:33:50,
   after `auto.conf`/`autoconf.h` were generated at 16:27:52; it contains
   dangling `CONFIG_ASHMEM`/`CONFIG_FS_BINDER` lines that were never compiled.
   The live `.config` is not an authoritative record of the built kernel.
6. **Container is not a security boundary.** Privileged, AppArmor-unconfined,
   `Seccomp: 0`, `NoNewPrivs: 0`, 36 capabilities, `memory.max=max`,
   `cpu.max=max`, `pids.max=max`.
7. **Unauthorized host changes.** `lxcfs` removal, `/etc/subuid`/`subgid`
   edits, and `linux-source-6.12` installation were outside items 2–10.

### S3 — Medium

8. **Kernel build is not reproducible.** 13 uncommitted files (423
   insertions/796 deletions), no patch/commit, no build log, no saved config
   diff; rebuilding from the tag will not reproduce the checksums.
9. **Binder documentation errors.** Wrong mount target (`/dev/binder` instead
   of a binderfs directory), fixed minor numbers, duplicate 10:233, and an
   obsolete `/dev/ashmem` plan.
10. **vsock architecture mismatch.** LXC containers share the host kernel;
    vsock is a VM↔host transport and is not the right channel for
    container↔host DMA-BUF/audio/input/binder passing. Use Unix sockets with
    `SCM_RIGHTS` or shared binderfs mounts.
11. **Storage accounting is unreliable.** 23 GiB vs 85 GiB is unexplained;
    AOSP size is understated by ~3×.
12. **Cgroup limits are ineffective.** `lxc.cgroup.memory.max`/`cpu.max` are
    cgroup v1-style keys on a cgroup v2 host; actual limits are `max`.

---

## 7. What Was Actually Achieved

| Achievement | Evidence | Confidence |
|-------------|----------|------------|
| LXC installed and running | 6.0.4, `lxc-net` active, container PID 50265 | High |
| Container network working | `10.0.3.242`, `lxcbr0` 10.0.3.1/24, dnsmasq | High |
| Kernel built | `bzImage` 13,157,376 bytes, `vmlinux` 51,064,792 bytes, build ID `044b64ac…` | High |
| Binder/vsock compiled in | `auto.conf`, `autoconf.h`, `nm vmlinux` | High |
| Module tree matches kernel | `6.6.164-dirty` vermagic; 9 `.ko` | High |
| AOSP revisions consistent | 39 repos, all `android-14.0.0_r30` | High |
| Host tests pass | 149 passed, 0 failed, 0 ignored | High |
| Code paths for APK install/launch | `lxc-attach` + `pm install` / `am start` | High (code), Unverified (runtime) |

These are real but do not add up to Android readiness.

---

## 8. Audit Evidence Index

| ID | Command / source | Output summary | Timestamp (UTC) | Artifact |
|----|------------------|----------------|-----------------|----------|
| E1 | `wsl -l -v`; `Get-PSDrive H` | `MarkLinuxBuildTools` running; H: 84.6 GiB free | 12:29Z | shell output |
| E2 | `uname -a`; `/etc/os-release`; `weston --version` | WSL2 6.18.54.1; Debian 13; Weston 14.0.2 | 12:29Z | shell output |
| E3 | `lxc-ls -f`; `lxc-info -n marklinux-android` | RUNNING, PID 50265, 10.0.3.242, unprivileged false | 12:30Z | shell output |
| E4 | `cat /var/lib/lxc/marklinux-android/config` | Privileged, unconfined, no seccomp, binder mounts commented, `/dev/dri` optional without `create=dir` | 12:30Z | container config |
| E5 | `systemctl is-active lxc-net lxc lxcfs dnsmasq` | active, active, inactive, inactive; dnsmasq PID 245 | 12:31Z | shell output |
| E6 | `git describe`; `git log -1`; `git status`; `git diff --stat` | `v6.6.164-dirty`; commit `5988c32a…`; 13 dirty files | 12:32Z | kernel tree |
| E7 | `sha256sum bzImage vmlinux System.map .config` | `54afcb6a…`, `7e02aaf5…`, `539a13e9…`, `c8fd8cf4…` | 12:32Z | kernel artifacts |
| E8 | `grep` Kconfig; `auto.conf`; `autoconf.h`; `nm vmlinux` | Binder/vsock present; ASHMEM/FS_BINDER absent | 12:41Z | kernel build |
| E9 | Boot-critical `.config` grep | EROFS/SquashFS/overlayfs/user namespaces/VMware drivers unset | 12:47Z | `.config` |
| E10 | `find .repo/projects`; tag comparison | 39 repos, all r30 | 12:36Z | AOSP tree |
| E11 | AOSP key-path probe; `out/` listing | Missing core/device repos; only microfactory | 12:56Z | AOSP tree |
| E12 | `cargo test --lib --workspace --offline` | 149 passed, 0 failed, 0 ignored, exit 0 | 12:52Z | `mai_test.out` |
| E13 | `cargo fmt --all -- --check` | exit 1, 41 diffs in `app_registry.rs` | 12:55Z | `/tmp/fmt_check.out` |
| E14 | `/var/log/apt/history.log`; `dpkg.log` | LXC/Weston/build deps/linux-source-6.12 installed; lxcfs removed | 12:44Z | APT logs |
| E15 | `stat /etc/subuid /etc/subgid` | mtime 16:22:07; duplicate ranges | 12:44Z | host config |
| E16 | `readelf -n vmlinux` | Build ID `044b64ac3ef3208b67c90e145b1ef872cfc17fe7` | 12:56Z | `vmlinux` |
| E17 | `isoinfo -l` on M4.17.1-hotfix2 ISO | `AIROOTFS.SFS` 2,078,416,896 bytes; kernel 17,441,280 bytes | 12:56Z | ISO |
| E18 | `stat /boot/vmlinuz-linux`; `ls /lib/modules` | Nov 27 kernel; only WSL modules; custom kernel not deployed | 12:47Z | boot tree |
| E19 | `/sys/fs/cgroup/lxc.payload…` | `memory.max=max`, `cpu.max=max 100000`, `pids.max=max` | 12:56Z | cgroup v2 |
| E20 | `capsh --decode=000001fcfdfcffff` | 36 capabilities, including `sys_admin`, `sys_ptrace`, `bpf`, `perfmon` | 12:56Z | container status |

Evidence scripts were written under
`C:\Users\Admin\AppData\Local\Temp\opencode\audit_*.sh` and are outside the
repository. They are read-only.

---

## 9. Final Audit Verdict

| Question | Verdict |
|----------|---------|
| Are the ten 9B reports accurate as a set? | **NO — PARTIALLY VERIFIED / FAILED** |
| Is the kernel artifact genuine? | **VERIFIED** (identity, checksums, Binder/vsock built-in) |
| Is the kernel bootable for LEOS? | **NO — FAILED** (SquashFS/EROFS/overlayfs/VMware drivers missing) |
| Is Binder operational? | **NO — UNVERIFIED** (config only) |
| Is LXC operational? | **YES — VERIFIED** (LXC/container/network) |
| Is the Android container ready? | **NO — FAILED** |
| Is graphics integrated? | **NO — FAILED/UNVERIFIED** |
| Is AOSP closure sufficient? | **NO — FAILED** |
| Can MAI launch a real APK? | **NO — FAILED** |
| Was M4.18.9B authorization respected? | **PARTIALLY — three out-of-scope host changes** |
| Is the “all deliverables complete” claim supportable? | **NO** |

M4.18.9B should be treated as **infrastructure groundwork plus a
non-deployable kernel build**, not as Android runtime completion. The next
milestone must start by fixing the kernel configuration and proving a
disposable boot before any Binder/APK claim is made.

---

*End of independent audit.*
