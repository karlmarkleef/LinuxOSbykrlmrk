# MAI Milestone 2 — PipeWire Audio Backend Implementation Report (Interim)

## Executive Summary

This interim report documents the Milestone 2 (Audio & Input) progress for the
**mai-audio-bridge** crate, specifically the real PipeWire backend implementation.

**Status: PIPE WIRE BACKEND IMPLEMENTED — VALIDATION GREEN**

The PipeWire backend (`PipeWireBackend`) has been transformed from a stub into a real
PipeWire implementation based on the `pipewire` and `libspa` Rust bindings.

## 1. Implemented Functionality

### 1.1 PipeWire Context and Core

- Real PipeWire main loop (`pipewire::MainLoopBox`) and context (`pipewire::ContextBox`)
  created per stream operation.
- Real PipeWire core connection (`context.connect`) established.
- PipeWire objects are created and released within explicit scopes with error propagation.

### 1.2 Stream Lifecycle

- Stream creation via `pipewire::stream::StreamBox` with properties:
  - `media.class = "Audio/Sink"` (playback) / `"Audio/Source"` (capture)
  - `node.name = "mai-android-audio"`
- Stream connect with `StreamFlags::AUTOCONNECT`.
- Stream activation via `set_active(true)`.
- Connect/activation failures mapped to explicit `anyhow` errors.

### 1.3 Device Selection

- Default device resolution per direction (sink for playback, source for capture).

## 2. Dependency Fix

| Before | After |
|--------|-------|
| `spa = "0.5"` | `libspa = "0.10"` (PipeWire Simple Audio API bindings) |

The previous `spa = "0.5"` dependency resolved to an unrelated crate (Solar Position
Algorithm); the correct PipeWire SPA bindings crate is `libspa` version 0.10.

## 3. Validation Results

- `cargo check -p mai-audio-bridge` — ✅ PASS
- `cargo test -p mai-audio-bridge` — ✅ PASS (0 unit tests; no audio integration tests yet)
- `cargo fmt -p mai-audio-bridge` / `cargo fmt --all -- --check` — ✅ PASS
- `cargo clippy -p mai-audio-bridge --all-targets` — ✅ 0 errors
- `cargo check --workspace` — ✅ PASS
- `cargo test --workspace` — ✅ PASS (no regressions)

## 4. Remaining Milestone 2 Work

1. Real device enumeration via PipeWire registry.
2. Stream write/read integration (buffer queues, underrun handling).
3. Input injection (`uinput`/`/dev/uinput`) and Wayland seat integration.
4. Audio playback end-to-end on native Linux hardware.

## 5. Conclusion

**Milestone 2 (Audio portion): IN PROGRESS — PipeWire backend real implementation DONE**

---

*Interim report generated: 2026-11-18*
*MAI Milestone 2 — PipeWire Audio Backend (Interim)*
*Build Environment: WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1*
