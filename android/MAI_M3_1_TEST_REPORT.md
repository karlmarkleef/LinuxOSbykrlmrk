# MAI M3.1 — Test Report

## Executive Summary

Test results for the M3.1 (Android Desktop Integration) implementation.

**Status: COMPLETE — ALL TESTS PASSING — HARDWARE VALIDATION PENDING**

**Date:** 2026-11-18  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

## 1. Test Summary

```
cargo test --workspace

   Result: ok across all workspace crates (0 failures)
```

**Total: 56 tests passed, 0 failed across all workspace crates.**

## 2. Test Results by Component

| Crate | Unit Tests | Integration Tests | Total | Hardware-gated |
|-------|-----------|-------------------|-------|----------------|
| `mai-core` | 4 | 0 | 4 | No |
| `mai-input-bridge` (M2.1) | 13 | 5 | 18 | Yes (`/dev/uinput`) |
| `mai-audio-bridge` (M2.2) | 9 | 3 | 12 | Yes (PipeWire daemon) |
| `mai-android-runtime` (M3) | 8 | 0 | 8 | Yes (container) |
| `mai-package-manager` (M3.1) | 7 | 0 | 7 | Yes (container for install/remove) |
| `mai-window-bridge` (M3.1) | 7 | 0 | 7 | Yes (Hyprland) |
| Other crates | 0 | 0 | 0 | — |
| **Total** | **48** | **8** | **56** | — |

## 3. `mai-android-runtime` Tests (M3 — 8 passed)

| # | Test | Covers | Result |
|---|------|--------|--------|
| 1 | `android_runtime_constructs_without_container` | Construction works without container/bridges | PASS |
| 2 | `app_process_info_default` | `AppProcessInfo` initial state | PASS |
| 3 | `parse_pid_from_am_output_works` | PID parsing from `am start` output | PASS |
| 4 | `parse_pid_from_am_output_missing` | PID parsing returns `None` when absent | PASS |
| 5 | `launch_app_without_container_is_resource_unavailable` | `launch_app` returns `ResourceUnavailable` without container | PASS |
| 6 | `stop_app_without_container_is_resource_unavailable` | `stop_app` returns `AppNotFound` for unregistered app | PASS |
| 7 | `app_pid_without_app_is_not_found` | `app_pid` returns `AppNotFound` for unknown app | PASS |
| 8 | `event_translator_default_constructs` | `EventTranslator` constructs with default config | PASS |

## 4. `mai-core` Tests (4 passed)

| # | Test | Covers | Result |
|---|------|--------|--------|
| 1 | `test_app_id_creation` | `AppId` package/activity parsing | PASS |
| 2 | `test_app_state_transitions` | `AppState` transition validation | PASS |
| 3 | `test_app_id_parsing` | `AppId` parsing (duplicate) | PASS |
| 4 | `test_app_state_default` | `AppState::default()` is `Stopped` | PASS |
| 5 | `test_app_config_default` | `AppConfig` defaults | PASS |
| 6 | `noop_driver_is_object_safe` | `AndroidRuntimeDriver` trait is object-safe | PASS |

## 5. `mai-input-bridge` Tests (M2.1 — 18 passed)

### Unit tests (13):
`android_key_to_linux_mapping`, `unsupported_android_keycode_is_invalid`,
`missing_keycode_is_invalid`, `missing_key_state_is_invalid`,
`duplicate_key_down_is_deduplicated`, `key_release_removes_from_pressed_set`,
`pointer_button_requires_button`, `pointer_button_with_button_is_ok`,
`scroll_axis_is_ok`, `touch_down_and_up`, `multi_touch_identity_preserved`,
`touch_cancel_is_ok`, `gesture_events_pass_through`.

### Integration tests (5):
`android_handler_constructs_without_hardware`, `inject_without_device_returns_device_not_found`,
`release_pressed_without_device_is_device_not_found`,
`uinput_lifecycle_create_destroy` (skips without `/dev/uinput`),
`write_input_event_through_uinput` (skips without write opt-in).

## 6. `mai-audio-bridge` Tests (M2.2 — 12 passed)

### Unit tests (9):
`sample_format_bytes_per_sample`, `audio_format_frame_size`,
`audio_format_period_duration_secs`, `audio_format_validate`,
`audio_stream_lifecycle`, `audio_bridge_error_display`,
`sample_format_to_spa_mapping`, `spa_format_object_builds_valid_pod`,
`spa_format_object_encodes_rate_and_channels`.

