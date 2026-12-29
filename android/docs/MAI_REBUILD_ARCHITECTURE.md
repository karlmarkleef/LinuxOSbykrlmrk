# MAI Architecture and Verification Boundaries

## Runtime boundary

MAI runs Android userspace inside LXC managed by Waydroid, sharing the LEOS
Linux kernel. MAI must not create a parallel LXC lifecycle, a custom Android
Framework, a self-written ARM translator, or a VM/emulator-based Android
runtime, and must not bundle unauthorized Google proprietary components.

```text
LEOS Desktop (Hyprland / Thunar / Fuzzel / mark-compat-center)
        |
APK MIME double-click (`mark-apk-installer.desktop` -> `mark-apk-review-install %f`)
  or Launcher (`mark-android-launch` -> `mark-apk`)
        |
mai-package-service (on-demand systemd user unit, Unix socket + SO_PEERCRED)
        |
MaiPackageService composition root
  ├── PackageTransactionManager (journal, review/signer binding, signing continuity)
  ├── mark-apk-inspector (bounded ZIP/AXML parser + APK v2/v3 webpki/ring verifier)
  ├── AppRegistry (recoverable local cache)
  └── WaydroidPackageBackend + RuntimeOrchestrator
        |
mai-waydroid-adapter (CLI boundary; live contract requires runtime confirmation)
        |
Waydroid / LXC Android userspace / shared LEOS Linux kernel
```

## Active workspace vs. excluded legacy crates

The active `android` Cargo workspace has five members:

- `mai-core`: application identity, lifecycle state, runtime driver interface,
  and persistent app registry (including persisted `signer_sha256` for update
  signing continuity).
- `mai-package-manager`: `MaiPackageService` composition root,
  `mai-package-service` Unix executable, durable transaction journal, signing
  continuity & compatibility checks, `WaydroidPackageBackend`, and registry sync.
- `apk-installer` (`mark-apk-inspector`): bounded APK/ZIP and binary
  `AndroidManifest.xml` parsing, explicit rejection of `.apks`/`.xapk`/`.apkm`/`.aab`
  and split APKs, ABI/SDK metadata extraction, and APK Signature Scheme v2/v3
  verification (`signer_certificate_sha256` is the 64-hex SHA-256 of the signer
  DER certificate; zero-filled `VERITY_PADDING_BLOCK_ID` accepted; v3.1,
  proof-of-rotation, multiple signers, and unknown IDs fail closed).
- `mai-waydroid-adapter`: documented Waydroid CLI interface (`--version`,
  `status` with Session & Container state, foreground-safe `session start`,
  `session stop`, `app install`/`remove`/`launch`/`list`, `show-full-ui`,
  `prop get`/`set`, and Android PM `pm list packages` / `pm query-activities`).
- `mai-security-manager`: host permission policy and Linux security helpers
  (`start_sandbox` fails closed with `SandboxState::Unsupported` because
  Waydroid owns LXC isolation; `seccomp::apply_filter` applies only to the
  current process and rejects other PIDs).

Eight legacy directories remain on disk outside `android/Cargo.toml` workspace
membership (`mai-window-bridge`, `mai-graphics-bridge`, `mai-input-bridge`,
`mai-audio-bridge`, `mai-clipboard-bridge`, `mai-notification-bridge`,
`mai-android-runtime`, `mai-android-platform`). Their source has not been
deleted because prior deletion attempts were blocked by deletion safety checks.
None of those eight crates is wired into `MaiPackageService` or
`mai-package-service`.

## Desktop integration status (honest accounting)

| Integration area | Current status |
|---|---|
| APK MIME registration (`*.apk` -> `application/vnd.android.package-archive`) | Implemented in `airootfs` (`mark-apk.xml`, `mark-apk-installer.desktop`, `mimeapps.list`); XML/desktop-entry structure verified offline; live Thunar/xdg-open behavior unverified. |
| APK review & install/update UI (`mark-apk-review-install`) | Implemented in Python + Zenity; tested with mocked subprocesses; live desktop UI unverified. |
| Service activation (`mai-package-service.service`) | On-demand systemd user unit (`ConditionFileIsExecutable=`, no `WantedBy=`); validated with `systemd-analyze verify`; live systemd activation unverified. |
| Launcher & compatibility center routing (`mark-android-launch`, `mark-apk`, `mark-compat-center`) | All Android actions (including default full-UI launch) routed through `mark-apk` -> `mai-package-service`; direct Waydroid/GAPPS paths removed; tested with mocked PATH binaries. |
| Window lifecycle / Hyprland management | Owned by Waydroid's Wayland client + Hyprland compositor; legacy `mai-window-bridge` is NOT integrated. Launch returns `completion_confirmed: false`. |
| Notifications, clipboard, file sharing, input, audio, graphics | Delegated to Waydroid's native Wayland/PipeWire/shared-folder subsystems (`desktop_bridges_integrated: false` in `ServiceDiagnostics`). Legacy MAI Rust bridge crates are excluded and unintegrated; live Waydroid subsystem behavior is unverified on LEOS. |
| Graphics fallback & NVIDIA acceleration | Generic Mesa/software fallback remains configured in LEOS `mark-session`; NVIDIA hardware acceleration for Waydroid is unverified and must not be assumed. |

## Trust and state boundaries

- **Authoritative state**: Android Package Manager (`pm`) is authoritative for
  installed package presence, version codes, launcher activities, and Android
  permission grants. MAI `AppRegistry` is a recoverable local cache.
- **Separate verification stages**: Archive parsing (`valid_apk`), cryptographic
  signature verification (`Verified`), SDK/ABI compatibility, desktop user
  review, capability authorization (`TransactionAuthorization`), Waydroid CLI
  invocation, Android PM confirmation, registry commit, and launch request
  acceptance are distinct stages. None implies a later stage.
- **TOCTOU and signing continuity**:
  - `WaydroidPackageBackend::install` performs a single bounded read of the APK,
    verifies SHA-256, package identity, signature, permissions, Android
    `minSdkVersion`, and native ABIs against runtime properties, then installs
    from a private `0700`/`0600` RAII-cleaned staging directory.
  - `PackageTransactionManager::update*` enforces fail-closed signing continuity
    by comparing the candidate APK's verified 64-hex `signer_sha256` against the
    installed package's recorded `AppMetadata::signer_sha256` (rejecting both
    signer changes and updates where the installed signer is unknown under the
    default strict policy), in addition to Android PM's own signature check.
- **Same-user UI boundary**: Per-user socket permissions (`0700`/`0600`) and
  `SO_PEERCRED` isolate against *other* Linux UIDs, not arbitrary same-UID
  processes. MAI does not claim that receiving a socket request proves a Zenity
  dialog was displayed.
- **Unconfirmed launch semantics**: `launch` and `show_full_ui` verify package
  and launcher-activity state where applicable, request Waydroid to act, and
  always report `completion_confirmed: false`.

## Verification state

Source inspection, static checks, and mocked tests do not establish Rust 1.89.0
compilation, Cargo tests on the current revision, ISO build success, Waydroid
runtime behavior, or hardware/GPU acceleration. See
[`MAI_REBUILD_STATUS.md`](MAI_REBUILD_STATUS.md) for current verification
classifications and blockers.
