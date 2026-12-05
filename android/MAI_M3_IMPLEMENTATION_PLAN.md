# MAI M3 — Implementation Plan

**Date:** 2026-11-18  
**Milestone:** M3 — Android Runtime & Desktop Integration  
**Supersedes:** `MAI_M3_ARCHITECTURE_AUDIT.md`  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

## 1. Implementation Order

M3 will be implemented in dependency order. Each stage is validated with `cargo check --workspace`, `cargo test --workspace`, `cargo fmt --all -- --check`, and `cargo clippy --workspace --all-targets` before proceeding.

| Stage | Component | Description | Validation |
|-------|-----------|-------------|------------|
| B1 | Architecture audit + plan | `MAI_M3_ARCHITECTURE_AUDIT.md` + this file | N/A (docs) |
| B2 | `mai-android-runtime` crate | New workspace crate: app→ART process binding, lifecycle driver | check/test/fmt/clippy |
| B3 | mai-core integration | Add `AndroidRuntimeDriver` trait + `set_runtime_driver` to `MaiRuntime` | check/test/fmt/clippy |
| B4 | APK management | `mark-apk-install` binary (install/remove) building on `mark-apk-inspect` | check/test/fmt/clippy |
| B5 | M2 hardware integration | Route app audio→PipeWire, input→uinput from runtime | check/test/fmt/clippy |
| B6 | Window bridge real integration | Wire `WindowBridge` to app lifecycle; Hyprland IPC stub documented | check/test/fmt/clippy |
| B7 | Clipboard + notifications | Real Wayland clipboard + D-Bus notification backends | check/test/fmt/clippy |
| B8 | Application lifecycle | End-to-end install→launch→run→stop→uninstall flow | check/test/fmt/clippy |
| Final | Workspace validation + reports | Full workspace validation, write all M3 reports | check/test/fmt/clippy |

## 2. Stage B2 — `mai-android-runtime` crate (NEW)

**Crate:** `android/mai-android-runtime`  
**Dependencies:** `mai-core`, `mai-window-bridge`, `mai-input-bridge`, `mai-audio-bridge`, `mai-android-platform`, workspace deps (tokio, anyhow, thiserror, serde, uuid, tracing).

### 2.1 `AndroidRuntimeDriver` trait

Defined in `mai-android-runtime` (not mai-core, to avoid circular dep). mai-core gets a setter:

```rust
// In mai-core: MaiRuntime::set_runtime_driver(Box<dyn AndroidRuntimeDriver>)
pub trait AndroidRuntimeDriver: Send + Sync {
    async fn launch_app(&self, app_id: &AppId) -> Result<u32, MaiError>;   // returns PID
    async fn stop_app(&self, app_id: &AppId) -> Result<(), MaiError>;
    async fn pause_app(&self, app_id: &AppId) -> Result<(), MaiError>;
    async fn resume_app(&self, app_id: &AppId) -> Result<(), MaiError>;
    async fn app_pid(&self, app_id: &AppId) -> Option<u32>;
}
```

### 2.2 `AndroidRuntime` struct

- Holds `Arc<AndroidContainerManager>` (container host), `Arc<WindowBridge>`, `Arc<AndroidInputHandler>` (uinput), `Arc<PipeWireBackend>` (audio).
- `launch_app`: runs `am start <package>/<activity>` inside the container via `lxc-attach`, captures PID, creates PipeWire stream + uinput device association, emits `AppStarted`.
- `stop_app`: runs `am force-stop <package>`, destroys PipeWire stream, closes uinput association, emits `AppStopped`.
- Tracks `app_id → (pid, window_id, audio_stream_id)` in an `RwLock<HashMap>`.

### 2.3 Tests

- `test_android_runtime_constructs_without_container` — construction works without LXC/container.
- `test_launch_app_skips_without_container` — skips when no container (WSL2).
- `test_stop_app_without_container_is_error` — returns `ResourceUnavailable`.

## 3. Stage B3 — mai-core integration

### 3.1 Changes to `mai-core/src/lib.rs`

Add to `MaiRuntime`:

```rust
pub fn set_runtime_driver(&self, driver: Box<dyn AndroidRuntimeDriver>);
```

And wire `AppCommand::Start`/`Stop` in `handle_command` to call the driver when set. When no driver is set, `Start`/`Stop` transition state but log a warning (graceful degradation — no fake launch).

**Non-breaking:** Existing `AppCommand::Start` behavior (state transition only) is preserved when no driver is configured.

### 3.2 Tests

- `test_set_runtime_driver_without_driver_is_noop` — `Start` with no driver transitions state without error.
- `test_runtime_driver_set_and_retrieved` — driver can be set.

## 4. Stage B4 — APK management

**Binary:** `mark-apk-install` (in `apk-installer/` or new crate).

### 4.1 `apk-install` subcommand

Building on `mark-apk-inspect` (`apk.rs`):

- `apk-install <path>` — validate APK, extract package name/activity from `AndroidManifest.xml`, register app in `MaiRuntime`, copy APK to app store (`/var/lib/mai/apps/`).
- `apk-remove <package>` — remove from app store, unregister from runtime.

Uses `mark-apk-inspect`'s `apk.rs` as a library (refactor `apk.rs` into `lib.rs` + `main.rs`).

### 4.2 Tests

- Unit tests for APK validation (valid/invalid APK).
- Integration tests skip without actual APK files (no fake installation).

## 5. Stage B5 — M2 hardware integration (input/audio routing)

