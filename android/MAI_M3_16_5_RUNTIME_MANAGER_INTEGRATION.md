# MAI M3.16.5 — MAI Runtime Manager Integration

**Status:** SOURCE EXISTS — NOT RUNTIME TESTED  
**Date:** 2026-11-21  
**Dependency:** Android container not running (see M3.16.3)

---

## 1. MAI Runtime Manager — Source Code Status

The `mai-android-runtime` crate contains the `AndroidRuntime` implementation with the following capabilities:

| Capability | Method | Status |
|------------|--------|--------|
| Container management | `with_container_manager()` | SOURCE EXISTS |
| Window bridge | `with_window_bridge()` | SOURCE EXISTS |
| Graphics bridge | `with_graphics_enabled()`, `with_graphics_service()` | SOURCE EXISTS |
| Audio backend | `with_audio_backend()`, `with_android_audio()` | SOURCE EXISTS |
| Input handler | `with_input_handler()` | SOURCE EXISTS |
| Launch app | `launch_app()` | SOURCE EXISTS |
| Stop app | `stop_app()` | SOURCE EXISTS |
| Pause app | `pause_app()` | SOURCE EXISTS |
| Resume app | `resume_app()` | SOURCE EXISTS |
| Get app PID | `app_pid()` | SOURCE EXISTS |
| Present DMA-BUF | `present_android_buffer()` | SOURCE EXISTS |

---

## 2. AndroidRuntimeDriver Trait

The `AndroidRuntimeDriver` trait is defined in `mai-core` and implemented by `AndroidRuntime` in `mai-android-runtime`:

| Trait Method | Return Type | Implementation |
|--------------|-------------|----------------|
| `launch_app(&self, &AppId)` | `MaiResult<u32>` | `launch_app_inner()` |
| `stop_app(&self, &AppId)` | `MaiResult<()>` | `stop_app_inner()` |
| `pause_app(&self, &AppId)` | `MaiResult<()>` | `pause_app_inner()` |
| `resume_app(&self, &AppId)` | `MaiResult<()>` | `resume_app_inner()` |
| `app_pid(&self, &AppId)` | `MaiResult<Option<u32>>` | `app_pid_inner()` |

---

## 3. Runtime State Tracking

| State | Enum Value | Description |
|-------|-----------|-------------|
| Stopped | `AppProcessState::Stopped` | App not running |
| Starting | `AppProcessState::Starting` | App being launched |
| Running | `AppProcessState::Running` | App is running |
| Stopping | `AppProcessState::Stopping` | App is being stopped |
| Crashed | `AppProcessState::Crashed` | App crashed |

---

## 4. Unit Tests (11 tests, all passing)

| Test | Description | Status |
|------|-------------|--------|
| android_runtime_constructs_without_container | Construction without container | PASS |
| app_process_info_default | Default AppProcessInfo values | PASS |
| parse_pid_from_am_output_works | PID parsing from am output | PASS |
| parse_pid_from_am_output_missing | PID parsing with no PID | PASS |
| launch_app_without_container_is_resource_unavailable | Launch without container returns error | PASS |
| stop_app_without_container_is_resource_unavailable | Stop without container returns error | PASS |
| app_pid_without_app_is_not_found | PID lookup for unknown app | PASS |
| event_translator_default_constructs | EventTranslator construction | PASS |
| present_buffer_without_graphics_service_is_resource_unavailable | Present without graphics service | PASS |
| attaching_graphics_service_enables_graphics | Graphics service attachment | PASS |
| present_buffer_rejects_mismatched_surface_id | Surface ID validation | PASS |

---

## 5. Integration Requirements (Not Yet Tested)

| Integration | Requirement | Status |
|-------------|-------------|--------|
| Container lifecycle | Start/stop Waydroid container | NOT TESTED |
| Binder communication | Binder transactions with Android services | NOT TESTED |
| App launch via `am start` | Launch Android activity in container | NOT TESTED |
| DMA-BUF presentation | Present Android buffer via Wayland | NOT TESTED |
| App lifecycle monitoring | Track app process state | NOT TESTED |

---

## 6. Files Created

- `android/MAI_M3_16_5_RUNTIME_MANAGER_INTEGRATION.md` — this document

No source code changes.