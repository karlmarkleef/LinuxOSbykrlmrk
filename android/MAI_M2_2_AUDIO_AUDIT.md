# MAI M2.2 — Audio Codebase Audit Report

**Date:** 2026-11-18  
**Milestone:** M2.2 — Real Linux Audio Integration  
**Scope:** `android/mai-audio-bridge` crate (workspace member) + legacy `android/audio-bridge`  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1, PipeWire 0.3 system libs installed, no PipeWire daemon running

## 1. Existing Audio Architecture

The MAI audio bridge lives in the workspace crate `android/mai-audio-bridge` (`mai-audio-bridge`, v0.1.0). Its purpose is audio routing between Android applications (running in Waydroid) and the Linux PipeWire/PulseAudio audio system.

Crate structure:

```
mai-audio-bridge/
├── Cargo.toml
├── src/
│   ├── lib.rs          # Public types, AudioBackend trait, AudioStream
│   ├── android_audio.rs# Android audio integration (AudioPolicy, AudioFlinger, Mixer stubs)
│   ├── device.rs       # DeviceManager (in-memory device registry)
│   ├── mixer.rs        # Mixer (mixes multiple input streams into output buffer)
│   ├── pipewire_backend.rs  # PipeWireBackend (real PipeWire stream creation, but objects dropped immediately)
│   ├── pulseaudio_backend.rs# PulseAudioBackend (stubs + recursion bug)
│   └── stream.rs       # AudioStreamHandle, StreamManager
```

There is also a legacy, non-workspace directory `android/audio-bridge/` containing only a `README.md` — not part of the Cargo workspace, not built.

### 1.1 Public types (`lib.rs`)

- `AudioBridgeError` — error enum (PipeWireUnavailable, PulseAudioUnavailable, DeviceNotFound, StreamCreationFailed, FormatNotSupported, PermissionDenied, FormatNegotiationFailed, DeviceBusy, StreamError, ...).
- `SampleFormat` — S16LE, S24LE, S32LE, F32LE, F64LE, U8 (default F32LE).
- `ChannelLayout` — Mono, Stereo, Quad, Surround40/51/71, Custom(u32) (default Stereo).
- `AudioFormat` — sample_rate, channels, channel_layout, format, buffer_size, period_size (default 48kHz stereo F32LE, buffer 4096/period 1024).
- `AudioDevice` — id, name, description, device_type, direction, formats, default_format, properties.
- `DeviceType` — Source / Sink / Duplex.
- `DeviceDirection` — Input / Output / Duplex.
- `AudioStream` — id, format, direction, device_id, buffer (`Vec<u8>`), position, running, start_time, bytes_processed. `write`/`read` operate on an in-memory `Vec<u8>` buffer — **a simulation, not connected to any real audio transport**.
- `StreamStats` — bytes_processed, duration, buffer_usage, underruns, overruns.
- `AudioBackend` trait (async_trait) — `enumerate_devices`, `open_stream`, `get_default_device`, `set_default_device`, `name`.
- `AudioStreamType`, `AudioFocusGain`, `AudioFocusResult` — Android audio focus/stream-type enums.

### 1.2 Existing backends

#### `PipeWireBackend` (`pipewire_backend.rs`)

Implements `AudioBackend` using the `pipewire` 0.10.1 + `libspa` 0.10.1 bindings.

- `new()` — creates empty in-memory `devices`/`streams` maps (no connection to PipeWire daemon at construction).
- `create_stream()` — **real PipeWire calls**: `MainLoopBox::new(None)`, `ContextBox::new(...)`, `context.connect(Some(props))`, `StreamBox::new(&core, ...)`, `stream.connect(direction, None, StreamFlags::AUTOCONNECT, ...)`, `stream.set_active(true)`.
  - **Critical defect:** `MainLoopBox`, `ContextBox`, `CoreBox`, and `StreamBox` are all **local to `create_stream()` and are dropped when it returns**, destroying the PipeWire stream immediately after creation. The returned `AudioStream` is a standalone in-memory struct with no link to the (already-destroyed) PipeWire stream.
- `enumerate_devices()` — reads from the empty in-memory `devices` map (never populated). **No real PipeWire registry enumeration.**
- `open_stream()` — calls `create_stream()`, stores a clone of `AudioStream` in the in-memory map.
- `get_default_device()` — returns a **hardcoded** "Default PipeWire Sink/Source" device. Not real.
- `set_default_device()` — no-op.
- `name()` — `"PipeWire"`.

#### `PulseAudioBackend` (`pulseaudio_backend.rs`)

