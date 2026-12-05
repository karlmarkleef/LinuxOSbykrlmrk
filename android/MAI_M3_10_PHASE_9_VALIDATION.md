# MAI M3.10 Phase 9 — Validation and Performance

**Status:** DESIGNED — NOT IMPLEMENTED  
**Date:** 2026-11-20  
**Baseline status (M3.8):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase defines the validation and performance testing framework for MAI M3.10. It covers regression tests, integration tests, real Android environment tests, and performance measurements.

No validation was performed during this phase — no hardware environment is available yet.

## 2. Regression Test Requirements

### 2.1 Rust Regression Tests

| Check | Command | Expected Result |
|-------|---------|-----------------|
| Format check | `cargo fmt --all -- --check` | exit 0 |
| Compilation check | `cargo check --workspace --all-targets` | exit 0 |
| Clippy check | `cargo clippy --workspace --all-targets` | exit 0, 0 errors |
| Unit tests | `cargo test --workspace` | All passed, 0 failed |

### 2.2 Android Agent Build Test

| Check | Command | Expected Result |
|-------|---------|-----------------|
| ARM64 build | `aarch64-linux-android35-clang++ ...` | Compiles and links |
| x86_64 build | `x86_64-linux-android35-clang++ ...` | Compiles and links |

## 3. Integration Test Requirements

### 3.1 Cross-Container FD Transfer Tests

| Test | Description | Expected Result |
|------|-------------|-----------------|
| Connection | Agent connects to host listener | Connection established |
| SO_PEERCRED | Wrong UID rejected | Connection refused |
| Single frame | Agent sends one fd + header | Host receives frame |
| Multiple frames | Agent sends N frames sequentially | All frames received |
| Reconnection | Agent disconnects, reconnects | New connection accepted |
| Idle timeout | Agent idle exceeds timeout | Connection closed |
| Missing fd | Header without fd | Datagram rejected |
| Multiple fds | Header with 2+ fds | Datagram rejected |
| Graceful shutdown | `shutdown()` + `wait()` | Clean exit |

### 3.2 DMA-BUF Import Tests

| Test | Description | Expected Result |
|------|-------------|-----------------|
| Format compatibility | ARGB8888/XRGB8888 advertised | Import succeeds |
| Modifier compatibility | Linear or NVIDIA modifier | Import succeeds |
| Stride validation | Linear stride >= width * bpp | Passes |
| wl_buffer creation | `create_immed()` returns valid buffer | Non-NULL |
| wl_surface commit | attach + commit sent | Commit accepted |
| Buffer release | `wl_buffer.release` tracked | Release flag set |

## 4. Real Android Environment Tests

### 3.3 End-to-End Pipeline Tests

| Test | Description | Expected Result |
|------|-------------|-----------------|
| App launch | Android test app starts | App running |
| Buffer production | ImageReader produces frames | Frames available |
| Agent acquisition | Agent acquires buffer | DMA-BUF fd extracted |
| FD transfer | SCM_RIGHTS to host | Host receives valid fd |
| Wayland import | `zwp_linux_dmabuf_v1` import | wl_buffer created |
| Frame presentation | Compositor displays frame | Frame visible on screen |
| Multi-app | Second app tested | Independent surfaces |

## 5. Performance Metrics

### 5.1 CPU-Side Metrics (Already Implemented in M3.7)

| Metric | Source | Meaning |
|--------|--------|---------|
| `frames_received` | `AndroidListenerMetrics` | Datagrams from verified peer |
| `frames_dispatched` | `AndroidListenerMetrics` | Frames consumed by sink |
| `frames_presented` | `GraphicsServiceMetrics` | Frames accepted by bridge |
| `frames_failed` | `GraphicsServiceMetrics` | Frames rejected |
| `total_acquisition_ns` | `AndroidListenerMetrics` | Producer-to-listener latency |
| `max_acquisition_ns` | `AndroidListenerMetrics` | Longest acquisition latency |
| `total_present_ns` | `GraphicsServiceMetrics` | CPU time in presentation |
| `max_present_ns` | `GraphicsServiceMetrics` | Longest presentation call |

### 5.2 Additional Metrics (To Be Added)

| Metric | Source | Meaning |
|--------|--------|---------|
| `frames_imported` | WaylandSurface import path | DMA-BUF imports |
| `buffer_release_latency` | `wl_buffer.release` tracking | Release latency |
| `end_to_end_latency` | Agent timestamp → display | Full pipeline latency |
| `fps` | Frames per second | Presentation rate |
| `gpu_utilization` | NVIDIA tools | GPU usage |
| `memory_usage` | Process memory | RAM consumption |

### 5.3 CPU vs GPU Distinction

| Metric Type | Examples | Measurement Method |
|-------------|----------|-------------------|
| CPU | Queue wait, dispatch time, acquisition latency | `std::time::Instant` |
| GPU | Render time, scanout, display latency | NVIDIA tools, GPU counters |
| Mixed | End-to-end latency | Timestamp at producer + display time |

**CPU benchmarks must NOT be presented as hardware performance.**

## 6. Zero-Copy Evidence Requirements

Per M3.6/M3.7/M3.8/M3.9 requirements:

| Level | Requirement | Evidence Needed |
|-------|-------------|-----------------|
| 1 | No FD copy | `SCM_RIGHTS` passes fd reference |
| 2 | No pixel copy at host bridge | `AndroidSurface` owns fd, `WaylandSurface` borrows metadata |
| 3 | DMA-BUF shared | Same fd inode across agent/host/compositor |
| 4 | Compositor imports directly | `zwp_linux_buffer_params_v1::add(fd)` succeeds |
| 5 | Pipeline GPU copy status | GPU driver documentation/instrumentation |

**Zero-copy end-to-end is NOT CLAIMED** — requires hardware evidence at all 5 levels.

## 7. Files Created

- `android/MAI_M3_10_PHASE_9_VALIDATION.md` — this document

No source code changes in this phase.

## 8. Next Steps

When an Android environment and DMA-BUF compositor are available:

1. Run all regression tests (should remain green)
2. Execute integration tests (connection, transfer, reconnect, shutdown)
3. Measure latency at each pipeline stage
4. Verify zero-copy evidence at all 5 levels
5. Measure FPS and frame latency with real frames
