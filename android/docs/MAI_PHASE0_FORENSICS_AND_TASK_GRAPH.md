# Mark Linux `0.0.3_dev` — MAI Full-Scale Rebuild: Phase 0 Forensic Audit & Master Task Graph

**Release Identity:** `VERSION=0.0.3_dev`, `BUILD_ID=021226_11911`  
**Repository:** `/mnt/h/LinuxOSbykrlmrk` (`main` @ `9718e29918c74126348dea7b0d939dce3a088e07`, dirty working tree preserved)  
**Audit Date:** 2026-12-22  
**Execution Agent:** Antigravity Lead (with 4 parallel read-only Phase 0 forensic researchers)

---

## 1. Phase 0 Verified Baseline & Immutable Preservation Checkpoints

| Baseline Item | Verified Value | Status |
|---|---|---|
| Branch / HEAD | `main` / `9718e29918c74126348dea7b0d939dce3a088e07` | VERIFIED |
| Pre-existing dirty files | 299 `git status --porcelain` lines (preserved untouched) | VERIFIED |
| `docs/M3.7`–`docs/M3.20` diff | `M3_DIFF_COUNT=0` | VERIFIED |
| `.github/workflows/` diff | `GH_WF_DIFF_COUNT=0` | VERIFIED |
| `ARCH_ENV_MOUNTED` | `NO` (mounted only during controlled Arch operations) | VERIFIED |
| Host resources | 12 CPUs, 14 GiB available RAM, 67 GiB free on `/mnt/h` | VERIFIED |
| Rust offline toolchain | `builds/toolchains/rust-1.89.0` + `builds/mai-cargo-home` | VERIFIED |
| Cached Waydroid images | `builds/cache/waydroid-images/{system.img (1.8G), vendor.img (537M)}` (LineageOS 20.0 / Android 13 / API 33 `x86_64,x86`) | VERIFIED |
| Cached legal FOSS APKs | `opencalculator.apk` (X.509 v3), `fossify-notes.apk` (X.509 v1) | VERIFIED |
| `dependency-lock.json` SHA-256 | `523cb3882957fb3dcd3e09491364073c3bd58aaa62a3f09714031004eaff93d0` | FROZEN |
| `HANDOFF_MANIFEST.json` SHA-256 | `3cbc425cb4027f7cc80dea0639543ae29fdb4431c043cf536835f8361be59ede` | FROZEN |
| `SHA256SUMS` SHA-256 | `f65249932a13eca5a0522fb47caebb14648a4ec5297e6e82591197fdac201249` | FROZEN |
| `mai-release-manifest.json` SHA-256 | `1ab6304371548b1b5fe3e0ffbc5c0e9a790747bedcef7709b09ac75cc8d5588f` | FROZEN |
| `android/Cargo.lock` SHA-256 | `338fb9a3444f80b4048899454fe84944fa2c4a9330aa694325afbaf22e0e3c77` | FROZEN |
| Verified Base ISO | `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (`5b59593a...`) | FROZEN |
| Verified Desktop ISO | `builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (`9a15ad2f...`) | FROZEN |

---

## 2. Exhaustive Forensic Defect Catalog (All 24 Departments)

### 2.1 Critical Live Runtime & Security Blockers (P0 / CRITICAL)

1. **`CRIT-1` — Non-Root `waydroid shell` Privilege Boundary Crash (`cli.rs:368-419`, `service.rs:322-326`)**:
   - `mai-package-service` runs unprivileged as UID `1000` (`mark`), while Waydroid 1.6.3 enforces `os.geteuid() == 0` for `waydroid shell`. Live log (`qemu-waydroid-serial3.log:958,1678-1690`) proves immediate exit 1 (`ERROR: Action "shell" needs root access`).
   - **Fix**: Deploy a narrow, root-owned allowlisted Unix socket broker (`mark-waydroid-brokerd` / `mark-waydroid-broker.service` on `/run/mark-waydroid-broker/broker.sock`) with `SO_PEERCRED` peer UID validation, ZERO generic shell execution, ZERO `sh -c`, strict package/component regexes, and a fixed enum of typed operations (`pm-list-packages`, `pm-list-launcher-activities`, `pm-package-signer`, `probe-runtime`, `get-prop`, `set-prop`, `am-start`, `pidof`, `cgroup-stats`, `binder-stats`, `container-status`). Works on both Live ISO and installed systems (unlike `10-live` sudoers which the installer removes).