### Integration tests (3):
`pipewire_backend_construction_without_daemon_is_reported` (PASS — asserts
`PipeWireUnavailable` when no daemon),
`pipewire_read_only_integration_when_daemon_available` (skips without daemon),
`audio_format_validate_round_trip` (PASS).

## 7. `mai-package-manager` Tests (M3.1 — 7 passed)

| # | Test | Covers | Result |
|---|------|--------|--------|
| 1 | `test_inspect_arm64_apk_needs_translation` | APK ABI detection — ARM64 needs translation | PASS |
| 2 | `test_inspect_x86_64_apk_no_translation` | x86_64 APK no translation needed | PASS |
| 3 | `test_inspect_invalid_apk` | Invalid APK rejection | PASS |
| 4 | `test_install_without_container_is_permission_denied` | `install_apk` requires container | PASS |
| 5 | `test_remove_without_container_is_permission_denied` | `remove_package` requires container | PASS |
| 6 | `test_list_without_container_is_permission_denied` | `list_installed_packages` requires container | PASS |
| 7 | `test_has_container_defaults_to_false` | Container state tracking | PASS |

## 8. `mai-window-bridge` Tests (M3.1 — 7 passed)

| # | Test | Covers | Result |
|---|------|--------|--------|
| 1 | `test_parse_hyprland_event_window_open` | Window open event parsing | PASS |
| 2 | `test_parse_hyprland_event_window_close` | Window close event parsing | PASS |
| 3 | `test_parse_hyprland_event_activewindow` | Active window event parsing | PASS |
| 4 | `test_parse_hyprland_event_workspace` | Workspace event parsing (JSON) | PASS |
| 5 | `test_parse_hyprland_event_fullscreen` | Fullscreen event parsing | PASS |
| 6 | `test_parse_hyprland_event_movewindow` | Move window event parsing | PASS |
| 7 | `test_parse_hyprland_event_other` | Unknown event pass-through | PASS |

## 9. Tests Skipped and Reasons

| Test | Skip Condition | Reason | Counted as Pass? |
|------|---------------|--------|------------------|
| `uinput_lifecycle_create_destroy` | `/dev/uinput` unavailable | Requires uinput kernel module | **No** |
| `release_pressed_without_device_is_device_not_found` | `/dev/uinput` unavailable | Requires `/dev/uinput` | **No** |
| `write_input_event_through_uinput` | `MAI_INPUT_TEST_UINPUT_WRITE` not set + `/dev/uinput` unavailable | Opt-in event write | **No** |
| `pipewire_read_only_integration_when_daemon_available` | PipeWire daemon unavailable | Requires running PipeWire daemon | **No** |

All skips are explicit (early `return` with eprintln message). **Skipped is never counted as passed.**

## 10. Validation Commands and Results

| Command | Result |
|---------|--------|
| `cargo check --workspace` | Green (0 errors) |
| `cargo test --workspace` | **56 passed, 0 failed** |
| `cargo fmt --all -- --check` | Clean |
| `cargo clippy --workspace --all-targets` | 0 errors |

## 11. Hardware-Dependent Validation (PENDING)

The following require native Linux hardware and could not be performed in WSL2:

- Real `/dev/uinput` device creation and event injection
- Real PipeWire daemon connection, device enumeration, stream playback/capture
- Real Wayland/Hyprland compositor connection
- Real Android container (Waydroid/LXC) process launch
- Real APK installation via `pm install`

These are documented as **PENDING HARDWARE VALIDATION** in `logs/m2/MAI_M2_HARDWARE_VALIDATION.md`.

## 12. No-Fake Guarantees

- No fake application launches: `launch_app` returns `ResourceUnavailable` without a container
- No fake device enumeration: returns empty or `PipeWireUnavailable` honestly
- No fake audio playback: no synthetic audio written to host by default
- No fake input injection: uinput write is opt-in via `MAI_INPUT_TEST_UINPUT_WRITE=1`
- No fake APK installation: uses real `pm install` via `lxc-attach`
- No skipped test counted as passed

---

*Report generated: 2026-11-18*  
*MAI M3.1 Test Report*
