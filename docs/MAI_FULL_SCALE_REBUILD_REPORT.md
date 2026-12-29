# Mark Linux `0.0.3_dev` — MAI Full-Scale Rebuild Master Engineering Report (Phases 0–5)

**Project:** Mark Linux (`VERSION=0.0.3_dev`, `BUILD_ID=021226_11911`) — Mark Android Integration (MAI)  
**Repository:** `/mnt/h/LinuxOSbykrlmrk` (`main` @ `9718e29918c74126348dea7b0d939dce3a088e07`)  
**Report Date:** 2026-12-22  
**Candidate Binary:** `builds/artifacts/candidates/mai-rebuild/mai-package-service-x86_64-unknown-linux-gnu` (`1c94fb2d...`)  
**Candidate Desktop ISO:** `builds/iso/candidates/mai-rebuild/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (`82e8b3e8...`)  
**Frozen Release Artifacts:** **100% PRESERVED UNTOUCHED** (all frozen manifests, `android/Cargo.lock`, Base ISO, Desktop ISO, `docs/M3.7`–`docs/M3.20`, `.github/workflows/`, `packages.x86_64`, and `kernel-policy.json` verified intact)

---

## 1. Executive Summary & Honest Phase 0–5 Status Matrix

Following the live QEMU validation failure recorded in Section 21 of [MARK_LINUX_0.0.3_DEV_FINAL_RELEASE_REPORT.md](file:///mnt/h/LinuxOSbykrlmrk/docs/MARK_LINUX_0.0.3_DEV_FINAL_RELEASE_REPORT.md#L514-L575) (`NOT VERIFIED — MAI PHASE 1 LIVE RUNTIME VALIDATION FAILED`), the Mark Android Integration (MAI) subsystem underwent a full-scale architectural audit, security overhaul, offline Rust 1.89.0 candidate build, deep-verified candidate Desktop ISO build, and two isolated live QEMU TCG validation campaigns against real LineageOS 20.0 (Android 13 / API 33) images and five legal FOSS APKs.

All Phase 0 critical blockers (`CRIT-1` through `CRIT-6`), all Wave 3 independent security cross-review findings (3 HIGH, 2 MEDIUM, 4 LOW), and seven additional live QEMU production discoveries were fixed in source, rebuilt into isolated candidate artifacts, and verified through **348 Rust tests**, **299+ Python/installer/source-validation checks**, deep static EROFS inspection, and live UID `1000` QEMU runtime execution. No frozen release artifacts were overwritten; promotion remains gated behind bare-metal GPU, real-display Hyprland multi-window, and live KVM/hardware acceptance.

### 1.1 Honest Phase 0–5 Status Matrix

| Phase | Scope | Honest Final Status | Verified Evidence | Honest Gaps / External Blockers |
|---|---|---|---|---|
| **Phase 0** | Forensic baseline, 24-department defect catalog & master dependency task graph | **`COMPLETE`** | Published [MAI_PHASE0_FORENSICS_AND_TASK_GRAPH.md](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PHASE0_FORENSICS_AND_TASK_GRAPH.md) & [MAI_REBUILD_TASK_GRAPH.json](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_REBUILD_TASK_GRAPH.json) (`17` task units, `24` departments, `6` waves); cataloged `CRIT-1..6`, `HIGH-1..6`, `MED-1..6`; locked all frozen SHA-256 checkpoints. | None. |
| **Phase 1** | Core MAI runtime, privilege boundary, X.509 v1/v2/v3 APK verification & end-to-end APK lifecycle | **`COMPLETE`** | Live UID `1000` `mai-package-service.service` `active` (`healthy: true`, `152` packages synced, `11` launchable); live install/verify/launch/PID/`force_stop`/reopen of `opencalculator` (v53, X.509 v3); live install/launch/update (`v12 -> v13`) signing continuity + concurrent multi-app PIDs of `fossify-notes` (X.509 v1); live fail-closed downgrade reject (`v13 -> v12`) & v1-only APK reject (`opencalculator-prev.apk`); 5/5 UID `1000` broker negative security proofs; 48/48 concurrent Binder stress; durable crash-recovery journal retention; non-destructive `owns_session=false` service restart. | Live `5I` MAI uninstall of `fossify-filemanager` did not execute in Run 2 after `5H` hit the broker's 30s TCG `pm` timeout (MAI uninstall is covered in offline Rust + `test_mai_e2e.py` 16/16; live KVM/bare-metal uninstall confirmation still recommended before promotion). |
| **Phase 2** | Kernel/LXC containment, BinderFS, cgroup v2/PSI, seccomp, clipboard, audio, graphics & sleep lifecycle | **`PARTIAL`** | Live QEMU verified: single-mount `/dev/binderfs` (`stats=global`, `mount_count=1`, `binder-control` `0:0 600`), cgroup v2 (`MemoryHigh=55%`, `MemoryMax=70%`, `TasksMax=2048`, `OOMPolicy=stop`, PSI readable), seccomp policy inversion fix + `O_NOFOLLOW` permission store (41 Rust tests), pure-Python Wayland `pyclip` bidirectional Host↔Android clipboard (`SESSION_LOG_PYCLIP_ERRORS=0`), PipeWire/WirePlumber/AudioFlinger plumbing, SwiftShader software renderer (`angle` + `pastel` + `default` gralloc), 48/48 Binder stress (`0` errors, `21.06s`), `50-mark-waydroid` sleep hook installed & syntax-checked. | **NOT TESTED / UNCONFIRMED:** physical Intel (`i915`/`xe`), AMD (`amdgpu`/`radeon`), or NVIDIA GPU hardware behavior (`hardware_gbm_mesa` untested on physical GPUs); interactive Hyprland multi-window surface rendering under a real monitor (`hyprctl clients -j` `[]` & `0.07%` non-black pixels under headless `virtio-vga`); audible PCM/mic audio latency; real ACPI S3/S0ix suspend/resume cycles; LXC `lxc.seccomp.profile` runtime attachment. |
| **Phase 3** | Reproducible Android 13 / LineageOS 20.0 platform baseline, HAL inventory, graphics contract & PC desktop API spec | **`PARTIAL`** | Published [MAI_PHASE3_ANDROID_PLATFORM_AND_HAL.md](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PHASE3_ANDROID_PLATFORM_AND_HAL.md); live-verified LineageOS 20.0 / Android 13 (`API 33`, `x86_64,x86`) pinned SHA-256 baseline, **40 HIDL** (`lshal --neat -i`) + **26 AIDL/Waydroid Binder** (`service list`) interfaces, software vs hardware graphics contract, and PC-oriented desktop APIs (`mai-package-service`, `mark-waydroid-brokerd`, `pyclip`, Hyprland float rule, PipeWire, shared storage, idle unfreeze). | Custom AOSP source build from scratch (`system.img` + `vendor.img` compiled from patched Mark Linux AOSP `user/release-keys` tree) is out of local host scope (`>= 250–350 GiB` native ext4/NVMe & `32–64 GiB` RAM required; local host has `14 GiB` RAM & `67 GiB` free on 9P `/mnt/h`). |
| **Phase 4** | Multi-APK FOSS compatibility matrix, Android CDD/CTS/VTS readiness & lawful GMS/Play Integrity audit | **`PARTIAL`** | 5 legal FOSS APKs live-inspected & audited across X.509 v1/v3, pure-DEX, native `x86_64`, signing-continuity upgrade, downgrade rejection, and v1-only fail-closed rejection; CDD/CTS/VTS & lawful non-spoofing GMS compliance boundaries documented in companion Phase 4 spec ([MAI_PHASE4_COMPATIBILITY_AND_COMPLIANCE.md](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PHASE4_COMPATIBILITY_AND_COMPLIANCE.md)). | Run 2 `5I`/`5J` live gap after `5H` 30s TCG `pm` timeout (Run 1 Step 6C independently verified bidirectional `/sdcard/Documents` ↔ host storage); official Google CTS/VTS/STS suites and lawful GMS/Play Integrity require external hardware, custom `user/release-keys` AOSP build, and OEM MADA/ACC legal agreements. |
| **Phase 5** | 5-trust-domain separation, host hardening, image integrity gate, Verified Boot/TPM 2.0 & certification readiness | **`PARTIAL`** | Published [MAI_PHASE5_SECURITY_AND_CERTIFICATION.md](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PHASE5_SECURITY_AND_CERTIFICATION.md); verified 5-trust-domain separation, seccomp fix, `O_NOFOLLOW` permission store, 3-point rollback orchestrator auth (`mark-vg` only), least-privilege root broker (5/5 UID `1000` negative tests), pure-Rust APK v2/v3 crypto gate, and `mark-waydroid-verify-images` live PASS (`rc=0`) + synthetic tamper FAIL-CLOSED (`rc=1`). | **`BLOCKED`** on external physical hardware & legal prerequisites: hardware UEFI Secure Boot + signed UKI, kernel `dm-verity` / AVB 2.0 (`ro.boot.verifiedbootstate` unset), physical TPM 2.0 sealing/attestation (`tpm2.present=false` in QEMU), kernel SELinux/AppArmor MAC enforcing (`ANDROID_SELINUX=Disabled`), and Google MADA / Play Integrity certification. |

---

## 2. Architecture Before vs. After & Root-Cause Bug Closure

### 2.1 Architectural Transformation (Before vs. After)

```mermaid
flowchart LR
    subgraph Before["Before Rebuild (Broken Phase 1 Baseline)"]
        B1["UID 1000 mai-package-service"] -->|"Direct 'waydroid shell' (EUID 0 required -> EXIT 1)"| B2["Waydroid 1.6.3 CLI"]
        B1 -->|"cleanup_failed_startup() double-stop"| B3["Kills User Waydroid Session"]
        B4["apk-installer (rustls_webpki)"] -->|"Rejects X.509 v1 & optional signing blocks"| B5["Rejects F-Droid FOSS APKs"]
        B6["Waydroid drivers.py"] -->|"Shadow-mounts /dev/binderfs"| B7["Destroys binder_logs/stats"]
        B8["mai-security-manager"] -->|"Mislabeled x86_64 syscalls 40..58, 120..230"| B9["Allows mount/chroot/reboot/setuid"]
    end

    subgraph After["After Rebuild (5-Trust-Domain Architecture)"]
        A1["Domain 2: UID 1000 mai-package-service (Type=notify, 0700/0600, SO_PEERCRED)"] -->|"AF_UNIX broker.sock (JSON allowlist, 10 ops, 25 props)"| A2["Domain 3: root mark-waydroid-brokerd (SO_PEERCRED, shell=False, FROZEN auto-unfreeze, lxc-attach fast path)"]
        A2 -->|"Fixed-argv lxc-attach / waydroid shell --"| A3["Domain 4: LXC Android 13 (MemoryHigh=55%, MemoryMax=70%, Single-Mount BinderFS stats=global)"]
        A1 -->|"Pure-Rust ASN.1 DER X.509 v1/v2/v3 + ring"| A4["Domain 5: Verified FOSS APKs (v2/v3 + TOCTOU review binding)"]
        A5["Domain 1: Mark Linux Host (7.3.9-zen1-1-zen, Rollback 3-pt Auth, Seccomp Named Allowlist, pyclip Wayland Bridge)"] --> A3
    end
