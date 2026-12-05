# MAI M3.6 — Phase 8: Performance Report

**Date:** 2026-11-20  
**Component:** `mai-graphics-bridge/src/service.rs`, `examples/dmabuf_bench.rs`  
**Environment:** WSL2 Arch Linux, release build, single machine (not a benchmark rig)

---

## 1. Status

| Item | Status |
|------|--------|
| CPU-side service instrumentation | **IMPLEMENTED / UNIT TESTED** |
| Android header encode/parse microbenchmark | **MEASURED** |
| `SCM_RIGHTS` fd-pass round-trip microbenchmark | **MEASURED** |
| Frame throughput (FPS) | **BLOCKED — no compositor/DMA-BUF path** |
| Frame latency / presentation-to-photon | **BLOCKED — no `wp_presentation` feedback** |
| GPU utilization / VRAM / bandwidth | **BLOCKED — `faux_driver`, no NVIDIA DRM** |
| Zero-copy verification | **BLOCKED — no live import** |

No GPU or presentation number in this report is estimated, inferred or
fabricated.

---

## 2. Instrumentation Implemented

`GraphicsServiceMetrics` (snapshot via `GraphicsServiceHandle::metrics()`):

| Field | Meaning |
|-------|---------|
| `frames_presented` | frames accepted by the bridge (surface created/updated) |
| `frames_failed` | frames rejected by validation or the Wayland path |
| `surfaces_destroyed` | explicit surface destructions |
| `total_present_ns` | cumulative CPU time inside presentation calls |
| `max_present_ns` | longest single presentation call |

Timing is `Instant::now()` around
`GraphicsBridge::present_android_buffer`, i.e. **CPU time to encode Wayland
requests and flush**, not GPU execution. Counters are lock-free atomics and are
safe to read from any thread.

Why this is useful despite no hardware:

- detects channel/service regressions (command round trip, validation);
- exposes failure ratios (`frames_failed`) instead of silent drops;
- bounds CPU overhead per frame in production.

## 3. Microbenchmark Methodology

File: `mai-graphics-bridge/examples/dmabuf_bench.rs`.

- release build (`cargo run --release -p mai-graphics-bridge --example dmabuf_bench`);
- 1,000,000 header encode+parse iterations per run;
- 5,000 fd-pass iterations per run (Unix `SOCK_DGRAM` socket pair,
  `sendmsg(SCM_RIGHTS)` → `recvmsg(MSG_CMSG_CLOEXEC)` → parse → close);
- fresh `/dev/null` fd sent each iteration (no buffer allocation involved);
- four runs on the same WSL2 VM; no CPU pinning, no isolation.

### 3.1 Results

| Run | Header encode+parse (ns/op) | fd pass + parse (µs/op) |
|-----|----------------------------:|------------------------:|
| 1 | 13.20 | 4.592 |
| 2 | 13.36 | 4.960 |
| 3 | 12.94 | 4.940 |
| 4 | 12.85 | 4.713 |
| Range | **12.85 – 13.36** | **4.59 – 4.96** |

Approximate medians: **~13 ns** per header round trip, **~4.85 µs** per
fd-pass round trip.

### 3.2 Interpretation (strictly scoped)

- The 48-byte header is negligible (tens of nanoseconds).
- The fd-pass boundary is dominated by syscalls (`sendmsg`/`recvmsg`/fd
  install/close), not by MAI parsing. ~4.8 µs is far below a 16.7 ms frame
  budget (60 Hz), but this measures **only** the host-side handoff, not
  acquisition, GPU work, compositing or display.
- WSL2 syscall overhead is higher than bare metal; treat these as an upper-bound
  indication for the boundary, not a production guarantee.
- These numbers are **not** frame latency, throughput or zero-copy evidence.

## 4. Structural Performance Characteristics

| Property | Behavior |
|----------|----------|
| Pixel copies in host import | none — fd handed to compositor (`linux-dmabuf`) |
| Producer→host transfer | fd passing (`SCM_RIGHTS`), no pixel copy by MAI |
| Command channel | bounded `mpsc` capacity 64 (backpressure) |
| Serialization | one graphics thread; frames serialized per surface map |
| Buffer reuse | retired until `wl_buffer.release` (correctness over minimum memory) |
| Synchronization | implicit DMA-BUF fences; no explicit sync |
| Frame pacing | none (no frame callbacks / `wp_presentation`) |
| Partial damage | not implemented; full-surface damage every frame |

Potential costs not yet measurable here:

- full-surface damage may increase compositor work for small updates;
- retaining retired buffers increases peak memory until release;
- one thread serializes all apps’ presentation; a single slow flush blocks
  others in the queue;
- no frame callbacks means the producer can outrun the compositor and grow the
  queue/retired list.

## 5. What Would Be Required for Real Performance Validation

| Metric | Requirement |
|--------|-------------|
| FPS / frame time | Hyprland (or other `linux-dmabuf` v3 compositor) on a real DRM GPU + real Android frame source |
| Presentation latency | `wp_presentation` feedback (already advertised by WSLg, **not implemented** in MAI) |
| GPU utilization | NVIDIA/AMD driver telemetry on bare metal |
| Zero-copy proof | DMA-BUF import with no CPU mapping/copy, verified by driver counters or explicit instrumentation |
| Memory | tracked retired-buffer high-water mark under sustained playback |
| Multi-app scaling | several concurrent surfaces with independent producers |

## 6. Test Evidence

| Test | Result |
|------|--------|
| `service_rejects_presentation_without_wayland` | failure counted: `frames_failed=1`, `frames_presented=0` |
| `shutdown_stops_accepting_work` | service stops accepting commands |
| `dmabuf_bench` release run | header ~13 ns/op; fd pass ~4.85 µs/op |

---

*Phase 8 result: real CPU-side instrumentation and microbenchmarks are in
place. Frame throughput, latency, GPU and zero-copy performance remain
**NOT MEASURED** because the hardware/compositor path is unavailable.*
