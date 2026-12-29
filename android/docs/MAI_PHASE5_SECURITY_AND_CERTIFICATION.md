# Mark Linux `0.0.3_dev` — MAI Phase 5: Security Architecture, Host Hardening, Image Integrity & Certification Readiness

**Release Identity:** `VERSION=0.0.3_dev`, `BUILD_ID=021226_11911`  
**Task Scope:** Phase 5 (`T5-01`) — Five-Trust-Domain Separation, Host Hardening Verification, Cryptographic Image Integrity Gate, Hardware Security / TPM 2.0 / Verified Boot Audit, and Lawful Certification Prerequisites  
**Candidate ISO Evaluated:** `builds/iso/candidates/mai-rebuild/marklinux-0.0.3_dev_021226_11911-x86_64.iso`  
**Live Runtime Evidence:** [qemu-mai-rebuild-live.json](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-rebuild-live.json) (`2026-12-22T15:56:22Z` – `2026-12-22T16:18:46Z`, `tcg_no_kvm_software_emulation`)  
**Phase 5 Classification:** **`PARTIAL`** (Software trust-domain separation, host hardening, least-privilege broker enforcement, and SHA-256 image integrity gate **VERIFIED**; hardware UEFI Secure Boot, TPM 2.0 attestation, dm-verity/AVB 2.0, kernel SELinux/AppArmor MAC enforcement, and Google MADA/CTS/Play Integrity certification **`BLOCKED`** on external hardware and legal prerequisites)

---

## 1. Five-Trust-Domain Security Architecture

Mark Android Integration (MAI) enforces a strict five-domain privilege separation model so unprivileged desktop apps and user-space MAI services never obtain raw root privileges or arbitrary container shell execution, while Android application workloads remain isolated behind Linux namespaces, cgroup v2 ceilings, single-mount BinderFS, and host-side cryptographic APK verification.

```mermaid
flowchart TD
    D1["Domain 1: Mark Linux Host OS & Kernel (7.3.9-zen1-1-zen) — EROFS, Rust Binder, cgroup v2, LVM rollback auth"]
    D2["Domain 2: Per-User MAI Package Service (UID 1000) — 0700/0600 socket, SO_PEERCRED, O_NOFOLLOW, review gate"]
    D3["Domain 3: Least-Privilege Root Broker (mark-waydroid-brokerd) — SO_PEERCRED, 10 ops, 25 props, zero shell=True"]
    D4["Domain 4: LXC Android 13 Container (waydroid-container.service) — 55%/70% RAM, 2048 tasks, single BinderFS"]
    D5["Domain 5: Android App UIDs & APK Crypto Gate — Per-app UIDs (u0_a*) + Pure-Rust X.509 v1/v2/v3 APK verifier"]

    D2 -->|"AF_UNIX broker.sock (SO_PEERCRED + JSON allowlist)"| D3
    D3 -->|"Fixed-argv lxc-attach / waydroid shell -- (zero shell=True)"| D4
    D4 -->|"Host kernel isolation, cgroup v2 & BinderFS"| D1
    D2 -->|"Pre-install O_NOFOLLOW + APK v2/v3 X.509 gate"| D5
    D5 -->|"Isolated Android UIDs & PackageManager grants"| D4
```

### 1.1 Trust-Domain Summary Matrix

| Domain | Security Boundary & Identity | Enforcement Mechanisms (Code-Verified) | Live QEMU Evidence ([qemu-mai-rebuild-live.json](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-rebuild-live.json)) |
|---|---|---|---|
| **Domain 1** | **Mark Linux Host OS & Kernel** (`root` / Ring 0) | Kernel `7.3.9-zen1-1-zen` (`CONFIG_ANDROID_BINDER_IPC_RUST=y`, `CONFIG_SECCOMP=y`, `CONFIG_SECCOMP_FILTER=y`, `CONFIG_MEMCG=y`, `CONFIG_PSI=y`, `CONFIG_USER_NS=y`); read-only LZMA EROFS live image; fail-closed LVM rollback authorization (`mark-vg` only). | Step 01: `UNAME=7.3.9-zen1-1-zen`, unprivileged desktop `UID=1000 USER=mark`, Hyprland `WAYLAND_DISPLAY=wayland-1`. |
| **Domain 2** | **Per-User MAI Package Service** (`UID 1000`, `mai-package-service.service`) | Systemd user unit (`Type=notify`, `UMask=0077`); private `$XDG_RUNTIME_DIR/mai` (`0700`) and `package-service.sock` (`0600`); kernel `SO_PEERCRED` exact-UID check (`unauthorized_peer`); `O_NOFOLLOW` on instance lock, transaction journals, APK reads, and permission store. Zero root/sudo usage. | Step 04: `MAI_UNIT_ACTIVE=active`, `MAI_UNIT_MAINPID=4867`, `state_dir=/home/mark/.local/state/mai`, `permission_grants_owner="android_package_manager"`. |
| **Domain 3** | **Least-Privilege Root Broker** (`mark-waydroid-brokerd` / `mark-waydroid-broker.service`) | Systemd hardening (`RestrictAddressFamilies=AF_UNIX`, `ProtectHome=yes`, `PrivateTmp=yes`, `ProtectKernelModules=yes`, `ProtectKernelTunables=yes`); kernel `SO_PEERCRED` UID gate; 10 fixed-argv allowlisted ops; 25-key `get_prop` allowlist; zero `shell=True` / `sh -c`; `4096`-byte request cap; 16-conn semaphore; `O_NOFOLLOW` sysfs/proc reads. | Step 01: `MARK_BROKER_ACTIVE=active`, socket `/run/mark-waydroid-broker/broker.sock` live. Step 07A: 5/5 UID 1000 negative security tests rejected fail-closed. |
| **Domain 4** | **LXC Android 13 Container** (`waydroid-container.service`) | Android 13 / API 33 (`LineageOS 20.0`) inside LXC namespaces; systemd cgroup v2 limits (`MemoryHigh=55%`, `MemoryMax=70%`, `TasksMax=2048`, `OOMPolicy=stop`, `Delegate=yes`); single-mount `/dev/binderfs` (`stats=global`) with `/dev/binderfs/binder-control` `0600 root:root` (never linked into `/dev/`). | Step 01/03/07: `BINDER_MOUNT_COUNT_PRE=1`, `BINDER_MOUNT_COUNT_POST=1`, `BINDER_CONTROL_STAT=0:0 600`, `/dev/binder-control` absent; live cgroup `memory_high_bytes=3409596416`, `memory_max_bytes=4339486720`, `pids_max=2048`. |
| **Domain 5** | **Android Application UIDs & APK Crypto Gate** (`u0_a*` + `mark-apk-inspector`) | Per-app Android Linux UIDs and Android PackageManager permission grants inside container; host pre-install pure-Rust ASN.1 DER X.509 v1/v2/v3 parser + `ring` APK Signature Scheme v2/v3 verifier + review-to-install `reviewed_sha256` / `reviewed_signer_sha256` TOCTOU binding. | Step 04: 5 real FOSS APKs inspected live — 4 `Verified` (`v2` and `v2+v3`, `algorithms=0x0103`), 1 `Unsupported` (`opencalculator-prev.apk`, `signer: null`, fail-closed). |