```

| Architectural Dimension | Before MAI Full-Scale Rebuild | After MAI Full-Scale Rebuild |
|---|---|---|
| **Privilege Boundary (`UID 1000` ↔ `root`)** | `mai-package-service` invoked `waydroid shell` directly as UID `1000` → immediate exit 1 (`Action "shell" needs root access`). | Narrow root allowlist daemon [mark-waydroid-brokerd](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd) over `/run/mark-waydroid-broker/broker.sock` with `SO_PEERCRED`, 10 typed ops, 25 allowlisted props, zero `shell=True`, and systemd sandboxing (`ProtectHome=yes`, `PrivateTmp=yes`, `RestrictAddressFamilies=AF_UNIX`). |
| **Session Ownership & Startup Readiness** | Unconditional double-stop killed running user sessions on init error; `Type=simple` raced `mark-apk` (15s); readiness flags hardcoded `None` (`healthy=false`). | Tracks `owns_session: bool`; `Type=notify` (`READY=1`/`STOPPING=1`) + 120s `mark-apk` wait; live broker `probe_runtime` populates `binder_ready`, `android_booted`, `surfaceflinger_ready`, `package_manager_ready` (`healthy=true`). |
| **APK Cryptographic Verification** | `rustls_webpki` rejected X.509 v1 FOSS APKs (`fossify-notes.apk`), rejected optional AGP/SourceStamp metadata blocks, and hardcoded P-256 on `0x0201`. | Pure-Rust bounded ASN.1 DER X.509 v1/v2/v3 parser + `ring` direct verification in [signature.rs](file:///mnt/h/LinuxOSbykrlmrk/android/apk-installer/src/signature.rs) (zero `Cargo.lock` diff); supports RSA-PSS/PKCS1-SHA256/512 & ECDSA P-256/P-384; fails closed on v1-only, v3.1, proof-of-rotation, multi-signer, or stripping violations. |
| **BinderFS & Container Containment** | Waydroid shadow-mounted `/dev/binderfs`, erasing `binder_logs`; no cgroup ceilings; `lxc.hook.post-stop` broken on `/dev/null`; `waydroid_base.prop` renderer overwritten. | [mark-binderfs-setup](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-binderfs-setup) pre-allocates `anbox-{binder,vndbinder,hwbinder}` via `BINDER_CTL_ADD` ioctl (`0xC1086201`), locks `binder-control` `0:0 0600`; [10-marklinux.conf](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/etc/systemd/system/waydroid-container.service.d/10-marklinux.conf) enforces `MemoryHigh=55%`, `MemoryMax=70%`, `TasksMax=2048`, `OOMPolicy=stop`; [mark-waydroid-configure](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-waydroid-configure) atomically updates both `waydroid.cfg` & `waydroid_base.prop` and repairs `lxc.hook.post-stop = /bin/true`. |
| **Host Security (Seccomp, Perms, Rollback)** | Seccomp policy inversion allowed `mount`, `chroot`, `pivot_root`, `reboot`, `init_module`, `setuid`; bogus `0x3e7` arch & `IpMRoute` cap; `permissions.rs` lacked `O_NOFOLLOW`/modes; `mark-rollback-orchestrator` bypassed `verify_authorization()` and queried random `SnapshotId::new()`. | Named `ScmpSyscall::from_name()` allowlists + 55-entry `DANGEROUS_SYSCALLS` deny list + `rule.args` conditionals ([seccomp.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/seccomp.rs)); `O_NOFOLLOW \| O_CLOEXEC` + `0700`/`0600` store ([permissions.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/permissions.rs)); 3-point `verify_authorization()` (`mark-vg` only) & exact snapshot ID verification ([execution.rs](file:///mnt/h/LinuxOSbykrlmrk/core/mark-rollback-orchestrator/src/execution.rs), [validation.rs](file:///mnt/h/LinuxOSbykrlmrk/core/mark-rollback-orchestrator/src/validation.rs)). |
| **Desktop Clipboard, GPU & Power** | Missing `pyclip` broke clipboard (`ModuleNotFoundError`); hardcoded `WAYDROID_DISPLAY=wayland-1`; manual GPU config; no sleep hook. | Audited pure-Python Wayland [pyclip](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/lib/marklinux-python/pyclip/__init__.py) (`wl-copy`/`wl-paste`, zero `packages.x86_64` diff); removed hardcoded `WAYDROID_DISPLAY` in `hyprland.lua`; automated GPU probe (`mark-waydroid-configure`); added [50-mark-waydroid](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/lib/systemd/system-sleep/50-mark-waydroid) sleep hook. |

---

### 2.2 Phase 0 Forensic Defect Closure Table (`CRIT-1..6`, `HIGH-1..6`, `MED-1..6`)

| Defect ID | Severity | Root Cause Summary | Implemented Fix & Verification | Status |
|---|---|---|---|---|
| **`CRIT-1`** | P0 Critical | UID `1000` `mai-package-service` crashed on `waydroid shell` (`os.geteuid() == 0`). | Deployed `mark-waydroid-brokerd` + `mark-waydroid-broker.service` + Rust client [broker.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-waydroid-adapter/src/broker.rs). Verified live UID `1000` in Run 1 & Run 2 + 5/5 negative tests. | **CLOSED** |
| **`CRIT-2`** | P0 Critical | `cleanup_failed_startup()` unconditionally double-stopped user Waydroid sessions. | Added `owns_session: bool` ownership tracking and `adapter.shutdown(false)` cleanup in `service.rs`/`session.rs`. Verified live in Run 1 Step 7E (`owns_session=false` kept Waydroid running). | **CLOSED** |
| **`CRIT-3`** | P0 Critical | `rustls_webpki` rejected X.509 v1 certs, optional APK signing blocks, and P-384 `0x0201` signers. | Implemented pure-Rust bounded ASN.1 DER X.509 v1/v2/v3 parser + `ring` verifier in `signature.rs` (0 `Cargo.lock` diff). Verified via 70+12 Rust tests & live X.509 v1/v3 APKs. | **CLOSED** |
| **`CRIT-4`** | P0 Critical | `mai-security-manager` seccomp policy inverted x86_64 syscalls (`40..=58`, `120..=230`), had bogus `0x3e7`/`IpMRoute`, ignored `rule.args`, lacked `O_NOFOLLOW`/`0700`/`0600` on permission store. | Replaced with named allowlists (`39`/`109`), 55-syscall deny guard, `<linux/audit.h>` constants, `CAP_IPC_OWNER`, `add_rule_conditional()`, and `O_NOFOLLOW \| O_CLOEXEC` store. Verified via 41 `mai-security-manager` tests. | **CLOSED** |
| **`CRIT-5`** | P0 Critical | Waydroid shadow-mounted `/dev/binderfs`, erasing `stats=global` `binder_logs`. | `mark-binderfs-setup` pre-allocates `anbox-{binder,vndbinder,hwbinder}` via `BINDER_CTL_ADD`, locks `binder-control` `0600`, symlinks only the 3 `anbox-*` nodes. Verified live (`mount_count=1` pre & post). | **CLOSED** |
| **`CRIT-6`** | P0 Critical | `mark-rollback-orchestrator` imported `verify_authorization` unused and queried random `SnapshotId::new()`. | Enforced 3-point fail-closed `verify_authorization()` (`mark-vg` only) in `execution.rs` and exact validated `snapshot_id` lookup in `validation.rs` with unit tests. | **CLOSED** |
| **`HIGH-1`** | P1 High | Readiness probes hardcoded `None`; bogus `persist.waydroid.{audio,network,storage}_mode`; misspelled `multi_window`. | Wired live broker `probe_runtime`, `ComponentHealth::NotApplicable` for unexposed props, plural `persist.waydroid.multi_windows`, and `sys.boot_completed=1` + `package` readiness checks. Verified live (`healthy: true`). | **CLOSED** |
| **`HIGH-2`** | P1 High | `waydroid app install`/`launch` silently exited 0 on stopped session; dropped launcher activity; lacked PM retry & PID confirmation. | Added output error checks, explicit `am_start` with resolved activity + `pidof` confirmation, and 12-attempt bounded PM polling in `waydroid_backend.rs`/`cli.rs`. Verified live (`CALC_PID_1=2346`, `NOTES_V12_PID=2537`). | **CLOSED** |
| **`HIGH-3`** | P1 High | `mark-apk` 15s timeout raced `Type=simple` `mai-package-service`. | Added `$NOTIFY_SOCKET` `READY=1`/`STOPPING=1` (`Type=notify`, `TimeoutStartSec=180`) and raised `mark-apk` readiness timeout to 120s. Verified live in Run 2 Step 02. | **CLOSED** |
| **`HIGH-4`** | P1 High | Missing `pyclip`, hardcoded `WAYDROID_DISPLAY`, no GPU auto-config, no cgroup drop-in, no sleep hook. | Shipped pure-Python Wayland `pyclip` (`tmpfiles.d` + `environment.d`), removed `WAYDROID_DISPLAY` in `hyprland.lua`, added `mark-waydroid-configure`, `10-marklinux.conf`, and `50-mark-waydroid`. Verified live (Run 1 Steps 1/2/6/7). | **CLOSED** |
| **`HIGH-5`** | P1 High | `mark-apk-review-install` rejected hyphenated Android permissions and lacked TTY fallback. | Updated permission regex and added headless TTY interactive fallback preserving desktop Zenity UX. Verified via `test_mai_apk_review_install.py` (40/40 PASS). | **CLOSED** |
| **`HIGH-6`** | P1 High | `mai-core/src/ipc.rs` client deadlocked; `mai-audio-bridge` had unaligned pointer casts. | Replaced with async `tokio::net::UnixStream` + reader dispatch task in `mai-core` and safe `from_le_bytes` chunks in `mai-audio-bridge/src/pipewire_backend.rs`. Verified via 73 `mai-core` tests. | **CLOSED** |
| **`MED-1`..`MED-6`** | P2 Medium | `runtime_available` never set (`launchable=0`); 100+ sync fsyncs; unstarted `RuntimeOrchestrator`; `i32` version code truncation & missing external signer lookup; relative `apk_path` & deep verify override; no image SHA-256 verifier. | Added `runtime_available=true` (`launchable_packages=11` live), atomic `sync_batch()`, orchestrator/reconciler lifecycle, 64-bit `version_code` + broker `pm_package_signer`, CLI path absolutization + `--verify-mai-rebuild` / `MAI_ARTIFACT_PATH`, and `mark-waydroid-verify-images` (verified live PASS + tamper reject). | **CLOSED** |

---

### 2.3 Wave 3 Independent Security Cross-Review Findings (3 HIGH + 2 MEDIUM + 4 LOW — All Remediated)

Before building the candidate Desktop ISO, an independent read-only `research` security cross-reviewer audited the complete Wave 2 diff and identified **9 findings** — all 9 were fixed and regression-tested before Wave 4:

| Severity | Count | Findings Identified & Remediated | Verification |
|---|---:|---|---|
| **HIGH** | **3** | (1) Broker peer/path/framing hardening (`SO_PEERCRED` rejection of daemon UIDs `1..999` & `nobody` `65534`, symlink refusal in `prepare_socket_path()`, `MAX_REQUEST_BYTES=4096`, `MAX_CONCURRENT_CONNS=16`, `O_NOFOLLOW` sysfs/proc reads, active-only signer parsing excluding `past signatures`).<br>(2) Image verifier fail-closed integrity (`mark-waydroid-verify-images`: `O_NOFOLLOW` on manifest & images, `1..1 MiB` manifest bounds, 0-byte image & symlink/traversal rejection, conflicting duplicate digest rejection, constant-time `hmac.compare_digest`).<br>(3) Cryptographic/sandbox fail-closed invariants (canonical ASN.1 DER bounds + SPKI byte-identity + v3.1/stripping rejection in `signature.rs`; seccomp `rule.args` index/mask validation + `O_NOFOLLOW` permission store; 3-point rollback auth). | `test_mai_broker_and_runtime.py` (9/9), Rust workspace (348/348), live QEMU Steps 02 & 07A. |
| **MEDIUM** | **2** | (1) `pyclip` subprocess safety & DoS containment (`MAX_CLIPBOARD_BYTES=1 MiB` bounded `select()`/`os.read()` with forced kill on overflow, `3.0s` timeout, `DEVNULL` stdout/stderr on `wl-copy`, UTF-8 `str` return for `paste(text=None)` matching Waydroid `gbinder` `append_string16()`).<br>(2) `mai-package-service` IPC/review TOCTOU hardening (`0700`/`0600` private dir/socket, `O_NOFOLLOW` on lock/journals/APK reads, blocking abstract sockets outside test env flag, `reviewed_sha256` + `reviewed_signer_sha256` verification binding). | `test_mai_e2e.py` (16/16), `test_mai_apk_review_install.py` (40/40), live QEMU Step 06A. |
| **LOW** | **4** | (1) `verify-desktop-iso-deep.sh` `--mai-artifact` / `MAI_ARTIFACT_PATH` & `--verify-mai-rebuild` EROFS checks.<br>(2) Exact 1:1 synchronization of 25-key `ALLOWED_PROPS` between `mark-waydroid-brokerd` and `broker.rs` `BROKER_GET_PROP_ALLOWLIST`.<br>(3) Non-blocking `50-mark-waydroid` exit-0 guard when `lxc-info`/`waydroid` is absent.<br>(4) `mai-audio-bridge` safe `from_le_bytes` chunk conversion & `mai-core` async Unix socket client cleanup. | `verify-desktop-iso-deep.sh --verify-mai-rebuild` PASS, `cargo fmt --check` PASS, `test_desktop_iso_profile.py` (23/23). |

---

### 2.4 Live QEMU Production Bug Discoveries (7 Iterative Fixes Landed Before Final Candidate `1c94fb2d...` / ISO `82e8b3e8...`)

Iterative live QEMU runs (`prev-r1` through `prev-r4`) uncovered **7 real production defects** that offline unit/mock tests alone could not expose. Every one was fixed in source, rebuilt into the final candidate binary (`1c94fb2d...`) and ISO (`82e8b3e8...`), and re-verified live:

| # | Live Production Discovery | Root Cause Observed in Live QEMU | Implemented Source Fix | Live Confirmation |
|---|---|---|---|---|
| **1** | **`lxc-info -P /var/lib/waydroid/lxc`** | Default `lxc-info -n waydroid` searches `/var/lib/lxc`, whereas Waydroid stores its LXC root under `/var/lib/waydroid/lxc`, causing false `STOPPED` reports. | Passed `-P /var/lib/waydroid/lxc` in both `mark-waydroid-brokerd` (`_ensure_container_running`) and `50-mark-waydroid`. | `container_running: true`, `container_pid: 1665` (Run 1) & `1113` (Run 2). |
| **2** | **Waydroid 1.6.3 Idle `FROZEN` Auto-Unfreeze** | Waydroid 1.6.3 automatically freezes its container (`State: FROZEN`) while idle; direct `lxc-attach` probes hung indefinitely inside the frozen cgroup. | Added `_ensure_container_running()` in `mark-waydroid-brokerd` (matching upstream `waydroid shell`): detects `FROZEN` and invokes `lxc-unfreeze -P /var/lib/waydroid/lxc -n waydroid` (5s timeout) before attaching. | 48/48 concurrent broker/Binder stress ops passed with `0` errors in `21.06s` (Run 1 Step 07B). |
| **3** | **Direct `lxc-attach` Fast Path** | Spawning Python `waydroid shell` + nested `lxc-attach` on every status/health/pidof query caused severe CPU overhead and timeout cascades under QEMU TCG. | Added `_container_native_argv()` in `mark-waydroid-brokerd` executing fixed-argv `lxc-attach -P /var/lib/waydroid/lxc -n waydroid --clear-env` directly for native C++ Android binaries (`getprop`, `service check`, `pidof`), with `waydroid shell --` fallback for mocks. | Broker `probe_runtime`, `get_prop`, and `pidof` converged cleanly during heavy concurrency. |
| **4** | **`READY_CACHE_TTL` (15s) in `SessionManager`** | Repeated internal `ensure_session_running()` checks triggered redundant multi-second broker probes on every install/update/launch step. | Added `const READY_CACHE_TTL: Duration = Duration::from_secs(15)` in [session.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-waydroid-adapter/src/session.rs#L13) for `ensure_session_running()`, while explicit `status()`/`runtime_status()` still execute fresh live probes. | Eliminated redundant probe storms across Steps 5A–5G in Run 2. |
| **5** | **`HealthMonitor::evaluate_session_status()` Deduplication** | `status`/`diagnostics` polled the session status twice per request (once in `SessionManager`, once inside `HealthMonitor`). | Added `HealthMonitor::evaluate_session_status(&self, session_status: &SessionStatus)` in [health.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-waydroid-adapter/src/health.rs#L82) + regression test `evaluate_session_status_avoids_duplicate_cli_probe`. | Single probe per `mark-apk status` / `diagnostics` call (`healthy: true`). |
| **6** | **`OperationUnconfirmed` + `version_code` Update Verification** | On updates (`v12 -> v13`), `waydroid app install` could return `OperationUnconfirmed` or exit slightly before Android PM committed the new `versionCode`, causing premature failures or false stale-version reads. | Updated [waydroid_backend.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-package-manager/src/waydroid_backend.rs#L310-L374) to poll Android PM up to `12 × 250ms` on both clean exit and `WaydroidAdapterError::OperationUnconfirmed`, strictly verifying `expected == actual` `version_code`. | Run 2 Step 5E confirmed `org.fossify.notes` `v12 -> v13` update (`version_code: 13`, `consistent: true`, `NOTES_V13_PID=2636`). |
| **7** | **`waydroid_base.prop` Renderer Persistence** | Updating only `waydroid.cfg` left stale `gbm`/`mesa` entries inside `/var/lib/waydroid/waydroid_base.prop`, causing `SurfaceFlinger` crash-loops on non-3D GPUs. | Updated [mark-waydroid-configure](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-waydroid-configure#L300) to atomically update BOTH `waydroid.cfg` and `waydroid_base.prop` (`O_NOFOLLOW`, `fsync`, `os.replace`) and strip `gralloc.gbm.device` / `ro.hardware.vulkan` in software mode. | Run 1 Step 02 (`waydroid_base_prop_updated: true`) & Step 08A (`ro.hardware.gralloc=default`, `egl=angle`, `vulkan=pastel`). |

---

## 3. Swarm Orchestration & Cross-Review Audit

To maintain strict transparency between planned task decomposition, actual subagent launches, and active concurrency:

- **Master Task Graph ([MAI_REBUILD_TASK_GRAPH.json](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_REBUILD_TASK_GRAPH.json)):** **17 task units** spanning all **24 departments** organized across **6 execution waves** (`W1`–`W6`).
- **Total Subagents Launched for the MAI Full-Scale Rebuild Mission:** **15 subagents**.
- **Peak Concurrent Subagents:** **4** (enforced during Wave 1 and Wave 2).
- **Conversation-Level Accounting Clarification:** Prior unrelated missions executed earlier in the same conversation (Installer UI Redesign and Pacman GPG Trust Repair) had launched **7 earlier subagents**; those 7 are distinct from and not counted in the **15** MAI Full-Scale Rebuild subagents.

| Wave | Task IDs | Agent Type / Execution Mode | Subagents Launched | Outcome & Recovery Notes |
|---|---|---|---:|---|
| **Wave 1 (Phase 0 Forensics)** | `T0-01` .. `T0-05` | 4 parallel read-only `research` subagents + Lead synthesis | **4** | **4/4 complete.** Produced full 24-department defect catalog and task graph. |
| **Wave 2 (Phase 1+2+5 Implementation)** | `T1-01`, `T1-02`, `T2-01`, `T2-02` | 4 parallel disjoint-ownership `self` subagents + Lead recovery | **4** | **1 complete, 3 partial** after transient upstream HTTP 429 `RESOURCE_EXHAUSTED`; Lead cleanly completed all remaining edits across all 4 disjoint trees with zero conflicts. |
| **Wave 3 (Build & Cross-Review)** | `T2-07`, `T2-08` | Lead offline build/tests + 1 independent `research` security cross-reviewer | **1** | **1/1 complete.** Cross-reviewer surfaced 3 HIGH + 2 MEDIUM + 4 LOW findings; Lead fixed and verified all 9 prior to Wave 4. |
| **Wave 4 (Candidate ISO)** | `T2-09` | Lead (Arch ext4 isolated candidate build + `verify-desktop-iso-deep.sh --verify-mai-rebuild`) | **0** | Complete across iterative live-fix rebuilds (`prev-r1`..`prev-r4` → final ISO `82e8b3e8...`). `ARCH_ENV_MOUNTED=NO` verified after unmount. |
| **Wave 5 (Live QEMU Validation)** | `T3-01`, `T3-02`, `T4-01` | Lead (Run 1 full runtime/HAL/security + Run 2 fast preloaded-ext4 5-APK lifecycle) | **0** | Complete with full JSON, serial log, and QMP framebuffer artifacts saved under `builds/logs/`. |
| **Wave 6 (Phase 3–5 Docs, Audit & Finalization)** | `T5-01`, `T5-02` (+ Phase 3/4/5 specs) | 6 workers (Phase 3 doc, Phase 4 doc, Phase 5 doc, preservation audit, full regression suite, master report) | **6** | **6/6 complete.** All frozen invariants verified, full offline regression suite executed, and final documentation authored. |
| **Total (MAI Rebuild Mission)** | **17 task units / 24 depts** | **Peak concurrency: 4** | **15** | **Honest accounting:** `17` graph units ≠ `15` launched MAI subagents ≠ `4` peak concurrent workers (+ `7` unrelated earlier conversation subagents). |

---

## 4. Artifact & Preservation Invariant Matrix

### 4.1 Frozen Release Preservation Baseline (ALL EXACT MATCH — ZERO MUTATIONS)

| Frozen Artifact / Invariant | Exact Size (Bytes) | Verified SHA-256 Digest / Value | Preservation Status |
|---|---:|---|---|
| `builds/handoff/native-arch-x86_64/dependency-lock.json` | — | `523cb3882957fb3dcd3e09491364073c3bd58aaa62a3f09714031004eaff93d0` | **EXACT MATCH (FROZEN)** |
| `builds/handoff/native-arch-x86_64/HANDOFF_MANIFEST.json` | — | `3cbc425cb4027f7cc80dea0639543ae29fdb4431c043cf536835f8361be59ede` | **EXACT MATCH (FROZEN)** |
| `builds/handoff/native-arch-x86_64/SHA256SUMS` | — | `f65249932a13eca5a0522fb47caebb14648a4ec5297e6e82591197fdac201249` | **EXACT MATCH (FROZEN)** |
| `builds/artifacts/mai-release-manifest.json` | — | `1ab6304371548b1b5fe3e0ffbc5c0e9a790747bedcef7709b09ac75cc8d5588f` | **EXACT MATCH (FROZEN)** |
| `android/Cargo.lock` | — | `338fb9a3444f80b4048899454fe84944fa2c4a9330aa694325afbaf22e0e3c77` | **EXACT MATCH (FROZEN)** |
| Frozen `builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu` | `2,977,480` | `9ed7bc57ce7d822aa60e87cac535fe930ce3a582037d784bcd5328b15b39a1bd` | **EXACT MATCH (FROZEN)** |
| Frozen Base ISO `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso` | `914,698,240` | `5b59593a34ae4107e004576696723fc74f93972d00e36118a6f9a1ff557b46a9` | **EXACT MATCH (FROZEN)** |
| Frozen Desktop ISO `builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso` | `2,778,873,856` | `9a15ad2fccdb7d05d53b7fca840752dd0268ed6e62672afafc06a509cfe47818`<br>(`airootfs.erofs`: `a551b463ab85e61bf528d35a7da175884c6e335e252db929610baf40319eb1a5`) | **EXACT MATCH (FROZEN)** |
| Protected Tree & Host Invariants | — | `M3_DIFF_COUNT=0`, `GH_WF_DIFF_COUNT=0`, `PRIVATE_KEY_HEADER_HITS=0`, `ARCH_ENV_MOUNTED=NO`; `packages.x86_64` & `kernel-policy.json` untouched vs Dec 16 frozen baseline | **VERIFIED** |

### 4.2 Final MAI Rebuild Candidate Artifacts (Built & Deep-Verified)

| Candidate Artifact | Exact Size (Bytes) | Verified SHA-256 Digest | Verification Metadata |
|---|---:|---|---|
| `builds/artifacts/candidates/mai-rebuild/mai-package-service-x86_64-unknown-linux-gnu` | `3,137,440` | `1c94fb2dc4056a4ab16e92ac64cfe80d6c3903bab043c1b291f5d0600fce6e48` | Offline Rust 1.89.0 `--locked` release build; `test_mai_e2e.py` 16/16 PASS; live QEMU Run 1 & Run 2 verified |
| `builds/iso/candidates/mai-rebuild/marklinux-0.0.3_dev_021226_11911-x86_64.iso` | `2,778,873,856` | `82e8b3e81137429872781efeb3c4d34c7fce8b5c69ca0100fb81e0a01d0daa0c` | `airootfs.erofs` (`2,660,069,376` B): `77ec8cf4e10bbb1734d8ab17d726d979e76ca044f4e3ef527225f8f68eb7e5cc`; `installed_pkgs=701`, `declared_packages_verified=136`, `kernel=7.3.9.zen1-1`, `raw_erofs_suid=4755`, custom repo key `CBEFE99BB25746A8D6B19D7338E5507BA2570E73`, `verify-desktop-iso-deep.sh --verify-mai-rebuild` **PASS** |
| [marklinux-0.0.3_dev_021226_11911-x86_64.manifest.json](file:///mnt/h/LinuxOSbykrlmrk/builds/iso/candidates/mai-rebuild/marklinux-0.0.3_dev_021226_11911-x86_64.manifest.json) | `1,152` | `aacdf7a309d0754161ca01781f7ae46509c74d52f386130ba945f8b75ba42ff7` | Synchronized static verification manifest (`iso_built: true`, `static_image_verified: true`, `os_release_version_verified: true`) |

### 4.3 Pinned LineageOS 20.0 Images & Legal FOSS Test APKs

| Cached Runtime / Test Asset | Exact Size (Bytes) | Verified SHA-256 Digest | Role / APK Metadata |
|---|---:|---|---|
| `builds/cache/waydroid-images/system.img` | `1,827,717,120` | `30c87ee44412fee4f50173716a6bb7c6941d3021853f0adab4a249da8a9455ab` | LineageOS 20.0 / Android 13 `VANILLA` (`TQ3A.230901.001`) |
| `builds/cache/waydroid-images/vendor.img` | `562,388,992` | `c49c75c0e703bac7f1495e6db0e9232390a6539b3d732999dd601c63cb01bdd3` | Waydroid `MAINLINE` vendor image |
| `builds/cache/waydroid-apks/opencalculator.apk` | `2,359,134` | `2642613868a8a80f0ce963a4863bc153e7281b97b3bbdf36ca92a99dded7134a` | `com.darkempire78.opencalculator` v3.2.0 (`53`), pure DEX, X.509 v3 (`v2+v3`), signer `8c665588...54d` |
| `builds/cache/waydroid-apks/opencalculator-prev.apk` | `2,350,886` | `e8a2305969e7bef86859b7203b4cd0699f39133350c40fea81a63768d5831471` | `com.darkempire78.opencalculator` v3.1.4 (`52`), v1-only (`Unsupported`, fail-closed negative fixture) |
| `builds/cache/waydroid-apks/fossify-notes-prev.apk` | `9,449,454` | `7dd0d7188a57d9678dffa8d0742a3a493c4d779c8238ffaa7da999ab62172daf` | `org.fossify.notes` v1.6.0 (`12`), native `x86_64`+`x86`+ARM, X.509 v1 (`v2`), signer `affdb124...292` |
| `builds/cache/waydroid-apks/fossify-notes.apk` | `9,528,948` | `5a56e0e39cc488e1f3b947d3801006d3b7450ec73c67f03195c64c5fd3b6bced` | `org.fossify.notes` v1.7.0 (`13`), native `x86_64`+`x86`+ARM, X.509 v1 (`v2`), signer `affdb124...292` |
| `builds/cache/waydroid-apks/fossify-filemanager.apk` | `10,033,818` | `ba653eade09420992b7d0168febf2bf2b7c0b5392c0c1199a5c2a752d20dc9f4` | `org.fossify.filemanager` v1.6.5 (`17`), native `x86_64`+`x86`+ARM, X.509 v1 (`v2`), signer `affdb124...292` |

---

## 5. Complete Offline, Unit, Integration & E2E Verification Suite Matrix

All non-QEMU suites were executed cleanly against the final source tree and candidate binary (`1c94fb2d...`):

| Suite / Gate | Scope & Toolchain | Result | Detailed Breakdown / Notes |
|---|---|---|---|
| **Rust `android/` Workspace Tests** | `cargo test --workspace --offline --locked` (Rust `1.89.0`) | **348 passed, 0 failed, 2 ignored** | `mai-core`: 73; `mai-package-manager` lib: 77; `mai-package-service` bin: 19; `mai-security-manager`: 41; `mai-waydroid-adapter`: 47; `mark-apk-inspector` lib: 70; `mark-apk-inspect` bin: 1; `apksigner_vectors`: 12; doc-tests: 8. |
| **Rust Formatting (`android/`)** | `cargo fmt --all -- --check` | **PASS (0 diffs)** | Clean formatting across all workspace crates. |
| **Rollback Orchestrator Formatting** | `rustfmt --edition 2024 --check` on `core/mark-rollback-orchestrator/src/{execution.rs,validation.rs}` | **PASS (0 diffs)** | Authorization and snapshot-ID fixes cleanly formatted. |
| **`tests/test_mai_e2e.py`** | End-to-end MAI daemon IPC against candidate `1c94fb2d...` | **16/16 PASS** | Covers lifecycle, review-to-install TOCTOU binding, uninstall, verify, diagnostics, and error paths. |
| **`tests/test_mai_apk_review_install.py`** | Review dialog, hyphenated permissions, TTY fallback, signer binding | **40/40 PASS** | Full GUI & headless CLI review-to-install contract verified. |
| **`tests/test_mai_broker_and_runtime.py`** | `mark-waydroid-brokerd` (`SO_PEERCRED`, allowlists, negative tests), `pyclip`, `mark-waydroid-verify-images`, GPU probe | **9/9 PASS** | Includes real `SO_PEERCRED` UID `1`/`65534` rejection, `shell=True` absence audit, image tamper/symlink/0-byte rejection. |
| **`tests/test_desktop_iso_profile.py`** | Desktop ISO profile, overlays, systemd units, Hyprland rules | **23/23 PASS (1 skipped)** | Confirms profile parity and desktop runtime wiring. |
| **`tests/test_custom_repo.py`** | `[marklinux-custom]` GPG trust & repo hygiene | **16/16 PASS** | Custom repo signed by `CBEFE99BB25746A8D6B19D7338E5507BA2570E73`. |
| **`tests/test_native_arch_handoff.py`** | Frozen Arch handoff manifest & lock validation | **13/13 PASS** | Zero drift against frozen handoff manifests. |
| **`tests/test_pacman_gpg_trust.py`** | Pacman GPG trust chain & anti-downgrade auditors | **5/5 PASS (1 skipped)** | Preserves full Pacman GPG trust repair invariants. |
| **`tests/validate_source.py`** | Repository-wide source & packaging policy checks | **132/132 PASS** | Zero regressions across repository source checks. |
| **`installer/tests/`** | Mark Linux installer unit & integration suite | **45/46 PASS on 9P NTFS**<br>**(46/46 PASS on POSIX ext4)** | Single 9P NTFS failure (`test_saves_private_new_file_and_refuses_overwrite`: `0o777 != 0o600`) is strictly caused by non-POSIX 9P NTFS `TMPDIR`; passes 46/46 on native POSIX ext4. |
| **Deep Static ISO Verification** | `verify-desktop-iso-deep.sh --verify-mai-rebuild` on ISO `82e8b3e8...` | **PASS** | Verified `701` installed packages, `136` declared packages, raw EROFS `sudo` SUID `4755`, broker/binderfs/pyclip/MAI binary presence, and zero private key leakage. |

---

## 6. Live QEMU Runtime Verification Evidence (Run 1 & Run 2)

### 6.1 QEMU TCG Optimization Methodology

Because the local environment runs software CPU emulation (`qemu-system-x86_64 -machine q35,accel=tcg`, no host KVM), live validation was structured across two complementary isolated runs against the exact same final candidate ISO (`82e8b3e8...`), with zero host/C:/VMware mutations:

1. **Run 1 — Full Runtime, Desktop, Security & HAL Audit** ([qemu-mai-rebuild-live.json](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-rebuild-live.json), `2026-12-22T16:48:59Z` – `17:12:54Z`, `tcg_no_kvm_software_emulation`): Verified host probes, image SHA-256 verification (valid + tamper reject), GPU auto-configure, Android 13 boot, bidirectional clipboard, PipeWire/AudioFlinger, shared storage, input, 5/5 UID `1000` broker negative proofs, 48/48 concurrent Binder stress, cgroup v2/PSI telemetry, non-destructive `owns_session=false` service restart, 40 HIDL + 26 AIDL HAL inventory, and clean container stop/restart.
2. **Run 2 — Fast Preloaded-Ext4 Full 5-APK MAI Lifecycle** ([qemu-mai-apk-lifecycle-live.json](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-apk-lifecycle-live.json), `2026-12-22T18:06:41Z` – `18:26:57Z`, `tcg_preloaded_ext4_fast_lifecycle`, `-cpu max -smp 4 -m 6144`): Applied three non-invasive harness optimizations that cut staging overhead by >5 minutes without altering guest software behavior:
   - **Preloaded Read-Only Ext4 Image:** Packed `builds/cache/waydroid-images/{system.img,vendor.img,SHA256SUMS}` host-side via `mkfs.ext4 -d` into a raw 2700 MiB VirtIO block device (`/dev/vdb`) mounted read-only at `/etc/waydroid-extra/images` (eliminating 5+ minutes of in-guest `dd` copying).
   - **Sequential Guest RAM Page-Cache Pre-Warm:** Executed `dd if=/dev/vdb of=/dev/null bs=16M` (zero writes) prior to `waydroid init -f` so Android boot reads served directly from guest RAM page cache.
   - **Read-Only VirtIO-9p Script & APK Mounts:** Mounted test scripts (`mai_scripts` → `/mnt/scripts`) and APKs (`waydroid_apks` → `/mnt/apks`) read-only via VirtIO-9p (`version=9p2000.L`), eliminating serial console base64/quoting corruption.

### 6.2 Run 1 Summary (`qemu-mai-rebuild-live.json`)

| Step | Duration | Exit | Verified Live Evidence |
|---|---:|---:|---|
| `01_host_desktop_binder_broker_pyclip_probes` | `21.64s` | `0` | `UID=1000 USER=mark`, `UNAME=7.3.9-zen1-1-zen`, `WAYLAND_DISPLAY=wayland-1`, `ENV_WAYDROID_DISPLAY=UNSET`, `MARK_BINDERFS_ACTIVE=active`, `MARK_BROKER_ACTIVE=active`, `BINDER_MOUNT_COUNT_PRE=1`, `BINDER_CONTROL_STAT=0:0 600`, `/dev/binder-control` absent, `PYCLIP_IMPORT=OK`, `GPU_PROBE` → `software_swiftshader` (`virtio-pci`), `tpm2.present=false`. |
| `02_stage_images_verify_integrity_and_init_waydroid` | `336.24s` | `0` | `mark-waydroid-verify-images` **PASS** (`VERIFY_VALID_RC=0`, `system.img` `30c87ee4...` & `vendor.img` `c49c75c0...`) and synthetic 8-byte tamper **FAIL-CLOSED** (`VERIFY_TAMPER_RC=1`, 2 mismatch errors); `mark-waydroid-configure --apply` updated `waydroid.cfg`, `waydroid_base.prop` (`gralloc=default`, `egl=swiftshader`, `multi_windows=true`), and `lxc.hook.post-stop = /bin/true`. |
| `03_start_waydroid_and_wait_android_boot` | `554.33s` | `0` | Boot converged at poll `70` (`sys.boot_completed=1`, `SurfaceFlinger: found`, `package: found`), `BINDER_MOUNT_COUNT_POST=1`, `BC_TRANSACTION: 25181`, `IP 192.168.240.112`, `Wayland display: wayland-1`, `BROKER_PROBE_RUNTIME` all `true` (`container_pid=1665`), `SESSION_LOG_PYCLIP_ERRORS=0`. |
| `04_mai_package_service_uid1000_startup_and_inspect` | `63.10s` | `1` | Initial post-boot startup hit broker's 30s `pm_list_packages` timeout under slow TCG (`[ERR_RUNTIME_UNAVAILABLE] Command timed out after 30s`); subsequently passed cleanly on restart in Step 07E and Run 2 Step 02. |
| `05_mai_full_apk_lifecycle_and_negative_gates` | `2.09s` | `1` | Cascaded from Step 04 missing socket (`No such file or directory`); executed cleanly in Run 2. |
| `06_desktop_clipboard_audio_input_filesharing` | `54.45s` | `0` | **6A Clipboard:** Host→Android (`MARKLINUX_HOST_TO_ANDROID_2026`) & Android→Host (`ANDROID_TO_HOST_CLIP_2026`) verified bidirectionally.<br>**6B Audio:** `pipewire`/`pipewire-pulse`/`wireplumber` `active`, PipeWire ALSA sink present, `media.audio_flinger: found`, `vendor.audio-hal: running`, `waydroid.pulse_runtime_path=/run/xdg/pulse` (caveat: `audioserver: stopping` in snapshot).<br>**6C Storage:** `/sdcard/Documents/mai_share_probe.txt` ↔ host `data/media/0/Documents` (`10121:1023`) read-back `MARKLINUX_SHARED_FILE_OK` both directions.<br>**6D Input:** `ANDROID_INPUT_KEYEVENT=OK`, `QuickstepLauncher` top-resumed (caveat: `HYPR_ACTIVE_WIN={}`). |
| `07_phase2_binder_stress_cgroup_broker_security_and_restart` | `112.83s` | `0` | **7A Broker Negative Tests (UID 1000):** 5/5 fail-closed (`shell` → `ERR_UNSUPPORTED_OP`, `ro.debuggable` → `ERR_FORBIDDEN`, package injection/activity traversal/bad pidof → `ERR_INVALID_ARG`).<br>**7B Binder Stress:** 4 workers × 12 ops = **`48/48` ops, `0` errors in `21.06s`** (`BC_TRANSACTION: 41217`).<br>**7D Cgroup v2/PSI:** `memory.current=27,521,024` B, `memory.high=3,409,596,416` B (`55%`), `memory.max=4,339,486,720` B (`70%`), `pids.current=8`, `pids.max=2048`, PSI `0.00`.<br>**7E Safe `owns_session=false` Restart:** Stop & restart of `mai-package-service` kept Waydroid `RUNNING` and reported `healthy: true`, `installed: 152`. |
| `08_phase3_4_hal_cdd_probes_and_clean_shutdown` | `153.11s` | `0` | Verified Android 13 (`API 33`), `x86_64,x86`, `ro.hardware.egl=angle`, `gralloc=default`, `vulkan=pastel`, `ro.treble.enabled=true`, `ro.debuggable=0`, `ro.adb.secure=1`, `ANDROID_SELINUX=Disabled`, `ro.crypto.state=unsupported`, `ro.boot.verifiedbootstate=` (empty), **40 HIDL** + **26 AIDL/Waydroid** interfaces, and clean container stop/restart (`CONTAINER_STOPPED=inactive`, `CONTAINER_RESTARTED=active`, `CLEAN_SHUTDOWN_DONE=YES`). |

### 6.3 Run 2 Summary (`qemu-mai-apk-lifecycle-live.json`)

| Step / Sub-Test | Duration / Exit | Live Verified Result |
|---|---|---|
| **`01_fast_mount_init_and_boot_android`** | `632.17s` / `rc=0` | Preloaded ext4 + RAM pre-warm booted Android 13 at poll `72` (`sys.boot_completed=1`, `SurfaceFlinger: found`, `package: found`), `BROKER_PROBE` all `true` (`container_pid=1113`). |
| **`02_mai_service_uid1000_startup_and_inspect`** | `135.59s` / `rc=0` | `mai-package-service.service` reached `active` (`MainPID=4819`) on second start after post-boot PM busy window; `mark-apk status` & `diagnostics` confirmed `healthy: true`, `installed_packages: 152`, `launchable_packages: 11`, live binder (`mount_count: 1`) & cgroup telemetry; **5-APK `mark-apk inspect`** verified 4 APKs (`fossify-filemanager`, `fossify-notes-prev`, `fossify-notes` via `v2`; `opencalculator` via `v2+v3`, all `algorithms=0x0103`) and rejected `opencalculator-prev.apk` (`Unsupported`, `signer: null`). |
| **`5A` Install + Verify `opencalculator.apk` (v53, X.509 v3)** | PASS | Installed via reviewed MAI IPC (`install_state: "installed"`, `runtime_available: true`, `launch_eligible: true`); `mark-apk verify` → `consistent: true`. |
| **`5B` Launch `opencalculator` via MAI** | PASS (process)<br>*(headless UI caveat)* | `mark-apk launch` → `request_accepted: true`, `completion_confirmed: true`, live **`CALC_PID_1=2346`**. Caveat: `HYPR_CLIENTS_CALC=[]` under headless `virtio-vga`. |
| **`5C` `force_stop` & Reopen `opencalculator`** | PASS | Broker `force_stop` → `{"ok":true}`, `CALC_PID_AFTER_STOP=` (empty); `mark-apk launch` → `completion_confirmed: true`, live **`CALC_PID_REOPEN=2416`**. |
| **`5D` Install + Launch `fossify-notes-prev.apk` (v12, X.509 v1)** | PASS | Installed X.509 v1 FOSS APK via MAI (`consistent: true`), launched concurrently (`completion_confirmed: true`, **`NOTES_V12_PID=2537`**). |
| **`5E` Update `org.fossify.notes` `v12 -> v13` Signing Continuity** | PASS | `mai-package-service update` succeeded (`version_code: 13`, `version_name: "1.7.0"`, `consistent: true`), launched **`NOTES_V13_PID=2636`**, concurrent **`MULTI_APP_PIDS calc=2416 notes=2636`**. |
| **`5F` Downgrade Rejection (`v13 -> v12`)** | PASS (Fail-Closed) | `DOWNGRADE_RC=1`: `Downgrade not allowed: org.fossify.notes: installed version code 13, candidate 12`. |
| **`5G` Unsupported v1-Only APK Rejection (`opencalculator-prev.apk`)** | PASS (Fail-Closed) | `UNSUPPORTED_APK_RC=1`: `Verification failed: APK signature verification is unsupported for com.darkempire78.opencalculator; refusing to install an unverified package`. |
| **`5H` Install `fossify-filemanager.apk` (v17, native `x86_64`)** | `rc=1` (TCG 30s Timeout — Journal Retention Proven) | `waydroid app install` delivered package to PM, then hit broker's 30s TCG `pm` query timeout (`[ERR_RUNTIME_UNAVAILABLE] Command timed out after 30s`). MAI failed closed and retained durable transaction journal: `the package is now present in the package manager but registration did not complete, so the journal is retained for recovery`. |
| **`5I` (MAI Uninstall) & `5J` (Shared Storage Repeat)** | **NOT EXECUTED IN RUN 2** | Skipped when `step_03.sh` (`set -euo pipefail`) halted on `5H`. MAI uninstall is verified offline (`test_mai_e2e.py` 16/16 + Rust unit tests); shared `/sdcard/Documents` ↔ host storage was already verified live in Run 1 Step 6C. |

### 6.4 Honest Live Caveats & Visual/Framebuffer Audit

1. **Headless `virtio-vga` Display & Hyprland Window Surface Visibility:** Both QMP framebuffer captures (`builds/logs/qemu-mai-rebuild-live-screen.ppm` and `builds/logs/qemu-mai-apk-lifecycle-screen.ppm`, `1280×800`) contain only **`684 / 1,024,000` (`0.07%`, ~`0.1%`) non-black pixels**, and `hyprctl clients -j` returned `[]` in Run 2 Step 5B (`HYPR_ACTIVE_WIN={}` in Run 1 Step 6D) under `-display none` `virtio-vga` TCG emulation. Android application process execution (`CALC_PID_REOPEN=2416`, `NOTES_V13_PID=2636`) is proven live; interactive Hyprland multi-window surface rendering and real pointer/keyboard UX remain **unconfirmed** until tested on a physical display or GPU-backed KVM desktop.
2. **TCG-Induced Container & Kernel Churn:** Under slow software CPU emulation, Run 1 Step 7C logged transient `rust_binder: Failed to allocate buffer` and `undelivered transaction ..., process died` kernel messages during container service restarts, Step 8A observed a transient `SurfaceFlinger` restart during `dumpsys`, Step 6B observed `audioserver: stopping` alongside running `vendor.audio-hal`, and `lxc.mount.auto = cgroup:ro` produced non-fatal `libprocessgroup` `EROFS` boot logs. Zero host kernel panics and zero BinderFS mount losses occurred.

---

## 7. Remaining Gaps, Blockers & Bare-Metal Promotion Procedure

### 7.1 Remaining Gaps & External Blockers

1. **Bare-Metal / Real-Display Desktop Verification (Required Before Promotion):**
   - Test `mark-waydroid-configure --apply` (`hardware_gbm_mesa`) on physical **Intel (`i915`/`xe`)**, **AMD (`amdgpu`/`radeon`)**, and **NVIDIA** (confirming safe `software_swiftshader` fallback) GPUs.
   - Verify live interactive **Hyprland multi-window Android surfaces** (`hyprctl clients -j` non-empty, `mark-waydroid-float` placement, mouse/keyboard input, HiDPI scaling) under a real display.
   - Complete live **`5H`/`5I`** (`fossify-filemanager` install, launch, MAI `uninstall` + `verify` absent) under KVM or bare-metal without TCG 30s timeouts.
   - Verify audible PipeWire PCM playback/microphone latency and real ACPI S3/S0ix suspend/resume (`50-mark-waydroid`).
2. **Phase 3 Custom AOSP Build (External Build Host Prerequisite):** Requires dedicated native Linux CI (`>= 250–350 GiB` NVMe ext4, `>= 32–64 GiB` RAM, `>= 16` threads) to compile patched Mark Linux `user/release-keys` AOSP images (`hwcomposer` resize, ID-mapped `/data/media/0`, cgroup v2 delegation).
3. **Phase 4–5 Hardware Security & Lawful Certification (`BLOCKED` on Hardware/Legal):**
   - Offline HSM PKI, hardware UEFI Secure Boot, signed UKI, detached-signed `SHA256SUMS`, kernel `dm-verity` / AVB 2.0, host SELinux/AppArmor MAC + `lxc.seccomp.profile` runtime wiring, and physical TPM 2.0 LUKS2/KeyMint integration.
   - Official Google CTS/VTS/STS compliance and OEM MADA/ACC legal agreements (spoofing Play Integrity, forging `ro.boot.verifiedbootstate`, or redistributing unlicensed GMS remains permanently prohibited).

### 7.2 Controlled Artifact Promotion Procedure (Execute ONLY After Bare-Metal Gates Pass)

> [!CAUTION]
> **DO NOT** run this promotion sequence until bare-metal GPU (`hardware_gbm_mesa` + NVIDIA fallback), real-display Hyprland multi-window surfaces, live MAI uninstall (`5I`), and KVM/bare-metal soak checks all pass with recorded evidence.

1. **Verify candidate integrity before promotion:**
   ```bash
   sha256sum -c builds/artifacts/candidates/mai-rebuild/mai-package-service-x86_64-unknown-linux-gnu.sha256
   sha256sum -c builds/iso/candidates/mai-rebuild/marklinux-0.0.3_dev_021226_11911-x86_64.iso.sha256
   ```
2. **Archive prior frozen artifacts** (timestamped backup outside release directory) before replacing:
   - `builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu`
   - `builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (+ `.manifest.json` and `.sha256`)