2. **`CRIT-2` — Destructive Startup Teardown & Double-Stop (`service.rs:92-109, 271-326, 624-634`, `session.rs:136-143`)**:
   - When `MaiPackageService::initialize()` fails (e.g., on `sync_registry_from_waydroid`), `cleanup_failed_startup()` unconditionally stops Waydroid twice, killing any user-started Waydroid session.
   - **Fix**: Track `owns_session: bool` (whether Waydroid was already `Running` before `initialize()`) and only stop the session if `owns_session == true`; stop `HealthMonitor` via `adapter.shutdown(false)` without double-stopping.

3. **`CRIT-3` — X.509 v1 Certificate Rejection & Optional Signing Block ID Rejection (`apk-installer/src/signature.rs:27-29, 122-130, 380-390, 738-799`)**:
   - `rustls_webpki::EndEntityCert` hard-rejects X.509 v1 certificates (`UnsupportedCertVersion`), rejecting standard F-Droid/keytool FOSS APKs (`fossify-notes.apk`).
   - Signing block loop rejects optional non-signature Android metadata block IDs (AGP Dependency Info `0x504B4453`, Source Stamp `0x2B09189E`/`0x6DFF800D`, Frosting `0x2146444E`) contrary to Android APK Signature Scheme v2/v3 specification.
   - Algorithm `0x0201` (`ECDSA_WITH_SHA256`) hardcodes P-256 and fails on valid P-384 ECDSA-SHA256 signers.
   - **Fix (Zero `Cargo.lock` mutation)**: Implement a strict, bounded, pure-Rust ASN.1 DER X.509 v1/v2/v3 parser in `signature.rs` + direct `ring::signature::UnparsedPublicKey` verification (`ring 0.17.14` and `rustls-pki-types 1.16.0` are already direct dependencies of `mark-apk-inspector`). Ignore optional unknown metadata block IDs while preserving fail-closed checks on `VERITY_PADDING_BLOCK_ID` zero-bytes, v3.1 rejection, and stripping-protection attributes.

4. **`CRIT-4` — `mai-security-manager` Default Seccomp Policy Inversion (`seccomp.rs:206, 216-1127, 1284-1301`, `lib.rs:273-274, 407-411`, `permissions.rs:556-567, 692-720`)**:
   - `seccomp.rs` mislabels x86_64 syscalls `40..=58` and `120..=230`, explicitly **allowing** `mount(165)`, `umount2(166)`, `chroot(161)`, `pivot_root(155)`, `reboot(169)`, `init_module(175)`, `delete_module(176)`, `setuid(105)`, `setgid(106)`, `iopl(172)`, `ioperm(173)`.
   - `architectures` contains invalid `0x3e7`; `build_scmp_filter()` ignores `rule.args`; `SecurityConfig::default()` blocks wrong x86_64 syscall numbers; `permissions.rs` lacks `O_NOFOLLOW` and `0700`/`0600` mode enforcement.
   - **Fix**: Replace numeric table with `ScmpSyscall::from_name(...)` explicit least-privilege allowlist, enforce dangerous-syscall deny list with unit tests, wire `rule.args` conditionals, remove bogus `0x3e7` arch and bogus `Capability::IpMRoute`, harden `permissions.rs` with `O_NOFOLLOW` and `0700`/`0600`.

5. **`CRIT-5` — BinderFS Shadow Remount & Missing `stats=global` Observability (`mark-binderfs-setup`, Waydroid `drivers.py:67-108`)**:
   - Waydroid 1.6.3 checks `os.path.exists("/dev/anbox-binder")`; when absent, it blindly runs `mount -t binder binder /dev/binderfs`, shadowing `mark-binderfs-setup`'s `stats=global` mount and destroying `/dev/binderfs/binder_logs`.
   - **Fix**: Pre-allocate `anbox-binder`, `anbox-vndbinder`, `anbox-hwbinder` via `BINDER_CTL_ADD` ioctl inside `mark-binderfs-setup`, keep `/dev/binderfs/binder-control` mode `0600 root:root`, symlink ONLY the 3 `anbox-*` device nodes into `/dev/`, so Waydroid sees `len(binder_dev_nodes) == 0` and preserves the single `stats=global` mount.

