# MAI M3.7 Phase 7 — Performance

**Status:** PARTIALLY IMPLEMENTED — CPU metrics only  
**Date:** 2026-11-20  
**Classification:** BLOCKED BY ENVIRONMENT (hardware performance)

## 1. Objective

Collect real performance metrics:
- `frames_received`, `frames_imported`, `frames_presented`, `frames_failed`
- `buffer_release_latency`, `frame_acquisition_latency`, `frame_submission_latency`
- End-to-end frame latency
- FPS
- CPU usage
- Memory usage

CPU benchmarks must be distinguished from hardware/GPU frame performance. No simulated results may represent hardware performance.

## 2. Implemented Metrics

### 2.1 `GraphicsServiceMetrics` (`service.rs`)

CPU-side service timings (Wayland request encoding + flush, NOT GPU/compositor):

| Field | Meaning |
|-------|---------|
| `frames_received` | Present commands dequeued by service thread |
| `frames_rejected` | Present commands rejected before service thread |
| `frames_presented` | Frames accepted by bridge (surface created/updated) |
| `frames_failed` | Frames rejected by validation/Wayland path |
| `surfaces_destroyed` | Surfaces explicitly destroyed |
| `total_queue_ns` | CPU time waiting between command send and dequeue |
| `max_queue_ns` | Longest queue wait |
| `total_present_ns` | Total CPU time in `present_android_buffer` |
| `max_present_ns` | Longest single presentation call |
| `last_present_ns` | Most recent presentation call |

### 2.2 `AndroidListenerMetrics` (`android_listener.rs`)

CPU-side acquisition and dispatch:

| Field | Meaning |
|-------|---------|
| `connections_accepted/rejected/closed` | Agent connection lifecycle |
| `frames_received` | Well-formed datagrams from verified peer |
| `frames_rejected` | Datagrams rejected before queueing |
| `frames_dropped` | Dropped due to full/closed queue |
| `frames_dispatched` | Frames successfully consumed by sink |
| `frames_dispatch_failed` | Sink errors or timeouts |
| `frame_timestamp_anomalies` | Implausible producer timestamps |
| `total_acquisition_ns` | Sum of producer-to-listener latencies |
| `max_acquisition_ns` | Longest acquisition latency |
| `last_acquisition_ns` | Most recent acquisition latency |
| `total_dispatch_ns` | Queue wait + dispatch time |
| `max_dispatch_ns` / `last_dispatch_ns` | Dispatch timing |
| `uptime_ns` | Listener uptime |

Acquisition latency = `CLOCK_MONOTONIC - producer timestamp`, only recorded when plausible (non-zero, not future, within 60s).

## 3. What Is NOT Measured (blocked)

| Metric | Reason |
|--------|--------|
| `frames_imported` | Requires live DMA-BUF import into compositor |
| GPU frame latency | No GPU / no `nvidia-drm` / no compositor DMA-BUF |
| Display/presentation latency | No display pipeline |
| FPS | No frames being presented |
| `buffer_release_latency` | Requires `wl_buffer.release` from compositor |
| Memory usage | No hardware buffers allocated |
| GPU usage | No GPU available |

## 4. CPU Benchmark Distinction

All implemented metrics are **CPU-side only**:
- Wayland request encoding and flush time
- Queue wait and dispatch time
- Producer-to-listener latency (based on `CLOCK_MONOTONIC` timestamps)

None of these measure:
- GPU rendering time
- Scanout/display latency
- DMA-BUF import time in the kernel
- Compositor composition time

## 5. Files

- `android/mai-graphics-bridge/src/service.rs` — `GraphicsServiceMetrics`, `MetricsInner`
- `android/mai-graphics-bridge/src/android_listener.rs` — `AndroidListenerMetrics`, `MetricsInner`

No new source files for Phase 7.

## 6. Tests

Service metrics tested in `service::tests::service_rejects_presentation_without_wayland`:
- `frames_received == 1`, `frames_rejected == 0`, `frames_presented == 0`, `frames_failed == 1`
- `last_present_ns > 0`

## 7. Next Steps (when hardware available)

1. Add `frames_imported` counter in `WaylandSurface` import path
2. Add `buffer_release_latency` tracking via `wl_buffer.release` timestamp delta
3. Add FPS calculation from `frames_presented` over time windows
4. Integrate with GPU profiling tools (if NVIDIA available)
5. Issue classification: performance metrics with real hardware data