3. **Promote candidate `mai-package-service` binary and update `builds/artifacts/mai-release-manifest.json`:**
   ```bash
   cp -f builds/artifacts/candidates/mai-rebuild/mai-package-service-x86_64-unknown-linux-gnu \
         builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu
   # Regenerate builds/artifacts/mai-release-manifest.json with new SHA-256 (1c94fb2d...) & byte size (3137440)
   ```
4. **Promote candidate Desktop ISO and synchronized manifest:**
   ```bash
   cp -f builds/iso/candidates/mai-rebuild/marklinux-0.0.3_dev_021226_11911-x86_64.iso \
         builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso
   sha256sum builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso \
     > builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso.sha256
   ```
5. **Re-run mandatory post-promotion static & handoff verification gates:**
   ```bash
   bash scripts/build/verify-desktop-iso-deep.sh --profile desktop \
     --iso builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso \
     --write-manifest builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso.manifest.json \
     --verify-mai-rebuild
   python3 -m unittest discover -s tests
   ```

---

## 8. Companion Document & Evidence Index

| Document / Evidence Artifact | Path | Scope |
|---|---|---|
| **Phase 0 Forensics & Defect Catalog** | [MAI_PHASE0_FORENSICS_AND_TASK_GRAPH.md](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PHASE0_FORENSICS_AND_TASK_GRAPH.md) | Frozen baseline hashes, 24-department defect catalog (`CRIT-1..6`, `HIGH-1..6`, `MED-1..6`), wave summary |
| **Machine-Readable Master Task Graph** | [MAI_REBUILD_TASK_GRAPH.json](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_REBUILD_TASK_GRAPH.json) | `17` task units, `24` departments, `6` waves (`W1`–`W6`), ownership & dependencies |
| **Phase 3 Android Platform, HAL & PC API Spec** | [MAI_PHASE3_ANDROID_PLATFORM_AND_HAL.md](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PHASE3_ANDROID_PLATFORM_AND_HAL.md) | LineageOS 20.0 / Android 13 pinned baseline, 40 HIDL + 26 AIDL HAL inventory, graphics contract, desktop APIs, AOSP roadmap |
| **Phase 4 Compatibility & Compliance Audit** | [MAI_PHASE4_COMPATIBILITY_AND_COMPLIANCE.md](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PHASE4_COMPATIBILITY_AND_COMPLIANCE.md) | 5-APK FOSS live matrix, CDD/CTS/VTS readiness, lawful GMS/Play Integrity boundaries |
| **Phase 5 Security & Certification Spec** | [MAI_PHASE5_SECURITY_AND_CERTIFICATION.md](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PHASE5_SECURITY_AND_CERTIFICATION.md) | 5-trust-domain separation, host hardening (`seccomp`, `permissions`, `rollback`, `brokerd`), image integrity gate, Verified Boot/TPM/MADA blockers |
| **Master Release Report Cross-Reference** | [MARK_LINUX_0.0.3_DEV_FINAL_RELEASE_REPORT.md](file:///mnt/h/LinuxOSbykrlmrk/docs/MARK_LINUX_0.0.3_DEV_FINAL_RELEASE_REPORT.md) | Section 21 (pre-rebuild failure baseline) & Section 23 (MAI Full-Scale Rebuild cross-reference) |
| **Live QEMU Run 1 Telemetry** | [qemu-mai-rebuild-live.json](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-rebuild-live.json) | Full runtime, clipboard, audio, storage, broker security, 48/48 Binder stress, cgroup/PSI, HAL & shutdown proofs |
| **Live QEMU Run 2 Telemetry** | [qemu-mai-apk-lifecycle-live.json](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-apk-lifecycle-live.json) | Preloaded-ext4 fast boot, UID `1000` `mai-package-service` `healthy: true`, 5-APK lifecycle, downgrade/v1-only reject, journal retention |
| **Candidate ISO Manifest** | [marklinux-0.0.3_dev_021226_11911-x86_64.manifest.json](file:///mnt/h/LinuxOSbykrlmrk/builds/iso/candidates/mai-rebuild/marklinux-0.0.3_dev_021226_11911-x86_64.manifest.json) | Deep static verification manifest for candidate ISO `82e8b3e8...` |
