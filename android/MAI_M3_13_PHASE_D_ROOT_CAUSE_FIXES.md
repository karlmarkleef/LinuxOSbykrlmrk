# MAI M3.13 Phase D — Root-Cause Fixes

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.12):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Summary of Fixes

The following defects were fixed in M3.13:

### D.1 Unreachable Pattern in `wayland_connection.rs`

**File:** `android/mai-graphics-bridge/src/wayland_connection.rs`  
**Issue:** `WaylandConnection::drop` destroyed `WlCompositor` and `WlRegiste` which have no destructor requests in Wayland protocol  
**Fix:** Removed `compositor.destroy()` and `registry.destroy()` calls, kept only `zwp_linux_dmabuf_v1.destroy()`  
**Impact:** Removed unreachable pattern warning

### D.2 Unused Import in `android_dmabuf.rs`

**File:** `android/mai-graphics-bridge/src/android_dmabuf.rs`  
**Issue:** `FromRawFd` and `RawFd` imports were unused  
**Fix:** Changed `use std::os::fd::{FromRawFd, IntoRawFd, OwnedFd, RawFd};` to `use std::os::fd::{IntoRawFd, OwnedFd};`  
**Impact:** Removed 2 unused import warnings

### D.3 Unused Import in `android_listener.rs`

**File:** `android/mai-graphics-bridge/src/android_listener.rs`  
**Issue:** `GraphicsBridgeError` import was unused  
**Fix:** Removed unused import  
**Impact:** Removed unused import warning

### D.4 Removed Unused Function `path_cstring` in `android_listener.rs`

**File:** `android_listener.rs`  
**Issue:** `path_cstring` function was declared but never used  
**Fix:** Removed the function  
**Impact:** Removed unused function warning

### D.5 Unused Import in `android_dmabuf.rs`

**File:** `android_dmabuf.rs`  
**Issue:** `FromRawFd` and `RawFd` imports were unused  
**Fix:** Changed `use std::os::fd::{FromRawFd, IntoRawFd, OwnedFd, RawFd};` to `use std::os::fd::{IntoRawFd, OwnedFd};`  
**Impact:** Removed 2 unused import warnings

## 8. Remaining Warnings (Documented)

The following warnings remain in the codebase. These are low-priority unused import warnings that do not affect compilation or functionality:

