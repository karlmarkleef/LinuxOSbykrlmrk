# Legacy Migration Matrix

## Module Classification Summary

| Module | Path | Classification | Reuse Potential | Waydroid Conflict | Action |
|--------|------|---------------|-----------------|-------------------|--------|
| mai-core | `android/mai-core/` | KEEP | HIGH | None | Keep as orchestration layer |
| apk-installer | `android/apk-installer/` | KEEP | HIGH | None | Keep; signature verification essential |
| mai-package-manager | `android/mai-package-manager/` | MODIFY | MODERATE | ApkInstaller backend uses lxc-attach + pm | Replace backend with Waydroid adapter |
| mai-security-manager | `android/mai-security-manager/` | MODIFY | HIGH | Android permissions managed by container | Split Android vs host integration permissions |
| mai-android-platform | `android/mai-android-platform/` | REPLACE | LOW | DIRECT — Waydroid owns container | Remove; use Waydroid for container lifecycle |
| mai-android-runtime | `android/mai-android-runtime/` | REPLACE | LOW | DIRECT — Waydroid owns app launch/stop | Remove; use Waydroid session + MAI registry sync |
| mai-graphics-bridge | `android/mai-graphics-bridge/` | MODIFY | MODERATE | Graphics pipeline duplication | Keep DMA-BUF/Wayland; consume Waydroid buffers |
| mai-window-bridge | `android/mai-window-bridge/` | MODIFY | MODERATE | SurfaceControl duplication | Keep Hyprland IPC; map Waydroid foreign surfaces |
| mai-input-bridge | `android/mai-input-bridge/` | KEEP | HIGH | None | Keep |
| mai-audio-bridge | `android/mai-audio-bridge/` | KEEP | HIGH | None | Keep |
| mai-clipboard-bridge | `android/mai-clipboard-bridge/` | KEEP | HIGH | None | Keep |
| mai-notification-bridge | `android/mai-notification-bridge/` | KEEP | HIGH | None | Keep |
| mai-waydroid-adapter | `android/mai-waydroid-adapter/` | NEW | N/A | None | New crate |

## Files to Create

| File | Purpose |
|------|---------|
| `android/mai-waydroid-adapter/Cargo.toml` | Crate manifest |
| `android/mai-waydroid-adapter/src/lib.rs` | Main adapter + trait + re-exports |
| `android/mai-waydroid-adapter/src/cli.rs` | WaydroidCli trait + RealCli + RealSessionAdapter |
| `android/mai-waydroid-adapter/src/error.rs` | Error types |
| `android/mai-waydroid-adapter/src/health.rs` | Health monitoring |
| `android/mai-waydroid-adapter/src/mock.rs` | Mock backend for offline testing |
| `android/mai-waydroid-adapter/src/model.rs` | Data models |
| `android/mai-waydroid-adapter/src/props.rs` | Property management |
| `android/mai-waydroid-adapter/src/runtime_orchestrator.rs` | State machine |
| `android/mai-waydroid-adapter/src/session.rs` | Session management |
| `android/mai-waydroid-adapter/src/version.rs` | Version detection/compatibility |
| `android/mai-package-manager/src/waydroid_backend.rs` | Waydroid PackageBackend impl |

## Files to Modify

| File | Change |
|------|--------|
| `android/Cargo.toml` | Replace mai-android-platform/mai-android-runtime with mai-waydroid-adapter |
| `android/mai-package-manager/Cargo.toml` | Add mai-waydroid-adapter dependency |
| `android/mai-package-manager/src/apk_installer.rs` | Make permission_review_matches, build_apk_bytes pub(crate) |
| `android/mai-package-manager/src/lib.rs` | Add waydroid_backend module |
| `android/mai-package-manager/src/transaction.rs` | Make signature_verification_from_status pub(crate) |
| `android/mai-core/src/lib.rs` | Remove runtime_orchestrator module (moved to adapter) |

## Files Not Touched (Pre-existing changes)

All other modified files in `android/` were pre-existing changes not related to this migration.
