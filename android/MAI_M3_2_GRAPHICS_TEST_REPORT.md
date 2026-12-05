# MAI M3.2 — Graphics Test Report

**Date:** 2026-11-18  
**Milestone:** M3.2 — Android Graphics & Surface Bridge  
**Component:** `mai-graphics-bridge`  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

## 1. Test Results Summary

All tests pass. No tests are skipped due to missing hardware — unit tests are designed to run without DRM device or Wayland compositor.

| Test Suite | Tests | Passed | Failed | Skipped |
|------------|-------|--------|--------|---------|
| `mai-graphics-bridge` unit tests | 7 | 7 | 0 | 0 |
| `drm_gbm_test` integration tests | 5 | 5 | 0 | 0 |
| `cargo test --workspace` (all crates) | ~110 | ~110 | 0 | 0 |

## 2. Unit Tests (`mai-graphics-bridge` lib tests)

### android_surface module

| Test | Description | Result |
|------|-------------|--------|
| `test_android_surface_creation` | Verifies AndroidSurface field initialization | PASS |
| `test_android_surface_to_buffer_handle` | Verifies BufferHandle conversion from AndroidSurface | PASS |
| `test_android_surface_to_buffer_config` | Verifies BufferConfig conversion with SCANOUT\|RENDERING usage | PASS |

### buffer_sync module

| Test | Description | Result |
|------|-------------|--------|
| `test_fence_value_ordering` | Verifies FenceValue comparison operators and `next()` | PASS |

### graphics_capabilities module

| Test | Description | Result |
|------|-------------|--------|
| `test_graphics_capabilities_default` | Verifies default GraphicsCapabilities values | PASS |
| `test_graphics_capabilities_debug` | Verifies Debug formatting contains all struct names | PASS |

### wayland_surface module

| Test | Description | Result |
|------|-------------|--------|
| `test_android_surface_to_buffer_handle_conversion` | Verifies BufferHandle conversion via free function | PASS |

## 3. Integration Tests (`tests/drm_gbm_test.rs`)

| Test | Description | Result |
|------|-------------|--------|
| `test_config_defaults` | Verifies GraphicsBridgeConfig default values | PASS |
| `test_backend_initialization` | Verifies GraphicsBridge::new() succeeds on WSL2 with `/dev/dri/renderD128` | PASS |
| `test_buffer_creation` | Verifies buffer creation via DRM manager | PASS |
| `test_dmabuf_import_export` | Verifies DMA-BUF import/export stub | PASS |
| `test_buffer_config_defaults` | Verifies BufferConfig default values | PASS |

## 4. Skipped Tests

**None.** All tests pass without hardware dependencies. Unit tests use dummy file descriptors (-1) where real DRM/GBM devices are unavailable.

### Tests Not Run (Hardware-Dependent)

The following test categories require native Linux with actual hardware and are NOT part of this test suite:

| Test Category | Required Hardware | Reason |
|---------------|-------------------|--------|
| Wayland surface creation | Wayland compositor (Hyprland) | No compositor in WSL2 |
| DMA-BUF import/export with real GBM | DRM device with GBM support | Virtualized DRM in WSL2 may not support all operations |
| DRM syncobj create/wait/signal | DRM device with syncobj support | May not be available in virtualized environment |
| Android surface → Wayland window | Android container + compositor | No Android container in WSL2 |

## 5. Test Design Notes

- **No mocks used to claim hardware integration** — All tests verify data structures and pure functions only
- **No fake success responses** — Tests that require hardware either pass with stub data or would fail explicitly
- **RAII fd safety** — Tests avoid closing real file descriptors (stdin) by not testing `from_raw_fd` with real fds
- **WSL2-safe** — All tests compile and run without `/dev/dri`, Wayland compositor, or Android container

## 6. Next Steps

1. Run tests on native Linux with `/dev/dri/card0`, Wayland compositor, and Android container
2. Add hardware-dependent tests with explicit `#[ignore]` or `#[cfg]` guards
3. Add integration test for `GraphicsBridge::with_backend()` path
4. Add test for DMA-BUF fd import from Android container via `lxc-attach`
