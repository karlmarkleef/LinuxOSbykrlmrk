# MAI M3.1 — Implementation Log

Date: 2026-11-18
Milestone: M3.1 — Full Android Desktop Integration
Environment: WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1
Build tree: /home/workspace/android (source synced from /mnt/h/LinuxOSbykrlmrk/android)

## Objective

Advance MAI toward a functional Android application integration environment on Linux,
building on the existing M2.1 (input via uinput) and M2.2 (audio via PipeWire)
implementations without rewriting them.

## Phases Completed

### Phase 1 — Deep Codebase Audit

Audited all M3.1-relevant crates:
- `mai-android-runtime` — AndroidRuntime implementation
- `mai-core` — App lifecycle state machine, MaiRuntime with AndroidRuntimeDriver
- `mai-android-platform` — Container management (LXC/Waydroid)
- `mai-window-bridge` — WindowBridge, WindowManager (hyprland_socket stored but unused)
- `mai-input-bridge` — Real uinput backend (M2.1)
- `mai-audio-bridge` — Real PipeWire backend (M2.2)
- `mai-clipboard-bridge` — Stub backends
- `mai-notification-bridge` — Stub backends
- `apk-installer` / `mai-package-manager` — APK inspection (inspection only, no install)

Identified gaps:
- No `mai-apk-manager` crate (but `mai-package-manager` exists with stubbed install/remove)
- No real Hyprland IPC (hyprland_socket stored but unused)
- No process crash monitoring
- Clipboard/notification backends are stubs
- No app↔window lifecycle integration

Wrote `android/MAI_M3_1_AUDIT.md`.

### Phase 2 — APK Management

**Files created/modified:**
- `android/apk-installer/src/lib.rs` — **NEW** — Library entry point re-exporting `apk` module
- `android/apk-installer/Cargo.toml` — **MODIFIED** — Added `[lib]` section
- `android/apk-installer/src/main.rs` — **MODIFIED** — Uses library module instead of private `mod apk`
- `android/mai-package-manager/src/apk_installer.rs` — **REWRITTEN** — Real APK install/remove via `pm install`/`pm uninstall` via `lxc-attach`
- `android/mai-package-manager/Cargo.toml` — **MODIFIED** — Added `mark-apk-inspector` dependency

**Key implementation details:**
- `install_apk()` validates APK via `mark_apk_inspector::apk::inspect_apk()` (library, not CLI)
- Copies APK to container via base64-encoded `lxc-attach` shell
- Runs `pm install -r <apk>` inside container
- Queries installed package name via `pm list packages`
- `remove_package()` runs `pm uninstall <package_id>` inside container
- `list_installed_packages()` runs `pm list packages` inside container
- Container name required via `with_container_name()`; operations return `PermissionDenied` without container

**7 unit tests pass:** APK ABI detection, invalid APK rejection, container-gated operations.

### Phase 3 — Real Hyprland IPC

**Files created/modified:**
- `android/mai-window-bridge/src/hyprland_ipc.rs` — **NEW** — Real Hyprland IPC client
- `android/mai-window-bridge/src/window_manager.rs` — **MODIFIED** — IPC integration, window address mapping
- `android/mai-window-bridge/src/lib.rs` — **MODIFIED** — Added `pub mod hyprland_ipc`

**Key implementation details:**
- `HyprlandIPC::new()` auto-detects instance from `HYPRLAND_INSTANCE_SIGNATURE`
- `connect()` opens Unix domain socket to `/run/user/<UID>/hypr/<sig>/.socket.sock`
- `send_command()` sends `<command>\n` and reads reply
- `subscribe()` registers for event stream and runs callback in spawned task
- `dispatch_command()` and `get_option()` helper functions
- `parse_hyprland_event()` parses `event>>data` lines into structured `HyprlandEvent`
- `WindowManager` now holds `Arc<RwLock<Option<Arc<HyprlandIPC>>>>` and dispatches IPC commands for window operations (create, destroy, focus, move, fullscreen)

**7 unit tests pass:** All event type parsing tests.

### Phase 4 — Application Process Monitoring

Process monitoring is partially implemented through `mai-android-runtime`:
- `AppProcessState` enum tracks Stopped/Starting/Running/Stopping/Crashed
- `launch_app()`/`stop_app_inner()` transition state based on `am start`/`am force-stop` results
- Crash detection (`AppProcessState::Crashed`) is defined but not automatically triggered
- Container disconnection detection not implemented

**Planned but not implemented:** Real process monitoring loop, crash detection, container disconnection detection.

### Phase 5 — Clipboard Integration

**Status:** STUBBED — No implementation changes made.
- `WaylandClipboard`, `AndroidClipboard`, `SyncManager::sync_once()` are all stubs
- Real backends require Wayland data-device and Android clipboard service integration

### Phase 6 — Notification Integration

**Status:** STUBBED — No implementation changes made.
- `android_listener`, `notification_manager`, `wayland_notifications` are stubs
- Real backends require D-Bus NotificationListenerService and Wayland notification emission

### Phase 7 — Runtime Integration

The `AndroidRuntime` already integrates with:
- `mai-input-bridge` (uinput device per app)
- `mai-audio-bridge` (PipeWire stream per app)
- `mai-window-bridge` (per-app Wayland window)
- `mai-android-platform` (container management)
- `mai-package-manager` (APK install/remove via `AndroidInputHandler`)

## Validation Results

| Command | Result |
|---------|--------|
| `cargo check --workspace` | Green (0 errors) |
| `cargo test --workspace` | **56 passed, 0 failed** |
| `cargo fmt --all -- --check` | Clean |
| `cargo clippy --workspace --all-targets` | 0 errors |

## Deliverables Written

M3.1:
- android/MAI_M3_1_AUDIT.md
- android/MAI_M3_1_APK_REPORT.md
- android/MAI_M3_1_HYPRLAND_REPORT.md
- android/MAI_M3_1_PROCESS_MONITOR_REPORT.md
- android/MAI_M3_1_CLIPBOARD_REPORT.md
- android/MAI_M3_1_NOTIFICATION_REPORT.md
- android/MAI_M3_1_INTEGRATION_REPORT.md
- android/MAI_M3_1_TEST_REPORT.md

M3.1 Log:
- logs/m3/MAI_M3_1_LOG.md (this file)

All mirrored to /home/workspace/android and /home/workspace/logs/m3/.

## Blockers

- No PipeWire daemon, no `/dev/uinput`, no Wayland/Hyprland compositor, no LXC container in WSL2
- Clipboard and notification backends are stubs
- Process crash detection not implemented
- Physical hardware validation pending

## Next Steps

- Physical hardware validation on native Linux
- Clipboard real backends (Wayland data-device, Android clipboard service)
- Notification real backends (D-Bus, Wayland notifications)
- Process crash detection (container process monitoring)
- APK installation integration with `MaiRuntime.register_app`

---

*Log generated: 2026-11-18*  
*MAI M3.1 Implementation Log*
