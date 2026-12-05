# MAI M3.17.8 — MAI Runtime Manager and APK Validation

**Status:** SOURCE EXISTS — NOT RUNTIME TESTED  
**Date:** 2026-11-21  
**VM:** `marklinux-main` — Boots normally, SSH connectivity not verified

---

## 1. MAI Runtime Manager — Source Code Status

The `mai-android-runtime` crate contains the `AndroidRuntime` implementation:

| Capability | Method | Status |
|------------|--------|--------|
| Container management | `with_container_manager()` | SOURCE EXISTS |
| Window bridge | `with_window_bridge()` | SOURCE EXISTS |
| Graphics bridge | `with_graphics_enabled()` | SOURCE EXISTS |
| Audio backend | `with_audio_backend()` | SOURCE EXISTS |
| Input handler | `with_input_handler()` | SOURCE EXISTS |
| Launch app | `launch_app()` | SOURCE EXISTS |
| Stop app | `stop_app()` | SOURCE EXISTS |
| Pause app | `pause_app()` | SOURCE EXISTS |
| Resume app | `resume_app()` | SOURCE EXISTS |
| Get app PID | `app_pid()` | SOURCE EXISTS |
| Present DMA-BUF | `present_android_buffer()` | SOURCE EXISTS |

---

## 2. Unit Tests (11 tests, all passing)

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

## 3. APK Package Manager — Source Code Status

| Capability | Method | Status |
|------------|--------|--------|
| APK metadata inspection | `inspect_apk()` | SOURCE EXISTS |
| Package installation | `install_apk()` | SOURCE EXISTS |
| Package removal | `remove_package()` | SOURCE EXISTS |
| Package listing | `list_installed_packages()` | SOURCE EXISTS |
| Package update | `update_package()` | SOURCE EXISTS |

---

## 4. Runtime State Classification

| State | Enum Value |
|-------|-----------|
| Stopped | `AppProcessState::Stopped` |
| Starting | `AppProcessState::Starting` |
| Running | `AppProcessState::Running` |
| Stopping | `AppProcessState::Stopping` |
| Crashed | `AppProcessState::Crashed` |

---

## 5. Files Created

- `android/MAI_M3_17_8_RUNTIME_APK_VALIDATION.md` — this document

No source code changes.