- `new()` — does **not** connect to PulseAudio (just creates empty maps).
- `enumerate_devices()` — returns `Vec::new()`.
- `open_stream()` (inherent method) — creates an `AudioStream` with no real PulseAudio.
- **Critical defect:** the `AudioBackend` impl's `open_stream` calls `self.open_stream(format, direction, device_id).await` — **infinite recursion**.
- `get_default_device()` — hardcoded default device.

#### Other modules
- `device.rs` — `DeviceManager`: in-memory register/list/unregister of `AudioDevice`, default input/output tracking. Sound but devices are never populated from PipeWire/PulseAudio.
- `mixer.rs` — `Mixer`: mixes multiple `AudioInput` streams into an output `&mut [f32]` buffer with volume/pan/mute. Purely in-memory, not wired to any backend.
- `stream.rs` — `AudioStreamHandle` (mirrors `AudioStream` with `Arc<Mutex<Vec<u8>>>` buffer) and `StreamManager` (cap-limited stream map). In-memory only.
- `android_audio.rs` — `AndroidAudio`: stubs for `get_audio_policy`, `set_stream_volume`, `get_stream_volume`, `request_audio_focus`, `abandon_audio_focus` (all return defaults/`Ok(())`). `AudioFlinger`, `Mixer`, `AudioTrack`, `AudioPatch`, `AudioPortConfig` structs defined but unused.

## 2. Existing Audio APIs

| API | Location | Status |
|-----|----------|--------|
| `AudioBackend` trait | `lib.rs:243` | Defined, implemented by PipeWire + PulseAudio backends |
| PipeWire `MainLoopBox`/`ContextBox`/`StreamBox` | `pipewire_backend.rs` | Used in `create_stream()` but dropped immediately |
| PipeWire `connect()` + `set_active(true)` | `pipewire_backend.rs:68-73` | Real, but stream not retained |
| `stream.dequeue_buffer()` / `Buffer::datas_mut()` | pipewire crate | Available but not used |
| `DeviceManager` | `device.rs` | In-memory device registry, sound but unpopulated |
| `Mixer` | `mixer.rs` | In-memory mixer, not wired to backends |
| `AudioStreamHandle`/`StreamManager` | `stream.rs` | In-memory stream handles |
| `AndroidAudio` | `android_audio.rs` | Stubs only |
| `pulse-simple` crate | Cargo.toml | Declared, not imported anywhere |
| `cpal` crate | Cargo.toml | Declared, not imported anywhere |

## 3. Missing Components

| # | Component | Gap |
|---|-----------|-----|
| 1 | PipeWire stream retention | `MainLoopBox`/`ContextBox`/`CoreBox`/`StreamBox` dropped in `create_stream()`; stream destroyed immediately |
| 2 | Real device enumeration | `enumerate_devices()` reads empty in-memory map; no PipeWire registry (`core.get_registry()`) usage |
| 3 | Real default device | `get_default_device()` hardcoded |
| 4 | Audio buffer I/O | No `dequeue_buffer()`/`datas_mut()`/`queue` usage; `AudioStream.write/read` simulate on `Vec<u8>` |
| 5 | Audio format conversion | No `SampleFormat` <-> spa/PipeWire format mapping |
| 6 | Latency measurement | No buffer duration / underrun / processing latency tracking |
| 7 | PulseAudio recursion | `PulseAudioBackend::open_stream` calls itself infinitely |
| 8 | Duplicate types | `AudioFocusGain`/`AudioFocusResult` defined in both `lib.rs` and `android_audio.rs` |
| 9 | Tests | 0 unit tests (per interim report) |
| 10 | Unused dependencies | `cpal = "0.15"`, `pulse-simple = "1"` declared but never imported |

## 4. Dependency Requirements

Current `Cargo.toml` audio deps:

| Crate | Version | Used? | Purpose |
|-------|---------|-------|---------|
| `pipewire` | 0.10 | Yes | PipeWire client bindings |
| `libspa` | 0.10 | Yes (`libspa::pod::Pod`, `libspa::utils::Direction`) | SPA buffer/pod types |
| `cpal` | 0.15 | **No** | Unused |
| `pulse-simple` | 1 | **No** | Unused |

Available in cargo registry: `pipewire 0.10.1`, `pipewire-sys 0.10.1`, `libspa 0.10.1`, `libspa-sys 0.10.1`, `cpal 0.15.3`.

System libraries installed: `libpipewire-0.3.so`, `libpulse.so`, `libpulse-simple.so`. **No PipeWire daemon running** (confirmed via `pgrep`).