6. **`CRIT-6` — Storage Rollback Authorization Bypass (`core/mark-rollback-orchestrator/src/{execution.rs:27-46, validation.rs:150-155}`)**:
   - `execution.rs` imports `verify_authorization` without calling it; `validation.rs` queries a random `SnapshotId::new()`.
   - **Fix**: Enforce `verify_authorization()` on execution path and pass actual target snapshot ID in `validation.rs` with regression tests.

### 2.2 High Priority Integration & Runtime Defects (P1 / HIGH)

7. **`HIGH-1` — Hardcoded `None` Readiness Probes & Non-Existent Health Props (`cli.rs:541-544`, `health.rs:155-187`, `session.rs:94-103`, `props.rs:155,181`)**:
   - `parse_session_status()` leaves `binder_ready`, `android_booted`, `surfaceflinger_ready`, `package_manager_ready` as `None` → `HealthMonitor` is permanently `healthy = false`.
   - `health.rs` queries non-existent `persist.waydroid.{audio,network,storage}_mode`; `props.rs` misspells `persist.waydroid.multi_window` (Waydroid 1.6.3 uses plural `persist.waydroid.multi_windows`).
   - `SessionManager::start_session()` returns before `sys.boot_completed=1` and `package` service readiness.
8. **`HIGH-2` — `waydroid app launch` Drops Activity & Silent Exit-0 Failures (`cli.rs:280-327`, `service.rs:509-581`, `waydroid_backend.rs:307-365`)**:
   - `waydroid app install`/`launch` exit 0 even on `"WayDroid session is stopped"`.
   - `launch_app` drops resolved launcher activity; no post-launch `am start -W` / `pidof` confirmation; no bounded post-install PM registration retry loop.
9. **`HIGH-3` — `mark-apk` 15s Startup Race & `Type=simple` Readiness (`mark-apk:79-94`, `mai-package-service.service`, `mai-package-service.rs`)**:
   - Emit systemd `READY=1`/`STOPPING=1` via `$NOTIFY_SOCKET` (`Type=notify`) and raise `mark-apk` readiness wait to 120s.
10. **`HIGH-4` — Missing Clipboard Bridge (`pyclip`), Hardcoded `WAYDROID_DISPLAY`, Missing GPU Auto-Config, Cgroup Containment, & Sleep Hook**:
    - Waydroid `clipboard_manager.py` fails with `ModuleNotFoundError: No module named 'pyclip'`. Solve cleanly WITHOUT mutating frozen `packages.x86_64` / `dependency-lock.json` by shipping an audited pure-Python Wayland (`wl-copy`/`wl-paste`) `pyclip` module under `/usr/local/lib/marklinux-python/pyclip/` + `tmpfiles.d` `.pth` link + `environment.d` `PYTHONPATH`.
    - Add `waydroid-container.service.d/10-marklinux.conf` (`After=mark-binderfs.service`, `Delegate=yes`, `Restart=on-failure`, `OOMPolicy=stop`, hardware-appropriate `MemoryHigh`/`MemoryMax`/`TasksMax`).
    - Add `/usr/local/bin/mark-waydroid-configure` for automated GPU probe (`gbm`/`mesa` on Intel/AMD/VirGL3D vs `default`/`swiftshader` on non-3D VM / NVIDIA-only), offline pre-staged image verification, and safe LXC config (`lxc.hook.post-stop = /bin/true`).
    - Remove hardcoded `hl.env("WAYDROID_DISPLAY", "wayland-1")` in `hyprland.lua:25`; add `/usr/lib/systemd/system-sleep/50-mark-waydroid`.
11. **`HIGH-5` — `mark-apk-review-install` Strict Permission Regex & No Headless TTY Fallback (`mark-apk-review-install:19, 150-175, 336-337`)**:
    - Allow valid Android permission names containing hyphens (`-`), add TTY interactive confirmation fallback when no graphical display is present (preserving Zenity for desktop GUI while keeping existing tests passing).