| Crate | File | Unused Items |
|-------|------|-------------|
| mai-android-runtime | `src/lib.rs` | `async_trait::async_trait`, `std::time::SystemTime`, `uuid::Uuid`, `std::sync::Arc`, `std::sync::Mutex`, `self`, `AtomicBool`, `AtomicU64`, `AudioStream` |
| mai-android-platform | `src/lib.rs` | `HashMap`, `PathBuf`, `Arc`, `AtomicBool`, `AtomicU64`, `Ordering`, `Duration`, `Instant`, `SystemTime`, `rand::Rng`, `Deserialize`, `Serialize`, `Error`, `RwLock`, `mpsc`, `debug`, `error`, `info`, `warn`, `Uuid` |
| mai-android-platform | `src/container.rs` | `PathBuf`, `Instant`, `SystemTime`, `Deserialize`, `Serialize`, `Error`, `mpsc`, `debug`, `error`, `info`, `warn`, `NetworkConfig`, `NetworkConfig as SuperNetworkConfig`, `NetworkMode`, `StorageConfig`, `StorageConfig as SuperStorageConfig`, `StorageDriver` |
| mai-android-platform | `src/image.rs` | `AtomicU64`, `Duration`, `Instant`, `Deserialize`, `Serialize`, `Error`, `mpsc`, `debug`, `error`, `info`, `warn`, `Uuid` |
| mai-android-platform | `src/network.rs` | `PathBuf`, `AtomicU64`, `Duration`, `Instant`, `SystemTime`, `Deserialize`, `Serialize`, `Error`, `mpsc`, `debug`, `error`, `info`, `warn`, `Uuid`, `PortMapping`, `Protocol` |
| mai-android-platform | `src/properties.rs` | `AtomicBool`, `AtomicU64`, `Duration`, `Instant`, `mpsc`, `debug`, `error`, `info`, `warn`, `Uuid` |
| mai-android-platform | `src/storage.rs` | `AtomicBool`, `AtomicU64`, `Duration`, `Instant`, `Deserialize`, `Serialize`, `Error`, `mpsc`, `debug`, `error`, `info`, `warn`, `Uuid` |
| mai-security-manager | `src/lib.rs` | `AtomicBool`, `AtomicU64`, `cutils::native_handle_t`, `duration`, `Error`, `mpsc`, `debug`, `error`, `info`, `warn`, `Uuid` |
| mai-security-manager | `src/capabilities.rs` | `debug`, `warn` |
| mai-security-manager | `src/permissions.rs` | `SecurityError`, `debug`, `warn` |
| mai-security-manager | `src/sandbox.rs` | `error` |
| mai-security-manager | `src/seccomp.rs` | `debug`, `error`, `warn` |
| mai-notification-bridge | `src/lib.rs` | `AndroidSurface`, `SurfaceConfig`, `WindowBridgeError`, `WindowId`, `WindowId`, `HashMap`, `Arc`, `AtomicBool`, `AtomicU64`, `Ordering`, `Instant`, `SystemTime`, `RwLock`, `mpsc`, `debug`, `error`, `info`, `warn`, `Uuid` |
| mai-notification-bridge | `src/notification_manager.rs` | `NotificationPriority`, `Visibility`, `debug`, `warn` |
| mai-notification-bridge | `src/wayland_notifications.rs` | `ClipboardFormat`, `SystemTime`, `debug`, `warn` |
| mai-notification-bridge | `src/lib.rs` | `HashMap`, `AtomicU64`, `Instant`, `RwLock`, `mpsc`, `debug`, `error`, `info`, `warn`, `Uuid` |
| mai-clipboard-bridge | `src/android_clipboard.rs` | `SystemTime` |
| mai-clipboard-bridge | `src/sync.rs` | `ClipboardSource`, `HashMap`, `RwLock`, `debug` |
| mai-clipboard-bridge | `src/wayland_clipboard.rs` | `ClipboardFormat`, `SystemTime` |
| mai-clipboard-bridge | `src/lib.rs` | `HashMap`, `AtomicU64`, `Instant`, `RwLock`, `mpsc`, `debug`, `error`, `info`, `warn`, `Uuid` |
| mai-package-manager | `src/apk_installer.rs` | `Deserialize`, `Serialize`, `Error`, `RwLock`, `mpsc`, `debug`, `error`, `info`, `warn`, `InstallProgress`, `InstallRequest`, `InstallStatus`, `RemoveRequest`, `SearchQuery`, `SearchResult`, `apk`, `HashMap` |
| mai-package-manager | `src/aur_backend.rs` | `HashMap`, `Arc`, `Error`, `RwLock`, `mpsc`, `debug`, `error`, `info`, `warn`, `Uuid`, `Architecture`, `InstallProgress`, `InstallRequest`, `InstallStatus`, `PackageInfo`, `PackageManagerError`, `PackageManagerResult`, `PackageSource`, `RemoveRequest`, `SearchQuery`, `SearchResult` |
| mai-package-manager | `src/flatpak_backend.rs` | `HashMap`, `Arc`, `Error`, `RwLock`, `mpsc`, `debug`, `error`, `info`, `warn`, `Uuid`, `Architecture`, `InstallProgress`, `InstallRequest`, `InstallStatus`, `PackageInfo`, `PackageManagerError`, `PackageManagerResult`, `PackageSource`, `RemoveRequest`, `SearchQuery`, `SearchResult` |
| mai-package-manager | `src/types.rs` | `HashMap`, `PathBuf`, `Ordering`, `Deserialize`, `Serialize`, `debug`, `error`, `info`, `warn` |
| mai-package-manager | `src/lib.rs` | `PathBuf`, `Ordering`, `Deserialize`, `Serialize`, `debug`, `error`, `info`, `warn` |
| mai-core | `src/lib.rs` | `AppState` |
| mai-core | `src/runtime_driver.rs` | `AppState` |

## 9. Files Changed

- `android/mai-graphics-bridge/src/android_dmabuf.rs` - Fixed unused imports
- `android/mai-graphics-bridge/src/android_listener.rs` - Fixed unused imports and unused function
- `android/mai-graphics-bridge/src/wayland_connection.rs` - Fixed unreachable pattern
- `android/mai-android-runtime/src/lib.rs` - Fixed unused imports

## 10. Verification

| Check | Command | Result |
|-------|---------|--------|
| Format | `cargo fmt --all -- --check` | exit 0 (PASS) |
| Check | `cargo check --workspace --all-targets` | exit 0 (PASS) |
| Clippy | `cargo clippy --workspace --all-targets` | exit 0, 0 errors (PASS) |
| Test | `cargo test --workspace` | 139 passed, 0 failed (PASS) |

## 11. Next Steps

Proceed to Phase M3.13-E — Component Validation.