## 5. Integration Points

- `AudioBackend` trait is the abstraction for audio backends — implemented by `PipeWireBackend` and `PulseAudioBackend`.
- `AudioStream` is returned by `open_stream()` and passed around as the stream handle.
- `DeviceManager` could hold devices discovered via PipeWire registry.
- `Mixer` could mix multiple Android audio tracks before sending to the PipeWire playback stream.
- `AndroidAudio` is the Android-side integration (stubs), to be wired to the Linux transport.
- `mai-input-bridge` (M2.1) is a separate crate — audio and input must remain independent.

## 6. WSL2 Limitations

- PipeWire **system libraries are installed** (`libpipewire-0.3`, `libpulse`, `libpulse-simple`), so the crate compiles on WSL2.
- **No PipeWire daemon is running** (`pgrep pipewire` empty). Therefore:
  - Real PipeWire connections (`context.connect()`) will fail at runtime → integration tests must **skip explicitly** when the daemon/socket is unavailable.
  - `cargo check` and unit tests (no daemon) work fine.
  - No real audio playback/capture can be validated in WSL2 → marked **PENDING HARDWARE VALIDATION**.
- `libspa-sys` requires the libspa dev headers; pkg-config must be available for compilation (confirmed working for graphics build).

## 7. Recommended Implementation Architecture (M2.2)

Keep the existing modular structure; do not add unnecessary layers. The pipeline:

```
Android Audio API (AndroidAudio)
        |
        v
MAI Audio Bridge (AudioBackend trait)
        |
        v
Audio Format Conversion (SampleFormat <-> spa format)
        |
        v
Audio Buffer Management (PipeWire stream dequeue/queue + Buffer::datas_mut)
        |
        v
PipeWire Backend (real MainLoopBox/ContextBox/Core/Stream retained)
        |
        v
Linux Audio System (PipeWire daemon)
```

Key design decisions:
1. **Retain PipeWire objects:** `PipeWireBackend` holds `MainLoopBox`, `ContextBox`, `CoreBox`, and per-stream `StreamBox` so streams stay alive beyond `open_stream()`.
2. **Real device enumeration:** use `core.get_registry()` + registry listener (`global` callback) to enumerate `ObjectType::Device` / `ObjectType::Node` globals.
3. **Real buffer I/O:** connect streams with format params, use `stream.io_changed()` / `process()` listener + `dequeue_buffer()` → `Buffer::datas_mut()` → write/read → drop (queues buffer).
4. **Format conversion:** map `SampleFormat`/`ChannelLayout`/sample rate to PipeWire spa format params (`Pod`).
5. **Fix PulseAudio recursion** and remove duplicate `AudioFocusGain`/`AudioFocusResult` (keep the `lib.rs` definitions, remove from `android_audio.rs`).
6. **Remove unused `cpal`/`pulse-simple`** deps (or keep `pulse-simple` only if PulseAudio backend is made real — currently it is not; remove both to avoid unnecessary deps per rule "no unnecessary dependencies").
7. **Add unit tests** for format conversion, buffer size/frame alignment, lifecycle transitions, error handling.
8. **Integration tests** skip when no PipeWire daemon; never report skipped as passed.
9. Keep `AudioBackend` trait and public APIs stable; do not break M2.1 (separate crate anyway).
10. Explicit error handling, RAII, no silent swallowing, no broad `allow` attributes, no unsafe-as-shortcut.

## 8. Architectural Conflicts

- `AudioStream` (lib.rs) and `AudioStreamHandle` (stream.rs) are two parallel stream types with similar fields — potential confusion. `AudioBackend::open_stream` returns `AudioStream`; `StreamManager` manages `AudioStreamHandle`. These should remain separate (handle vs. record) but the duplication should be noted.
- `AudioFocusGain`/`AudioFocusResult` duplicated between `lib.rs` and `android_audio.rs` — must be consolidated.
- `PulseAudioBackend` is non-functional (recursion + no real connection). Either fix it minimally or mark it as unavailable; do not present stubs as completed functionality.

## 9. Build / Test Baseline (before M2.2 changes)

Per the M2.1 deliverables and the interim audio report:
- `cargo check -p mai-audio-bridge` — PASS
- `cargo test -p mai-audio-bridge` — PASS (0 unit tests)
- `cargo clippy -p mai-audio-bridge --all-targets` — 0 errors
- `cargo check --workspace` — PASS
- `cargo test --workspace` — PASS

These will be re-validated after M2.2 changes.

---
*Audit generated: 2026-11-18*  
*MAI M2.2 Audio Codebase Audit*
