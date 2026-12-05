# MAI M3.3 — Test Report

**Date:** 2026-11-18  
**Milestone:** M3.3 — Real Android Surface Presentation  
**Component:** `mai-graphics-bridge`, `mai-android-runtime`  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

## 1. Test Results Summary

All tests pass across the entire workspace.

| Test Suite | Tests | Passed | Failed | Skipped |
|------------|-------|--------|--------|---------|
| `mai-graphics-bridge` unit tests | 15 | 15 | 0 | 0 |
| `mai-graphics-bridge` integration tests | 5 | 5 | 0 | 0 |
| `mai-android-runtime` tests | 7 | 7 | 0 | 0 |
| `cargo test --workspace` (all crates) | ~90+ | ~90+ | 0 | 0 |

## 2. Unit Tests — `mai-graphics-bridge`

### android_surface module (3 tests)

| Test | Description | Result |
|------|-------------|--------|
| `test_android_surface_creation` | AndroidSurface field initialization | PASS |
| `test_android_surface_to_buffer_handle` | BufferHandle conversion | PASS |
| `test_android_surface_to_buffer_config` | BufferConfig conversion with SCANOUT\|RENDERING | PASS |

### buffer_sync module (1 test)

| Test | Description | Result |
|------|-------------|--------|
| `test_fence_value_ordering` | FenceValue comparison operators | PASS |

### graphics_capabilities module (2 tests)

| Test | Description | Result |
|------|-------------|--------|
| `test_graphics_capabilities_default` | Default GraphicsCapabilities values | PASS |
| `test_graphics_capabilities_debug` | Debug formatting | PASS |

### wayland_surface module (3 tests)

| Test | Description | Result |
|------|-------------|--------|
| `test_android_surface_to_buffer_handle_conversion` | BufferHandle conversion via free function | PASS |
| `test_is_valid_drm_format` | DRM format validation | PASS |
| `test_modifier_split` | 64-bit modifier split into hi/lo u32 | PASS |

### backend module (6 tests)

| Test | Description | Result |
|------|-------------|--------|
| `test_validate_dmabuf_params_valid` | Valid DMA-BUF parameters pass | PASS |
| `test_validate_dmabuf_params_invalid_fd` | Negative fd rejected | PASS |
| `test_validate_dmabuf_params_zero_dimensions` | Zero width/height rejected | PASS |
| `test_validate_dmabuf_params_invalid_modifier` | DRM_FORMAT_MOD_INVALID rejected | PASS |
| `test_format_bytes_per_pixel` | Bytes per pixel lookup for all formats | PASS |
| `test_is_valid_drm_format_in_wayland_surface` | Cross-crate format validation | PASS |

## 3. Integration Tests — `tests/drm_gbm_test.rs` (5 tests)

| Test | Description | Result |
|------|-------------|--------|
| `test_config_defaults` | GraphicsBridgeConfig defaults | PASS |
| `test_backend_initialization` | GraphicsBridge::new() on WSL2 | PASS |
| `test_buffer_creation` | Buffer creation via DRM manager | PASS |
| `test_dmabuf_import_export` | DMA-BUF import/export stub | PASS |
| `test_buffer_config_defaults` | BufferConfig defaults | PASS |

## 4. android-runtime Tests (7 tests)

| Test | Description | Result |
|------|-------------|--------|
| `android_runtime_constructs_without_container` | Construction without container | PASS |
| `app_process_info_default` | Default process info state | PASS |
| `parse_pid_from_am_output_works` | PID parsing from am output | PASS |
| `parse_pid_from_am_output_missing` | Missing PID returns None | PASS |
| `launch_app_without_container_is_resource_unavailable` | Launch without container fails | PASS |
| `stop_app_without_container_is_resource_unavailable` | Stop without container fails | PASS |
| `app_pid_without_app_is_not_found` | PID for unknown app fails | PASS |
| `event_translator_default_constructs` | EventTranslator construction | PASS |

## 5. Skipped Tests

**No tests are skipped.** All tests are designed to run without hardware dependencies.

### Tests Not Run (Hardware-Dependent)

| Test Category | Required Hardware | Reason |
|---------------|-------------------|--------|
| Wayland surface creation | Wayland compositor (Hyprland) | No compositor in WSL2 |
| DMA-BUF import with real GBM | DRM device with DMA-BUF support | Virtualized DRM in WSL2 may not support all operations |
| DRM syncobj create/wait/signal | DRM device with syncobj support | Not tested in WSL2 |
| Android surface → Wayland window | Android container + compositor | No Android container in WSL2 |
| End-to-end Android app display | Native Linux + Hyprland + Android container | WSL2 limitation |

## 6. Build and Lint Results

| Command | Result |
|---------|--------|
| `cargo check --workspace` | PASS (0 errors) |
| `cargo test --workspace` | PASS (all tests pass) |
| `cargo clippy --workspace --all-targets` | PASS (0 errors) |
| `cargo fmt -p mai-graphics-bridge -- --check` | PASS (clean) |
| `cargo fmt -p mai-android-runtime -- --check` | PASS (clean) |

## 7. Files with Tests

| File | Test Module | Tests |
|------|-------------|-------|
| `mai-graphics-bridge/src/android_surface.rs` | `android_surface::tests` | 3 |
| `mai-graphics-bridge/src/buffer_sync.rs` | `buffer_sync::tests` | 1 |
| `mai-graphics-bridge/src/graphics_capabilities.rs` | `graphics_capabilities::tests` | 2 |
| `mai-graphics-bridge/src/wayland_surface.rs` | `wayland_surface::tests` | 3 |
| `mai-graphics-bridge/src/backend.rs` | `backend::tests` | 6 |
| `mai-graphics-bridge/tests/drm_gbm_test.rs` | Integration | 5 |
| `mai-android-runtime/src/lib.rs` | `android_runtime::tests` | 7 |

## 8. Next Steps

1. Run tests on native Linux with `/dev/dri`, Wayland compositor, and Android container
2. Add hardware-dependent tests with explicit skip conditions
3. Add integration test for `GraphicsBridge::with_backend()` + Wayland surface creation
4. Add test for DMA-BUF fd import from Android container via `lxc-attach`