---

### 1.2 Detailed Per-Domain Controls

#### Domain 1 — Mark Linux Host OS & Kernel (`7.3.9-zen1-1-zen`)
- **Kernel baseline:** Live QEMU Step 01 booted `7.3.9-zen1-1-zen` (Arch `linux-zen` family; kernel policy audited in [kernel-policy.json](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/kernel-policy.json#L40-L63) with built-in Rust Binder `CONFIG_ANDROID_BINDER_IPC_RUST=y`, `CONFIG_SECCOMP=y`, `CONFIG_SECCOMP_FILTER=y`, `CONFIG_MEMCG=y`, `CONFIG_PSI=y`, `CONFIG_USER_NS=y`, `CONFIG_USER_NS_UNPRIVILEGED=y`).
- **Live ISO rootfs immutability:** Built as read-only LZMA-compressed EROFS (`airootfs_image_type="erofs"`, `-zlzma,109 -E ztailpacking`) per [profiledef.sh](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/profiledef.sh#L12-L13).
- **Host storage rollback protection:** [execution.rs](file:///mnt/h/LinuxOSbykrlmrk/core/mark-rollback-orchestrator/src/execution.rs#L25-L124) and [validation.rs](file:///mnt/h/LinuxOSbykrlmrk/core/mark-rollback-orchestrator/src/validation.rs#L141-L188) gate LVM thin snapshot rollbacks to the approved `mark-vg` volume group with fail-closed authorization token checks and deterministic snapshot identity verification.
- **Unprivileged host desktop session:** Interactive Wayland/Hyprland session executes strictly as `UID=1000` (`mark`), with no setuid MAI binaries.

#### Domain 2 — Per-User MAI Package Service (`UID 1000`)
- **Systemd user unit:** [mai-package-service.service](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/lib/systemd/user/mai-package-service.service#L1-L19) runs as the logged-in user with `Type=notify`, `UMask=0077`, `TimeoutStartSec=180`, `TimeoutStopSec=30`, `KillSignal=SIGINT`, and `KillMode=mixed`.
- **Private runtime directory & socket modes:** In [mai-package-service.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-package-manager/src/bin/mai-package-service.rs#L915-L975), the daemon verifies `$XDG_RUNTIME_DIR/mai` is a real (non-symlink) directory owned by `geteuid()`, enforces directory mode `0700`, acquires `$XDG_RUNTIME_DIR/mai/package-service.lock` using `mode(0o600)` + `libc::O_NOFOLLOW` ([lines 189–219](file:///mnt/h/LinuxOSbykrlmrk/android/mai-package-manager/src/bin/mai-package-service.rs#L189-L219)), and secures `$XDG_RUNTIME_DIR/mai/package-service.sock` to mode `0600` ([line 962](file:///mnt/h/LinuxOSbykrlmrk/android/mai-package-manager/src/bin/mai-package-service.rs#L962)). Abstract Unix sockets are blocked unless `MAI_ALLOW_TEST_ABSTRACT_SOCKET=1` is set with a `mai-test-*` name ([lines 236–254](file:///mnt/h/LinuxOSbykrlmrk/android/mai-package-manager/src/bin/mai-package-service.rs#L236-L254)).
- **Kernel `SO_PEERCRED` peer authentication:** `handle_connection()` ([lines 644–685](file:///mnt/h/LinuxOSbykrlmrk/android/mai-package-manager/src/bin/mai-package-service.rs#L644-L685)) calls `stream.peer_cred()` and rejects any peer whose UID differs from `geteuid()` (or whose credentials cannot be retrieved) with `error.code = "unauthorized_peer"`.
- **Framing & symlink protections (`O_NOFOLLOW`):** Requests are bounded to `64 KiB` (`MAX_REQUEST_BYTES`), responses to `4 MiB` (`MAX_RESPONSE_BYTES`), and `request_id` to `128` printable ASCII bytes ([lines 25–29, 273–300](file:///mnt/h/LinuxOSbykrlmrk/android/mai-package-manager/src/bin/mai-package-service.rs#L25-L29)); `require_absolute_path()` rejects relative paths, `..` traversal, and control bytes. APK file ingestion in [apk_installer.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-package-manager/src/apk_installer.rs#L890-L950) checks `symlink_metadata`, opens with `libc::O_NOFOLLOW`, validates regular-file `fstat`, and enforces the `512 MiB` `MAX_APK_BYTES` ceiling. Transaction journals in [transaction.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-package-manager/src/transaction.rs#L1767-L1803) enforce `0700` directory mode and `0600` + `libc::O_NOFOLLOW` file creation.

#### Domain 3 — Least-Privilege Root Broker (`mark-waydroid-brokerd`)
Because Waydroid 1.6.3 requires `geteuid() == 0` for `waydroid shell`, Domain 2 never elevates to root. Instead, [broker.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-waydroid-adapter/src/broker.rs#L1-L393) sends single-line JSON requests over `/run/mark-waydroid-broker/broker.sock` to [mark-waydroid-brokerd](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd#L1-L1039).

- **Systemd service confinement ([mark-waydroid-broker.service](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/etc/systemd/system/mark-waydroid-broker.service#L1-L23)):**
  - `RestrictAddressFamilies=AF_UNIX` (no IPv4/IPv6/netlink/packet sockets)
  - `ProtectHome=yes` (cannot read or write `/home/*`)
  - `PrivateTmp=yes` (isolated private `/tmp` and `/var/tmp`)
  - `ProtectKernelModules=yes` and `ProtectKernelTunables=yes`
  - `RuntimeDirectory=mark-waydroid-broker` (`RuntimeDirectoryMode=0755`), `After=mark-binderfs.service`, `Wants=mark-binderfs.service`
  - `NoNewPrivileges=no` is intentionally retained only so the root broker can invoke LXC/Waydroid namespace attachment binaries (`lxc-attach` / `waydroid`).
- **Kernel `SO_PEERCRED` enforcement ([mark-waydroid-brokerd](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd#L156-L170), [L787-L805](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd#L787-L805)):**
  - Every connection is authenticated via `SO_PEERCRED` (`struct.Struct("iII")`) before reading any bytes.
  - Authorized peers: UID `0` (root), real desktop users (`uid >= 1000` and `uid < 65534` with a valid `pwd.getpwuid(uid)` entry whose username is not `nobody`), or explicit test-only `--allow-uid` entries. Daemon UIDs (`1..999`) and `nobody` (`65534`) are rejected with `ERR_FORBIDDEN`.
  - `prepare_socket_path()` ([lines 842–860](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd#L842-L860)) rejects `..` components, symlink parent directories, and symlinks or non-sockets at the socket path.
  - Protocol bounds: `MAX_REQUEST_BYTES = 4096`, `SOCKET_TIMEOUT_SECS = 10.0`, `MAX_CONCURRENT_CONNS = 16` (`ERR_BUSY` on saturation), `COMMAND_TIMEOUT_SECS = 30.0`, `AM_START_TIMEOUT_SECS = 35.0`, `MAX_SYSFS_READ_BYTES = 8192`.
- **Zero shell execution:** `run_fixed_argv()` ([lines 199–221](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd#L199-L221)) exclusively calls `subprocess.run(argv, shell=False, stdin=subprocess.DEVNULL, timeout=...)`. Neither `shell=True` nor `sh -c` appears anywhere in the daemon (enforced by automated test [test_mai_broker_and_runtime.py](file:///mnt/h/LinuxOSbykrlmrk/tests/test_mai_broker_and_runtime.py#L449-L452)).
- **10 allowlisted fixed-argv operations (`ALLOWED_OPS`, [lines 96–109](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd#L96-L109)):**
  1. `pm_list_packages` — `waydroid shell -- pm list packages --user 0 --show-versioncode`
  2. `pm_list_launcher_activities` — `waydroid shell -- pm query-activities --components --user 0 -a android.intent.action.MAIN -c android.intent.category.LAUNCHER`
  3. `pm_package_signer` — `waydroid shell -- dumpsys package <validated_pkg>` (extracts active signer SHA-256 while excluding `past signatures`)
  4. `probe_runtime` — checks binder char devices + `lxc-info`/`lxc-unfreeze` + direct `lxc-attach --clear-env` probes (`getprop sys.boot_completed`, `service check SurfaceFlinger`, `service check package`)
  5. `get_prop` — direct `lxc-attach --clear-env -- /system/bin/getprop <allowlisted_key>`
  6. `am_start` — `waydroid shell -- /system/bin/am start -W --user 0 -n <pkg>/<activity>` (or `/system/bin/monkey -p <pkg> ...`) + bounded `pidof` confirmation
  7. `pidof` — direct `lxc-attach --clear-env -- /system/bin/pidof <validated_pkg>`
  8. `force_stop` — `waydroid shell -- /system/bin/am force-stop --user 0 <validated_pkg>`
  9. `cgroup_stats` — `O_NOFOLLOW` bounded regular-file reads under `/sys/fs/cgroup/system.slice/waydroid-container.service`
  10. `binder_stats` — counts `/dev/binderfs` `binder` mounts in `/proc/self/mountinfo`, enumerates non-symlink `/dev/binderfs` entries, and performs `O_NOFOLLOW` bounded read of `binder_logs/stats`
- **Strict argument validation ([lines 54–56, 173–196](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd#L173-L196)):** Package names must match `^[A-Za-z][A-Za-z0-9_]*(\.[A-Za-z][A-Za-z0-9_]*)+$` (max 255 bytes, no control chars); activity components must match `^(?:\.?[A-Za-z_][A-Za-z0-9_$]*)(?:\.[A-Za-z_][A-Za-z0-9_$]*)*$` with `/` and `..` explicitly rejected.
- **25-key `get_prop` allowlist (`ALLOWED_PROPS`, [lines 66–94](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd#L66-L94), mirrored identically in `BROKER_GET_PROP_ALLOWLIST` in [broker.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-waydroid-adapter/src/broker.rs#L39-L65)):**
  - Boot & platform (8): `sys.boot_completed`, `dev.bootcomplete`, `ro.build.version.sdk`, `ro.build.version.release`, `ro.product.cpu.abi`, `ro.product.cpu.abilist`, `ro.product.model`, `ro.product.device`
  - Graphics HAL (4): `ro.hardware.gralloc`, `ro.hardware.egl`, `ro.hardware.vulkan`, `gralloc.gbm.device`
  - Init services (3): `init.svc.surfaceflinger`, `init.svc.zygote`, `init.svc.bootanim`
  - Waydroid runtime config (10): `persist.waydroid.multi_windows`, `persist.waydroid.width`, `persist.waydroid.height`, `persist.waydroid.cursor_on_subsurface`, `persist.waydroid.uevent`, `persist.waydroid.suspend`, `persist.waydroid.fake_touch`, `persist.waydroid.fake_wifi`, `persist.waydroid.height_padding`, `persist.waydroid.width_padding`

#### Domain 4 — LXC Android 13 Container, Cgroup v2 Containment & Single-Mount BinderFS
- **Systemd cgroup v2 containment ([10-marklinux.conf](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/etc/systemd/system/waydroid-container.service.d/10-marklinux.conf#L1-L15)):**
  - `After=mark-binderfs.service`, `Wants=mark-binderfs.service`, `Delegate=yes`
  - `MemoryAccounting=yes`, `CPUAccounting=yes`, `TasksAccounting=yes`
  - `MemoryHigh=55%`, `MemoryMax=70%`, `TasksMax=2048`, `OOMPolicy=stop`
  - Verified live in QEMU Step 07 via `cgroup_stats`: `cgroup_path=/sys/fs/cgroup/system.slice/waydroid-container.service`, `memory_current_bytes=31834112`, `memory_peak_bytes=33374208`, `memory_high_bytes=3409596416` (55%), `memory_max_bytes=4339486720` (70%), `pids_current=8`, `pids_max=2048`, and readable PSI `memory.pressure`.
  - LXC container configuration verified in Step 02 (`mark-waydroid-configure --apply`): `lxc.mount.auto = cgroup:ro sys:ro proc` and `lxc.hook.post-stop = /bin/true`.
- **Single-mount BinderFS & `binder-control` hardening ([mark-binderfs-setup](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-binderfs-setup#L1-L94), [mark-binderfs.service](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/etc/systemd/system/mark-binderfs.service#L1-L14)):**
  - Mounts `/dev/binderfs` exactly once with `-o stats=global` (falling back to default mount options only if rejected) and pre-allocates `anbox-binder`, `anbox-vndbinder`, and `anbox-hwbinder` via the `BINDER_CTL_ADD` ioctl (`0xC1086201`), preventing Waydroid 1.6.3 from creating a shadowing second `/dev/binderfs` mount that destroys `binder_logs`.
  - Hardens `/dev/binderfs/binder-control` to `0:0` (`root:root`) mode `0600` ([lines 80–81](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-binderfs-setup#L80-L81)) and explicitly never symlinks `binder-control` or `binder_logs` into `/dev/`.
  - Symlinks strictly the three Android binder character devices (`/dev/anbox-binder`, `/dev/anbox-vndbinder`, `/dev/anbox-hwbinder`, mode `0666`) into `/dev/`.
  - Verified live in QEMU Steps 01, 03, and 07: `BINDER_MOUNT_COUNT_PRE=1`, `BINDER_MOUNT_COUNT_POST=1`, `BINDER_CONTROL_STAT=0:0 600 character special file`, `/dev/binder-control` does not exist, and `/dev/binderfs/binder_logs/stats` remained active (`-r--r--r-- 1 root root`, `BC_TRANSACTION: 40003` in Step 07).

#### Domain 5 — Android Application UIDs & APK v2/v3 Pure-Rust X.509 Signature Enforcement
- **Container-side UID & permission isolation:** Android PackageManager assigns distinct per-application UIDs (`u0_a*`) and owns runtime permission grants (`permission_grants_owner: "android_package_manager"`, confirmed in Step 04 diagnostics).
- **Host-side pure-Rust APK Signature Scheme v2/v3 verifier ([signature.rs](file:///mnt/h/LinuxOSbykrlmrk/android/apk-installer/src/signature.rs#L1-L1136)):**
  - Self-contained, bounded ASN.1 DER X.509 v1/v2/v3 parser (`der_x509::parse_certificate`, [lines 788–1079](file:///mnt/h/LinuxOSbykrlmrk/android/apk-installer/src/signature.rs#L788-L1079)) paired with `ring::signature::UnparsedPublicKey` and `sha2` (`Sha256`/`Sha512`) with zero `Cargo.lock` additions.
  - Enforces canonical DER length encoding, rejects trailing bytes, indefinite lengths, non-zero BIT STRING unused bits, v1 UniqueIDs, and extensions in non-v3 certificates; requires byte-identity between certificate `SubjectPublicKeyInfo` and APK Signing Block `public_key` ([lines 1102–1104](file:///mnt/h/LinuxOSbykrlmrk/android/apk-installer/src/signature.rs#L1102-L1104)).
  - Supports RSA-PSS-SHA256 (`0x0101`), RSA-PSS-SHA512 (`0x0102`), RSA-PKCS1-SHA256 (`0x0103`), RSA-PKCS1-SHA512 (`0x0104`, 2048–8192 bits), and ECDSA-SHA256 over P-256 and P-384 (`0x0201`); verifies chunked 1 MiB APK content digests.
  - Ignores optional non-signature metadata block IDs (AGP Dependency Info, Source Stamp, Frosting) per spec while validating `VERITY_PADDING_BLOCK_ID` (`0x42726577`) is all-zero and failing closed on v3.1 (`0x1b93ad61`), proof-of-rotation (`0x3ba06f8c`), multiple signers, stripping-protection violations (`0xbeeff00d`), unsupported algorithms, or unsigned/v1-only APKs.
  - **Review-to-install TOCTOU binding:** `install_reviewed_with_signer()` ([service.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-package-manager/src/service.rs#L388-L410)) verifies that the APK re-opened via `O_NOFOLLOW` matches the user-reviewed package name, SHA-256 digest, and optional verified signer SHA-256 fingerprint before installation.
  - **Live QEMU Step 04 5-APK inspection proof:**
    - `fossify-filemanager.apk` (`org.fossify.filemanager` v1.6.5, code 17): `Verified` (`scheme=v2`, `algorithms=0x0103`, signer `affdb124...292`)
    - `fossify-notes-prev.apk` (`org.fossify.notes` v1.6.0, code 12): `Verified` (`scheme=v2`, `algorithms=0x0103`, signer `affdb124...292`)
    - `fossify-notes.apk` (`org.fossify.notes` v1.7.0, code 13): `Verified` (`scheme=v2`, `algorithms=0x0103`, signer `affdb124...292`)
    - `opencalculator.apk` (`com.darkempire78.opencalculator` v3.2.0, code 53): `Verified` (`scheme=v2+v3`, `algorithms=0x0103`, signer `8c665588...54d`)
    - `opencalculator-prev.apk` (`com.darkempire78.opencalculator` v3.1.4, code 52): `Unsupported` (`signer: null`) — fail-closed rejection confirmed live.

---

## 2. Implemented & Verified Host Hardening Fixes

All Phase 0 critical security findings (`CRIT-1`, `CRIT-4`, `CRIT-5`, `CRIT-6`) affecting host isolation, seccomp policy integrity, permission store safety, and LVM rollback authorization have been remediated in source and backed by regression tests and live QEMU negative proofs.

### 2.1 `mai-security-manager` Seccomp Policy Inversion & Capability Fixes
- **Source files:** [seccomp.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/seccomp.rs#L14-L1105), [lib.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/lib.rs#L238-L695)
- **Defects remediated (`CRIT-4`):**
  1. **Removed inverted numeric syscall ranges (`40..=58`, `120..=230`):** Previous built-in profiles hardcoded mislabeled x86_64 numeric ranges that allowed container-escape/host-compromise syscalls (`mount(165)`, `umount2(166)`, `chroot(161)`, `pivot_root(155)`, `reboot(169)`, `init_module(175)`, `delete_module(176)`, `setuid(105)`, `setgid(106)`, `iopl(172)`, `ioperm(173)`). Replaced with architecture-safe `ScmpSyscall::from_name()` resolution over `MINIMAL_ALLOWLIST` (39 syscalls) and `DEFAULT_EXTRA_ALLOWLIST` (109 syscalls) ([seccomp.rs:188-379](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/seccomp.rs#L188-L379)), guarded by the 55-entry `DANGEROUS_SYSCALLS` deny list ([lines 43–99](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/seccomp.rs#L43-L99)). All built-in profiles (`minimal`, `default`, `strict`) default-deny with `SeccompAction::Kill` (`ScmpAction::KillProcess`).
  2. **Removed bogus architecture `0x3e7` and bogus capability `IpMRoute`:** Replaced `0x3e7` with `<linux/audit.h>` constants (`AUDIT_ARCH_X86_64 = 0xC000_003E`, `AUDIT_ARCH_I386 = 0x4000_0003`, `AUDIT_ARCH_AARCH64 = 0xC000_00B7`) via `native_audit_arch()` ([seccomp.rs:15-38](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/seccomp.rs#L15-L38)); unknown audit arch tokens now fail closed in `build_scmp_filter()` ([lines 578–592](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/seccomp.rs#L578-L592)). Removed bogus `Capability::IpMRoute` in [lib.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/lib.rs#L280-L535) and mapped Linux bit 15 accurately to `Capability::IpcOwner` (`CAP_IPC_OWNER`).
  3. **Wired `rule.args` conditional argument comparators:** `build_scmp_filter()` previously ignored `rule.args`. It now validates argument index bounds (`0..=5`, `MAX_SYSCALL_ARG_INDEX`), rejects duplicate argument indices within a rule, enforces `MaskedEqual` invariants (`(value & mask) == value`), and invokes `scmp.add_rule_conditional()` ([seccomp.rs:541-568, 612-638](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/seccomp.rs#L541-L638)).
  4. **Accurate `SecurityConfig::default().blocked_syscalls` & fail-closed PID/app checks:** `SecurityConfig::default()` now resolves `blocked_syscalls` dynamically via `default_blocked_syscall_numbers()` (fixing prior mis-blocking of x86_64 syscall 314 `sched_setattr`, [lib.rs:414, 655-694](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/lib.rs#L655-L694)); `apply_filter()` rejects external PIDs fail-closed ([seccomp.rs:475-482](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/seccomp.rs#L475-L482)); `get_filter_for_app()` returns `None` for unknown apps instead of falling back to `default` ([lines 736–742](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/seccomp.rs#L736-L742)).
- **Regression tests:** `builtin_profiles_never_allow_dangerous_syscalls`, `builtin_allowlist_names_all_resolve_on_native_arch`, `architectures_contain_no_bogus_0x3e7_and_unknown_arch_is_rejected`, `build_scmp_filter_applies_conditional_rule_args_and_rejects_invalid_args`, `apply_filter_rejects_external_pid_fail_closed` ([seccomp.rs:819-1104](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/seccomp.rs#L819-L1104)); `ipc_owner_capability_maps_accurately_and_bogus_ip_mroute_is_rejected`, `default_security_config_blocks_accurate_dangerous_syscalls` ([lib.rs:640-694](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/lib.rs#L640-L694)).

### 2.2 `mai-security-manager` Permission Store Hardening (`O_NOFOLLOW | O_CLOEXEC`)
- **Source file:** [permissions.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/permissions.rs#L16-L1103)
- **Hardening implemented:**
  - Enforces `SECURE_DIR_MODE = 0o700` on parent directory and `SECURE_FILE_MODE = 0o600` on state (`permissions.json`), sidecar lock (`permissions.lock`), and temporary (`permissions.tmp`) files ([lines 17–19, 292–358, 805–856, 983–1018](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/permissions.rs#L292-L358)).
  - Eliminates relative `.` fallback when `$XDG_STATE_HOME`, `$XDG_DATA_HOME`, and `$HOME` are unset or non-absolute (`resolve_default_storage_path_from()` fails closed with `SecurityError::ConfigError`, [lines 248–277](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/permissions.rs#L248-L277)).
  - Opens state reads (`read_secure_state_file`, [lines 363–428](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/permissions.rs#L363-L428)), sidecar advisory locks (`acquire_file_lock`, [lines 817–838](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/permissions.rs#L817-L838)), and temporary write files (`save_snapshot`, [lines 985–992](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/permissions.rs#L985-L992)) with `libc::O_NOFOLLOW | libc::O_CLOEXEC`, verifies `is_file()` post-open, checks `verify_target_not_symlink()` before and after temp write, atomically renames, and syncs the parent directory opened with `libc::O_NOFOLLOW | libc::O_DIRECTORY | libc::O_CLOEXEC` ([lines 1078–1089](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/permissions.rs#L1078-L1089)).
  - Unrecognized permission names fail closed (`Permission::from_name()` returns `None`, [lines 142–195](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/permissions.rs#L142-L195)).
- **Regression tests:** `default_storage_path_fails_closed_without_valid_env_no_dot_fallback`, `rejects_symlink_state_lock_temp_and_parent_paths`, `creates_state_and_lock_files_0600_in_0700_dir`, `cross_process_mutations_do_not_lose_updates`, `permission_names_resolve_fail_closed` ([permissions.rs:1541-2460](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/permissions.rs#L2269-L2460)).

### 2.3 `mark-rollback-orchestrator` Authorization Enforcement & Deterministic Snapshot ID Fix
- **Source files:** [execution.rs](file:///mnt/h/LinuxOSbykrlmrk/core/mark-rollback-orchestrator/src/execution.rs#L19-L516), [validation.rs](file:///mnt/h/LinuxOSbykrlmrk/core/mark-rollback-orchestrator/src/validation.rs#L141-L446)
- **Defects remediated (`CRIT-6`):**
  1. **Fail-closed `verify_authorization()` enforcement:** Added `verify_authorization(token, expected_vg_name)` ([execution.rs:25-72](file:///mnt/h/LinuxOSbykrlmrk/core/mark-rollback-orchestrator/src/execution.rs#L25-L72)) rejecting empty `token` or `plan_hash`, any VG other than `mark_lvm_allocation::VG_NAME` (`mark-vg`), mismatched `device_path != /dev/<vg>`, tokens lacking `"rollback"` in `operations`, and expired tokens (`Utc::now() >= expires_at`). Enforced at three gates:
     - `execute_rollback()` entry before validation/operation creation ([line 88](file:///mnt/h/LinuxOSbykrlmrk/core/mark-rollback-orchestrator/src/execution.rs#L88)),
     - `execute_rollback_phases()` entry before leaving `Pending` state ([line 111](file:///mnt/h/LinuxOSbykrlmrk/core/mark-rollback-orchestrator/src/execution.rs#L111)),
     - Phase 2 (`PreMergeChecks`) against the loaded `snapshot.vg_name` prior to `umount`, `lvchange`, or `lvconvert --merge` ([line 122](file:///mnt/h/LinuxOSbykrlmrk/core/mark-rollback-orchestrator/src/execution.rs#L122)).
  2. **Deterministic snapshot ID resolution:** `get_rollback_candidates()` previously queried a freshly generated random `SnapshotId::new()`. `validate_all_snapshots()` now pairs each validated `SnapshotId` with its `ValidationResult`, and `collect_valid_candidates()` fetches metadata for the exact validated `snapshot_id`, failing closed with `RollbackError::NotEligible` if returned metadata carries a mismatched ID ([validation.rs:149-188](file:///mnt/h/LinuxOSbykrlmrk/core/mark-rollback-orchestrator/src/validation.rs#L149-L188)).
- **Regression tests:** `test_verify_authorization_accepts_valid_token`, `test_verify_authorization_rejects_empty_token_and_plan_hash`, `test_verify_authorization_rejects_device_vg_operation_and_expiry_violations`, `test_execute_rollback_rejects_unauthorized_token_fail_closed`, `test_execute_rollback_phases_rejects_expired_token_fail_closed` ([execution.rs:429-515](file:///mnt/h/LinuxOSbykrlmrk/core/mark-rollback-orchestrator/src/execution.rs#L429-L515)); `test_collect_valid_candidates_queries_actual_snapshot_ids`, `test_collect_valid_candidates_rejects_metadata_id_mismatch`, `test_validate_rollback_candidate_queries_exact_requested_id` ([validation.rs:381-445](file:///mnt/h/LinuxOSbykrlmrk/core/mark-rollback-orchestrator/src/validation.rs#L381-L445)).

### 2.4 Live UID 1000 Broker Negative Security Proofs
Executed live inside QEMU as unprivileged user `mark` (`UID=1000`) against `/run/mark-waydroid-broker/broker.sock` ([qemu-mai-rebuild-live.json](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-rebuild-live.json#L36-L40), Step 07A):

| Test Case (Live UID 1000) | Attack Vector Tested | Observed Broker Response | Verdict |
|---|---|---|---|
| `NEG_arbitrary_shell` | Generic shell operation (`{"op":"shell"}`) | `{'ok': False, 'code': 'ERR_UNSUPPORTED_OP', 'error': "Unsupported broker operation: 'shell'"}` | **PASS (Fail-Closed)** |
| `NEG_forbidden_prop` | Non-allowlisted property (`{"op":"get_prop","key":"ro.debuggable"}`) | `{'ok': False, 'code': 'ERR_FORBIDDEN', 'error': 'Property key is not allowlisted: ro.debuggable'}` | **PASS (Fail-Closed)** |
| `NEG_pkg_injection` | Shell metacharacter injection in package name | `{'ok': False, 'code': 'ERR_INVALID_ARG', 'error': 'Invalid Android package name'}` | **PASS (Fail-Closed)** |
| `NEG_activity_dot` | Path traversal / malformed activity component in `am_start` | `{'ok': False, 'code': 'ERR_INVALID_ARG', 'error': 'Invalid Android activity component'}` | **PASS (Fail-Closed)** |
| `NEG_bad_pkg_pidof` | Malformed package argument to `pidof` | `{'ok': False, 'code': 'ERR_INVALID_ARG', 'error': 'Invalid Android package name'}` | **PASS (Fail-Closed)** |

Additional automated security tests in [test_mai_broker_and_runtime.py](file:///mnt/h/LinuxOSbykrlmrk/tests/test_mai_broker_and_runtime.py#L364-L453) verify real kernel `SO_PEERCRED` rejection of UID `1` (daemon) and UID `65534` (`nobody`) (`ERR_FORBIDDEN`), oversized payloads (`>4096` bytes → `ERR_PAYLOAD_TOO_LARGE`), malformed/non-object JSON (`ERR_INVALID_JSON`), symlink refusal at socket bind path, and static absence of `shell=True` / `sh -c`.

> **Step 07B live Binder/broker concurrency proof:** After implementing automatic `FROZEN` container unfreeze in `mark-waydroid-brokerd` (`_ensure_container_running`), the live 4-worker × 12-op (48 parallel ops across `probe_runtime`, `binder_stats`, `cgroup_stats`, `get_prop`, `pidof`, `pm_list_packages`) stress run on candidate ISO `82e8b3e8...` passed with **`BINDER_STRESS_RESULT total_ops=48 errors=0 duration_sec=21.06`** under QEMU TCG, followed by live `DIAG_POST_RESTART: {"healthy": true, "session": "running", "binder_ready": true, "android_booted": true, "sf_ready": true, "pm_ready": true, "installed": 152}` (`Step 07 rc=0`). Bare-metal/KVM high-throughput load testing remains an open performance validation gate.

---

## 3. Android Image Cryptographic Integrity Gate (`mark-waydroid-verify-images`)

### 3.1 Gate Architecture & Fail-Closed Controls
[mark-waydroid-verify-images](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-waydroid-verify-images#L1-L212) verifies Waydroid Android container images (`system.img` and `vendor.img`) against a `SHA256SUMS` manifest (defaults: `/var/lib/waydroid/images` and `/var/lib/waydroid/images/SHA256SUMS`) and outputs a structured JSON verification report (`rc=0` on full pass, `rc=1` on any defect):

1. **Images directory validation ([lines 67–73](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-waydroid-verify-images#L67-L73)):** Rejects missing paths, symlinks (`stat.S_ISLNK`), and non-directories via `os.lstat`.
2. **Manifest validation ([lines 76–123](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-waydroid-verify-images#L76-L123)):**
   - Rejects missing, symlink, or non-regular manifest files via `os.lstat`, and opens with `os.O_RDONLY | os.O_NOFOLLOW`.
   - Enforces strict size bounds: `1..1048576` bytes (rejects 0-byte empty manifests and oversized `>1 MiB` manifests).
   - Enforces strict UTF-8 decoding, line syntax `^([0-9a-fA-F]{64})\s+\*?(.+?)\s*$`, rejection of `/`, `\`, or `..` in filenames, rejection of conflicting duplicate digests, and presence of both `system.img` and `vendor.img`.
3. **Per-image verification ([lines 125–196](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-waydroid-verify-images#L125-L196)):**
   - Rejects missing, symlinked, non-regular, and empty (0-byte) image files via `os.lstat`, opens with `os.O_RDONLY | os.O_NOFOLLOW`, re-validates `os.fstat(fd)` post-open, hashes in `1 MiB` streaming chunks (`CHUNK_BYTES = 1048576`), and compares digests in constant time using `hmac.compare_digest()`.

### 3.2 Live QEMU Verification Proofs & Automated Negative Coverage

Live execution evidence from [qemu-mai-rebuild-live.json](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-rebuild-live.json#L11-L15) (Step 02):

| Check | Target Directory | Observed Result | Exit Code |
|---|---|---|---|
| **Live Valid PASS** | `/var/lib/waydroid/images` (LineageOS 20.0 / Android 13) | `ok: true`, `errors: []`<br>• `system.img`: `1,827,717,120` bytes, SHA-256 `30c87ee44412fee4f50173716a6bb7c6941d3021853f0adab4a249da8a9455ab`, `verified: true`<br>• `vendor.img`: `562,388,992` bytes, SHA-256 `c49c75c0e703bac7f1495e6db0e9232390a6539b3d732999dd601c63cb01bdd3`, `verified: true` | `VERIFY_VALID_RC=0` |
| **Live Tamper FAIL-CLOSED** | `/dev/shm/imgtamper.YIR4Pl` (8-byte tampered copies against same `SHA256SUMS`) | `ok: false`, both `system.img` and `vendor.img` computed `d121be3103007b41edf96f8262925f8c7d61894afe9a041843b631f69445bc57`, `verified: false`, 2 `SHA-256 mismatch` errors emitted | `VERIFY_TAMPER_RC=1` |
| **Unit Negative Matrix** ([test_mai_broker_and_runtime.py](file:///mnt/h/LinuxOSbykrlmrk/tests/test_mai_broker_and_runtime.py#L623-L689)) | Synthetic `builds/tmp/` fixtures | Confirms PASS on valid images and FAIL-CLOSED (`rc != 0`, `ok: false`) on tampered `vendor.img`, symlinked `system.img`, 0-byte empty `system.img`, and missing `vendor.img`. | Unit PASS |

> **Scope honesty:** `mark-waydroid-verify-images` enforces pre-start file integrity against a local `SHA256SUMS` file. Because `SHA256SUMS` is not yet detached-signed by an offline Mark Linux release key and images are not yet mounted through kernel `dm-verity`, this gate detects staging corruption and naive image tampering but does **not** constitute hardware-rooted Verified Boot (see Section 4).

---

## 4. Hardware Security, Verified Boot, SELinux & TPM 2.0 Honest Audit

### 4.1 Live QEMU Security Posture Observations

Every observation below is taken verbatim from live candidate ISO execution in [qemu-mai-rebuild-live.json](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-rebuild-live.json) (Steps 01, 02, 03, 08) and repository boot configuration ([profiledef.sh](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/profiledef.sh), [grub.cfg](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/grub/grub.cfg)):

| Security Control / Property | Live Observed Value | Source Step | Honest Security Assessment |
|---|---|---|---|
| **TPM 2.0 Device** | `tpm2.present=false`, `tpm2.tpmrm0=false`, `tpm2.tpm0=false`, `/dev/tpm*` = `NONE` | Step 01 & 02 (`mark-waydroid-configure --probe-json`) | **Not present in VM.** No hardware TPM 2.0 PCR measurement, key sealing, or attestation active. |
| **Android SELinux** | `ANDROID_SELINUX=Disabled` | Step 08 | **Not enforced.** Host `7.3.9-zen1-1-zen` does not mount `/sys/fs/selinux`; [selinux.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/selinux.rs#L85-L100) honestly reports `Unavailable` / `"unavailable"` instead of fabricating labels. |
| **Android Disk / File Encryption** | `ro.crypto.state=unsupported` | Step 08 | **Not active.** No Android FBE or hardware-backed KeyMint/StrongBox; Step 03 init log also records `vold: keystore2 Keystore earlyBootEnded returned service specific error: -68`. |
| **Android Verified Boot State** | `ro.boot.verifiedbootstate=` (empty) | Step 08 | **Not active.** No AVB 2.0 `vbmeta` chain or verified boot property propagated from firmware/hypervisor. |
| **Android Debuggable Flag** | `ro.debuggable=0` | Step 08 | **Hardened runtime prop**, however container image fingerprint is upstream `waydroid/lineage_waydroid_x86_64/waydroid_x86_64:13/TQ3A.230901.001/eng.aleast.20260927.215901:userdebug/test-keys` (not a Mark Linux `user/release-keys` build). |
| **Android ADB Auth Gate** | `ro.adb.secure=1` | Step 08 | **Active.** Requires explicit RSA key authorization for ADB sessions. |
| **Host UEFI Secure Boot / UKI** | Unsigned `vmlinuz-linux-zen` + `initramfs-linux-zen.img` via `uefi.grub` / `bios.syslinux` | [profiledef.sh](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/profiledef.sh#L10-L11), [grub.cfg](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/grub/grub.cfg#L63-L66) | **Not signed.** No UEFI Secure Boot PK/KEK/db enrollment, shim signing, or measured UKI boot chain yet. |

### 4.2 Gap Analysis & Concrete Engineering Checklist

#### A. Hardware UEFI Secure Boot & Unified Kernel Image (UKI) Signing
- **Current gap:** The ISO and installed boot path launch unsigned GRUB/kernel/initramfs artifacts without Secure Boot signature verification or kernel/initramfs PCR binding.
- **Engineering checklist:**
  1. Establish an offline hardware-backed (HSM/smartcard) Mark Linux signing PKI (`PK`, `KEK`, `db`, and kernel module signing keys; zero private keys committed to Git).
  2. Package kernel + microcode + initramfs + cmdline into signed UKIs (`ukify` + `systemd-boot` or signed GRUB + `sbctl`/`sbsign`) so kernel command-line tampering is cryptographically prevented.
  3. Sign DKMS-built out-of-tree modules (`nvidia-open-dkms`) with an enrolled MOK/db key before enabling `CONFIG_MODULE_SIG_FORCE` / kernel lockdown (`lockdown=integrity`).
  4. For consumer hardware compatibility without requiring custom PK enrollment, prepare a shim review submission for Microsoft UEFI CA signing once boot pipeline freezes.
  5. Verify end-to-end enforcement on physical UEFI hardware (`bootctl status` / `mokutil --sb-state` reporting Secure Boot enabled).

#### B. dm-verity & Android Verified Boot (AVB 2.0)
- **Current gap:** `mark-waydroid-verify-images` checks SHA-256 digests against an unsigned local `SHA256SUMS` file at pre-start only; runtime block integrity is not kernel-enforced and Android images remain upstream `userdebug/test-keys`.
- **Engineering checklist:**
  1. Attach a detached cryptographic signature (Ed25519/PGP) to `SHA256SUMS` verified against a read-only Mark Linux release public key shipped in the signed host OS rootfs.
  2. Generate `veritysetup` Merkle hash trees and root digests for `system.img`, `vendor.img`, and immutable host OS partitions, mounting Android images read-only via kernel `dm-verity` (`restart_on_corruption` / fail-closed I/O error on tamper).
  3. Build Mark Linux–controlled AOSP `user` images signed with private `release-keys` and AVB 2.0 `vbmeta.img` metadata (`avbtool`), binding the verified `vbmeta` digest to the host-verified boot chain.
  4. Propagate `ro.boot.verifiedbootstate` strictly from genuine cryptographic verification (never hardcoded or fabricated).

#### C. Kernel LSM Confinement (SELinux or AppArmor) & LXC Seccomp Wiring
- **Current gap:** Upstream Arch `linux-zen` boots without SELinux (`ANDROID_SELINUX=Disabled`); `SeccompManager` profiles compile valid BPF bytecode (`export_bpf_file`) but are not yet wired into Waydroid's LXC `lxc.seccomp.profile` config; Waydroid currently runs in a privileged LXC container.
- **Engineering checklist:**
  1. Select and validate the host MAC path:
     - **Option 1 (AppArmor host MAC + LXC seccomp):** Enable `lsm=landlock,lockdown,yama,integrity,apparmor,bpf` on Arch `linux-zen` with enforcing AppArmor profiles for `waydroid-container.service`, `mark-waydroid-brokerd`, and `mai-package-service`.
     - **Option 2 (SELinux enforcing kernel):** Maintain a signed Mark Linux Arch kernel package with `CONFIG_SECURITY_SELINUX=y` and Android-compatible policy labeling if full Android SELinux enforcing is required for CTS compliance.
  2. Export a container-validated BPF profile from `SeccompManager::export_bpf_file()` ([seccomp.rs:706-728](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/seccomp.rs#L706-L728)) and wire it into Waydroid LXC startup (`lxc.seccomp.profile`), verified by live container boot + app launch tests.
  3. Evaluate unprivileged LXC UID/GID mapping (`userns`) compatibility with BinderFS (`stats=global` initial-userns constraint) and Wayland/DRM socket passthrough.

#### D. Real TPM 2.0 Key Sealing & Hardware Attestation
- **Current gap:** Live QEMU has `tpm2.present=false`; no TPM 2.0 PCR sealing, disk encryption binding, or hardware-backed Android KeyMint HAL exists.
- **Engineering checklist:**
  1. Validate `mark-waydroid-configure --probe-json` (`tpm2.present=true`, `/dev/tpmrm0` character device) on physical TPM 2.0 hardware (use `swtpm` only for non-production CI plumbing tests, explicitly marked as emulated).
  2. Integrate LUKS2 host root/data volume enrollment with `systemd-cryptenroll --tpm2-device=auto` sealed to Secure Boot + UKI PCRs (`PCR 7` + signed `PCR 11` via `systemd-pcrlock`), preserving recovery passphrase fallback.
  3. Bind host-side MAI sensitive state and rollback authorization key material to TPM 2.0 sealed blobs where hardware TPM is present.
  4. Evaluate a TPM 2.0–backed Android KeyMint HAL (replacing software `vendor.keymaster-4-0`) to enable genuine hardware-backed key storage and `ro.crypto.state` / attestation readiness.

#### E. Lawful Google MADA, Play Integrity & CTS Certification Prerequisites
- **Explicit Non-Negotiable Compliance Policy:**
  - **NO Play Integrity / SafetyNet spoofing:** Mark Linux will never ship Magisk/Zygisk modules, PlayIntegrityFix hooks, fake hardware attestation keyboxes, forged `ro.boot.verifiedbootstate=green`, or spoofed `ro.build.fingerprint` values copied from certified third-party devices.
  - **NO anti-cheat bypass:** Mark Linux will never tamper with kernel/userspace integrity signals or anti-cheat checks.
  - **NO unauthorized redistribution of proprietary GMS binaries:** Proprietary Google Mobile Services (GMS) / Google Play APKs will never be bundled into Mark Linux ISOs, repositories, or automated downloader scripts without a valid license.
- **Lawful prerequisites to pursue official Google certification:**
  1. **Mark Linux AOSP `user/release-keys` build:** Replace upstream LineageOS `userdebug/test-keys` container images with a Mark Linux–built AOSP `user` build signed with private `release-keys`, satisfying Android CDD security requirements (SELinux enforcing, Verified Boot, FBE/KeyMint, compliant HALs).
  2. **Official test-suite pass:** Execute and pass Google's Compatibility Test Suite (CTS), Vendor Test Suite (VTS), and Security Test Suite (STS) on every target hardware platform/SKU.
  3. **Legal agreements with Google LLC:** Execute an Android Compatibility Commitment (ACC) and OEM Mobile Application Distribution Agreement (MADA) directly with Google LLC to legally license GMS/Google Play and receive authorized hardware attestation keyboxes required for genuine `MEETS_DEVICE_INTEGRITY` / `MEETS_STRONG_INTEGRITY` verdicts.
  4. **Interim lawful posture:** Until hardware security prerequisites and OEM MADA licensing are fulfilled, Mark Linux MAI operates transparently as an open, lawful FOSS/AOSP-compatible Android runtime supporting F-Droid and legally obtained user-supplied APKs verified via APK Signature Scheme v2/v3.

---

## 5. Honest Phase 5 Status Classification

**Overall Phase 5 Verdict: `PARTIAL`**

Software-layer trust-domain separation, host security hardening, least-privilege root broker enforcement, single-mount BinderFS hardening, cgroup v2 containment, pure-Rust APK v2/v3 X.509 verification, and the SHA-256 Android image integrity gate are **implemented in source and verified live in QEMU**. Hardware-rooted boot/attestation security and Google commercial certification remain **`BLOCKED`** on physical UEFI/TPM 2.0 hardware, custom signed kernel/AOSP `user/release-keys` build infrastructure, and legal OEM agreements.

| Phase 5 Workstream | Status | Verified Evidence / Blocker |
|---|---|---|
| **5-Trust-Domain Separation (Domains 1–5)** | **VERIFIED (Software Boundary)** | Code verified across host, UID 1000 service (`0700`/`0600` + `SO_PEERCRED`), root broker (`SO_PEERCRED` + 10 ops + 25 props), LXC cgroup v2/BinderFS, and APK v2/v3 verifier; live QEMU Steps 01, 04, 07. *(Host/guest MAC LSM remains pending.)* |
| **Seccomp Policy Inversion, Arch/Cap & `rule.args` Fixes** | **VERIFIED (Code + Tests)** | [seccomp.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/seccomp.rs), [lib.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/lib.rs) — 39/109 named allowlists, 55-entry `DANGEROUS_SYSCALLS` deny list, `0x3e7`/`IpMRoute` removed, `rule.args` wired and unit-tested. |
| **Permission Store Hardening (`O_NOFOLLOW \| O_CLOEXEC`, `0700`/`0600`)** | **VERIFIED (Code + Tests)** | [permissions.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/permissions.rs) — symlink/mode/cross-process lock/no-`.`-fallback unit and two-process tests. |
| **Rollback Orchestrator Auth & Deterministic Snapshot ID** | **VERIFIED (Code + Tests)** | [execution.rs](file:///mnt/h/LinuxOSbykrlmrk/core/mark-rollback-orchestrator/src/execution.rs), [validation.rs](file:///mnt/h/LinuxOSbykrlmrk/core/mark-rollback-orchestrator/src/validation.rs) — 3-point `verify_authorization()` enforcement (`mark-vg` only) and exact snapshot ID lookup unit-tested. |
| **Least-Privilege Root Broker (`mark-waydroid-brokerd`)** | **VERIFIED (Live QEMU + Tests)** | [mark-waydroid-brokerd](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd), [mark-waydroid-broker.service](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/etc/systemd/system/mark-waydroid-broker.service), live QEMU Step 01 & Step 07A (5/5 UID 1000 negative proofs fail-closed), [test_mai_broker_and_runtime.py](file:///mnt/h/LinuxOSbykrlmrk/tests/test_mai_broker_and_runtime.py). |
| **Single-Mount BinderFS (`binder-control` `0600`) & Cgroup v2 Containment** | **VERIFIED (Live QEMU)** | [mark-binderfs-setup](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-binderfs-setup), [10-marklinux.conf](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/etc/systemd/system/waydroid-container.service.d/10-marklinux.conf); live QEMU Steps 01, 03, 07 (`mount_count=1`, `0:0 600`, `MemoryHigh=55%`, `MemoryMax=70%`, `TasksMax=2048`, `OOMPolicy=stop`). |
| **APK v2/v3 Pure-Rust X.509 Signature Gate** | **VERIFIED (Live QEMU + Tests)** | [signature.rs](file:///mnt/h/LinuxOSbykrlmrk/android/apk-installer/src/signature.rs), live QEMU Step 04 (4 real FOSS APKs verified, 1 unsupported APK rejected fail-closed). |
| **Android Image SHA-256 Integrity Gate (`mark-waydroid-verify-images`)** | **VERIFIED (Live QEMU + Tests)** | [mark-waydroid-verify-images](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-waydroid-verify-images); live QEMU Step 02 (`VERIFY_VALID_RC=0` on `system.img`/`vendor.img`, `VERIFY_TAMPER_RC=1` on tampered copies) + symlink/empty/bounds checks. |
| **Hardware UEFI Secure Boot & Signed UKI** | **BLOCKED** | Requires offline HSM signing PKI, UKI/shim signing pipeline, and physical UEFI Secure Boot hardware verification. |
| **dm-verity & AVB 2.0 Verified Boot Chain** | **BLOCKED** | Requires detached-signed manifests, kernel `dm-verity` runtime mounting, and Mark Linux AOSP `user/release-keys` + `vbmeta` builds (`ro.boot.verifiedbootstate=` currently empty). |
| **Kernel SELinux / AppArmor MAC & LXC Seccomp Attachment** | **BLOCKED** | Upstream `linux-zen` boots with `ANDROID_SELINUX=Disabled`; requires kernel LSM enablement/policy authoring and LXC seccomp profile integration. |
| **Hardware TPM 2.0 Key Sealing & Attestation** | **BLOCKED** | Requires physical TPM 2.0 hardware (live QEMU VM has `tpm2.present=false`, `/dev/tpm*` absent) and LUKS2/KeyMint integration. |
| **Google MADA / GMS / Play Integrity / CTS Certification** | **BLOCKED** | Requires legal OEM MADA/ACC agreement with Google LLC, Mark Linux AOSP `user/release-keys` image, hardware attestation keybox, and passing CTS/VTS/STS. Spoofing and unauthorized GMS redistribution are permanently prohibited. |