12. **`HIGH-6` — `mai-core/src/ipc.rs` Deadlock & `mai-audio-bridge` Alignment UB**:
    - Replace deadlocking `IpcClient` in `mai-core/src/ipc.rs` with async `tokio::net::UnixStream` + reader dispatch task + per-user runtime socket path.
    - Fix `mai-audio-bridge/src/pipewire_backend.rs:777-796` unaligned pointer casts using safe `from_le_bytes` chunks.

### 2.3 Medium Priority Defects (P2 / MEDIUM)

13. **`MED-1`** `AppRegistry` never marks `runtime_available = true` → `launchable_packages` always `0`.
14. **`MED-2`** `sync_registry_from_waydroid()` executes 100+ sequential lock+write+`fsync` cycles; replace with single atomic `sync_batch()`.
15. **`MED-3`** `RuntimeOrchestrator::start()` never started; auto-recovery hooks unimplemented; `ReconciliationHandle` lacks `Shutdown` transition and mutex.
16. **`MED-4`** `WaydroidAdapter::get_prop()` lacks `ensure_session_running()`; `AppMetadata::version_code` is `i32` (truncates 64-bit `longVersionCode`); synced external packages lack `signer_sha256` (resolve via broker `pm-package-signer`).
17. **`MED-5`** CLI relative `apk_path` absolutization, lightweight `status`/`diagnostics` timeout, `mark-apk` `--` handling, and `verify-desktop-iso-deep.sh` optional `MAI_ARTIFACT_PATH` override for candidate ISO verification.
18. **`MED-6`** Phase 5 Verified Boot / Image Integrity (`mark-waydroid-verify-images` SHA-256 manifest gate + TPM 2.0 host probe + honest certification gap analysis).

---

## 3. Master Dependency Task Graph (All 24 Departments, Phases 0–5)

Machine-readable manifest: [MAI_REBUILD_TASK_GRAPH.json](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_REBUILD_TASK_GRAPH.json)

| Wave | Task IDs | Departments | Execution Mode | Primary Owners / Gate |
|---|---|---|---|---|
| **Wave 1 (Phase 0)** | `T0-01` .. `T0-05` | All 24 Depts (Audit) | 4 parallel `research` workers + Lead | **COMPLETE** (4/4 workers finished; task graph published) |
| **Wave 2 (Phase 1+2 Impl)** | `T1-01` .. `T2-06`, `T5-01` | Depts 1, 2, 3, 5, 6, 7, 8, 12, 13, 14, 15, 16, 21, 24 | 4 parallel disjoint `self` workers | Disjoint file ownership (APK verifier, Waydroid/Broker/MAI service, Security/Audio/Rollback, System/Binder/GPU/Clipboard/ISO) |
| **Wave 3 (Build & Cross-Review)** | `T2-07`, `T2-08`, `T2-09` | Depts 15, 22, 23 | Build + Rust/Python tests + Independent `research` Security Cross-Reviewer | Zero `Cargo.lock` diff; all unit/integration/clippy/fmt/E2E gates PASS |
| **Wave 4 (Candidate ISO)** | `T2-10`, `T2-11` | Depts 12, 23 | Arch ext4 candidate ISO build + deep static EROFS verify | Frozen ISOs untouched; candidate ISO deep-verified; `ARCH_ENV_MOUNTED=NO` |
| **Wave 5 (Live QEMU Phase 1–4)** | `T3-01` .. `T4-05` | Depts 1–14, 18–22 | Isolated QEMU live boot with LineageOS 20.0 + multi-APK FOSS matrix | Real Android boot, MAI install/update/launch/uninstall, Hyprland input, bidirectional clipboard, PipeWire audio, Binder stress, cgroup/PSI accounting, HAL audit |
| **Wave 6 (Phase 3–5 Docs & Final Audit)** | `T3-06`, `T4-06`, `T5-02` .. `T5-04` | Depts 9–11, 17–20, 22–24 | Parallel docs + final full regression + frozen hash preservation audit | Master report `docs/MAI_FULL_SCALE_REBUILD_REPORT.md` + honest Phase 1–5 status matrix |