### 5.1 Audio routing (`audio_routing.rs` in mai-android-runtime)

- `launch_app` creates a PipeWire playback stream via `PipeWireBackend::open_stream` (Audio/Sink, F32LE stereo, 48kHz).
- Store `AudioStream` id in app runtime info.
- Provide `app_audio_write(app_id, data)` / `app_audio_read(app_id, buffer)` that delegate to `PipeWireBackend::write_stream`/`read_stream`.

### 5.2 Input routing (`input_routing.rs` in mai-android-runtime)

- `launch_app` associates the app with the uinput device (`AndroidInputHandler`).
- Provide `app_input_inject(app_id, event)` that translates Android input → Linux via `EventTranslator::translate_android_to_linux` then `AndroidInputHandler::inject_event`.

### 5.3 Tests

- Daemon-gated: skip when no PipeWire/uinput (WSL2).
- Unit tests for format conversion and event translation routing logic.

## 6. Stage B6 — Window bridge integration

### 6.1 Changes

- `WindowBridge::create_app_window` already exists. Wire `AndroidRuntime::launch_app` → `WindowBridge::create_app_window` → store `window_id` in `AppHandle`.
- `AndroidRuntime::stop_app` → `WindowBridge::close_window` → clear `window_id`.
- Hyprland IPC: document that `hyprland_socket` is stored but real `hyprctl` IPC is deferred (stub, honest).

### 6.2 Tests

- `test_window_created_on_app_launch` — unit test with mock/mock-less verification (skip without compositor).

## 7. Stage B7 — Clipboard + notifications

### 7.1 Clipboard

- Replace `WaylandClipboard`/`AndroidClipboard` stubs with real Wayland data-device (`wayland-client`) and Android clipboard-service bindings.
- `ClipboardBridge::set_content` writes to both; `get_content` reads from source of truth.
- `SyncManager::sync_once` performs actual bidirectional sync.

### 7.2 Notifications

- `android_listener.rs`: bind to Android `NotificationListenerService` via D-Bus (`zbus`, already a dep).
- `wayland_notifications.rs`: emit Wayland notifications (layer-shell surface) — stubbed honestly if compositor unavailable.
- Isolation: notifications tagged with `package_name`; no cross-app data leakage.

### 7.3 Tests

- Clipboard unit tests (format conversion, size limits).
- Notification unit tests (category/priority validation).
- Daemon-gated integration tests skip without D-Bus/Wayland.

## 8. Stage B8 — Application lifecycle

### 8.1 End-to-end flow

1. `apk-install` → app registered in `MaiRuntime` (Stopped).
2. `MaiRuntime::send_command(StartApp(app_id))` → `AndroidRuntimeDriver::launch_app` → process started (Running), window created.
3. User closes window → `WindowBridge::close_window` → `AndroidRuntime::stop_app` → `AppCommand::Stop` → process stopped (Stopped).
4. `apk-remove` → app unregistered.

### 8.2 Resource cleanup

- On `stop_app`: PipeWire stream closed, uinput association released, window destroyed.
- On app crash (detected via container process exit): `AppState::Crashed`, resources released.

## 9. Tests by Component

| Component | Unit tests | Integration tests | Daemon/HW gated? |
|-----------|-----------|-------------------|------------------|
| mai-android-runtime | construct, driver trait | launch/stop (skip without container) | Yes |
| mai-core integration | driver set/noop | Start/Stop with driver | No |
| apk-install | APK validation | install/remove (skip without APK) | No |
| audio_routing | format conversion | PipeWire stream (skip without daemon) | Yes |
| input_routing | event translation | uinput injection (skip without /dev/uinput) | Yes |
| window_bridge | window state | compositor connection (skip without Hyprland) | Yes |
| clipboard | format/size limits | D-Bus/Wayland sync (skip without desktop) | Yes |
| notifications | category/priority | D-Bus listener (skip without Android) | Yes |

## 10. WSL2 Strategy

- All hardware-dependent integration tests **skip explicitly** when the resource is unavailable (no `/dev/uinput`, no PipeWire daemon, no Hyprland, no container, no D-Bus).
- Skipped is **never** counted as passed.
- `cargo check` / `cargo test --lib` / `cargo clippy` / `cargo fmt` must remain green on WSL2.
- Native Linux validation procedures are documented in `MAI_M2_HARDWARE_VALIDATION.md` (Track A).

## 11. Deliverables

| File | Purpose |
|------|---------|
| `android/MAI_M3_ARCHITECTURE_AUDIT.md` | Component audit (done) |
| `android/MAI_M3_IMPLEMENTATION_PLAN.md` | This plan |
| `android/MAI_M3_CORE_REPORT.md` | mai-android-runtime + mai-core integration |
| `android/MAI_M3_ANDROID_PLATFORM_REPORT.md` | Container/platform integration |
| `android/MAI_M3_APK_MANAGEMENT_REPORT.md` | APK install/remove |
| `android/MAI_M3_WINDOW_BRIDGE_REPORT.md` | Window bridge + Hyprland |
| `android/MAI_M3_CLIPBOARD_NOTIFICATION_REPORT.md` | Clipboard + notifications |
| `android/MAI_M3_TEST_REPORT.md` | Test results |
| `logs/m3/MAI_M3_LOG.md` | Implementation log |

All mirrored to `/home/workspace`.

---

*Plan generated: 2026-11-18*  
*MAI M3 Implementation Plan*
