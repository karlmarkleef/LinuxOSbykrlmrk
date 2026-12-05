# MAI M3.9 Phase 9 — Validation and Performance

**Status:** PARTIAL — REGRESSION TESTS PASS, LIVE TESTS BLOCKED  
**Date:** 2026-11-20  
**Baseline status (M3.8):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Regression Test Results

| Check | Result |
|-------|--------|
| `cargo fmt --all -- --check` | PASS (exit 0) |
| `cargo check --workspace --all-targets` | PASS (exit 0) |
| `cargo clippy --workspace --all-targets` | PASS (exit 0, 0 errors) |
| `cargo test --workspace` | PASS (139 passed, 0 failed) |

No source changes were made to existing M3.6/M3.7/M3.8 Rust crates in M3.9 (only new agent source and documentation). All existing tests remain green.

## 2. Performance Metrics Framework

### 2.1 Existing Metrics (M3.7)

**`GraphicsServiceMetrics`** (`service.rs`) — CPU-side service timings:

| Field | Meaning |
|-------|---------|
| `frames_received` | Present commands dequeued by service thread |
| `frames_rejected` | Present commands rejected before service thread |
| `frames_presented` | Frames accepted by bridge |
| `frames_failed` | Frames rejected by validation/Wayland path |
| `surfaces_destroyed` | Surfaces explicitly destroyed |
| `total_queue_ns` | CPU time waiting between command send and dequeue |
| `max_queue_ns` | Longest queue wait |
| `total_present_ns` | Total CPU time in `present_android_buffer` |
| `max_present_ns` | Longest single presentation call |
| `last_present_ns` | Most recent presentation call |

**`AndroidListenerMetrics`** (`android_listener.rs`) — CPU-side acquisition/dispatch:

| Field | Meaning |
|-------|---------|
| `connections_accepted/rejected/closed` | Agent connection lifecycle |
| `frames_received` | Well-formed datagrams from verified peer |
| `frames_rejected` | Datagrams rejected before queueing |
| `frames_dropped` | Dropped due to full/closed queue |
| `frames_dispatched` | Frames successfully consumed by sink |
| `frames_dispatch_failed` | Sink errors or timeouts |
| `total_acquisition_ns` | Sum of producer-to-listener latencies |
| `max_acquisition_ns` | Longest acquisition latency |
| `last_acquisition_ns` | Most recent acquisition latency |
| `uptime_ns` | Listener uptime |

### 2.2 Metrics Not Yet Measured (Blocked)

| Metric | Blocker |
|--------|---------|
| `frames_imported` | No DMA-BUF import target (no `zwp_linux_dmabuf_v1`) |
| GPU frame latency | No GPU / no `nvidia-drm` / no compositor DMA-BUF |
| Display/presentation latency | No display pipeline |
| FPS | No frames being presented |
| `buffer_release_latency` | Requires `wl_buffer.release` from compositor |
| Memory usage | No hardware buffers allocated |
| GPU usage | No GPU available |

### 2.3 CPU vs GPU Distinction

All implemented metrics are **CPU-side only** (queue wait, dispatch time, producer-to-listener latency). None measure GPU rendering, scanout, or display latency.

**CPU benchmarks must NOT be presented as hardware performance.**

## 3. Integration Tests (Planned)

When an Android environment is available:

| Test | Description |
|------|-------------|
| Agent-to-listener connection | Agent connects, SO_PEERCRED verified |
| Single frame transfer | Agent sends one fd + header, host receives |
| Multiple frames | Agent sends N frames sequentially |
| Reconnection | Agent disconnects, reconnects, sends more frames |
| Idle timeout | Agent idle exceeds `idle_timeout`, connection closed |
| Graceful shutdown | `listener.shutdown()` + `wait()` cleans up |
| Wrong UID rejection | Agent with wrong UID is rejected |
| Missing fd rejection | Header without fd is rejected |
| Multiple fd rejection | Header with 2+ fds is rejected |
| FD identity | `fstat()` comparison confirms same DMA-BUF object |

## 4. Zero-Copy Evidence Requirements

Per M3.6/M3.7/M3.8 requirements, zero-copy must be proven level by level:

| Level | Requirement | Evidence Needed |
|-------|-------------|-----------------|
| 1 | No FD copy | `SCM_RIGHTS` passes fd reference, not copy |
| 2 | No pixel copy at host bridge | `AndroidSurface` owns fd, `WaylandSurface` borrows metadata only |
| 3 | DMA-BUF shared | Same fd inode across agent/host/compositor |
| 4 | Compositor imports directly | `zwp_linux_buffer_params_v1::add(fd)` succeeds |
| 5 | Pipeline GPU copy status | GPU driver documentation/instrumentation |

**Zero-copy end-to-end is NOT CLAIMED** — requires hardware evidence at all 5 levels.

## 5. Files Changed / Created

- `android/MAI_M3_9_PHASE_9_VALIDATION.md` — this document

No source code changes in this phase.

## 6. Blockers

| Blocker | Evidence | Impact |
|---------|----------|--------|
| No Android container | Phase 1 blocked | Cannot run live tests |
| No DMA-BUF compositor | WSLg lacks `zwp_linux_dmabuf_v1` | Cannot test import |
| No GPU | `renderD128` is `faux_driver` | Cannot measure GPU performance |
| No real DMA-BUF fd | No Android buffer source | Cannot test FD identity |

## 7. Next Steps

When an Android environment and DMA-BUF compositor are available:

1. Run all regression tests (should remain green)
2. Execute integration tests (connection, transfer, reconnect, shutdown)
3. Measure latency at each pipeline stage
4. Verify zero-copy evidence at all 5 levels
5. Measure FPS and frame latency with real frames
