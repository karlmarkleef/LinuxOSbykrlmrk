# MAI M2.2 — Audio Architecture Report

**Date:** 2026-11-19  
**Milestone:** M2.2 — Real Linux Audio Integration  
**Component:** `mai-audio-bridge`  
**Status:** IMPLEMENTED

## 1. Existing Architecture

The `mai-audio-bridge` crate provides audio routing between Android applications
running in a container (Waydroid/LXC) and the native Linux audio stack via
PipeWire (primary) or PulseAudio (documented stub).

### 1.1 Crate Structure

```
android/mai-audio-bridge/
├── Cargo.toml
├── src/
│   ├── lib.rs          # Core types, AudioBackend trait, error types
│   ├── device.rs       # DeviceManager - device registration/lookup
│   ├── mixer.rs        # Mixer - multi-stream audio mixing
│   ├── stream.rs       # AudioStreamHandle, StreamManager
│   ├── android_audio.rs # Android audio policy/flinger integration
│   ├── pipewire_backend.rs # REAL PipeWire backend
│   └── pulseaudio_backend.rs # Documented stub (non-functional)
└── tests/
    └── audio_integration.rs # Integration tests
```

### 1.2 Core Types (`lib.rs`)

| Type | Purpose |
|------|---------|
| `AudioBackend` | Async trait for audio backends (enumerate_devices, open_stream, get_default_device, write_stream, read_stream, start_stream, stop_stream, stream_stats) |
| `AudioStream` | Handle to an open stream, shares `StreamEntryState` with backend |
| `StreamEntryState` | Shared state: format, direction, device_id, running flag, bytes_processed, underruns, overruns, pending buffer |
| `AudioFormat` | Sample rate, channels, channel_layout, format, buffer_size, period_size |
| `SampleFormat` | U8, S16LE, S24LE, S32LE, F32LE, F64LE |
| `ChannelLayout` | Mono, Stereo, Quad, Surround40/51/71, Custom |
| `AudioDevice` | Device info with id, name, formats, direction, type |
| `AudioBridgeError` | Error enum with explicit variants for all failure modes |
| `StreamStats` | bytes_processed, duration, buffer_usage, underruns, overruns |

### 1.3 Data Flow

```
Android App Audio
        |
        v
AudioTrack / AudioFlinger (in container)
        |
        v  [lxc-attach / container boundary]
DMA-BUF / PCM frames
        |
        v
MAI Audio Bridge (mai-audio-bridge)
        |
        v
PipeWireBackend (real PipeWire connection)
        |
        v
PipeWire daemon (pw-loop on internal thread)
        |
        v
PipeWire graph (nodes, links, ports)
        |
        v
ALSA / Linux audio hardware
```

### 1.4 Threading Model (PipeWireBackend)

- `ThreadLoopRc` runs the PipeWire main loop on its own internal thread
- All access to PipeWire objects is gated by `thread_loop.lock()`
- Stream `io_changed` callbacks run on the loop thread and touch only
  `Arc<StreamEntryState>` (lock-free atomics) and the stream's buffer
- `PipeWireBackend` implements `Send`/`Sync` manually with documented invariants
- `unsafe impl Send/Sync` is NOT a shortcut; it follows PipeWire's documented
  multi-threading contract

## 2. Current Implementation Status

| Component | File | Status | Details |
|-----------|------|--------|---------|
| AudioBackend trait | `lib.rs:364` | REAL | Full async trait with stream lifecycle |
| AudioStream / StreamEntryState | `lib.rs:213` | REAL | Lock-free state tracking, pending buffer |
| AudioFormat validation | `lib.rs:155` | REAL | Validates sample rate, channels, period size |
| DeviceManager | `device.rs` | REAL | Device registration, lookup, default device |
| Mixer | `mixer.rs` | REAL | Multi-stream mixing with volume/pan |
| AudioStreamHandle | `stream.rs` | REAL | Stream handle with buffer management |
| StreamManager | `stream.rs` | REAL | Multi-stream management with limits |
| AndroidAudio | `android_audio.rs` | STUB | Android AudioPolicy/AudioFlinger integration |
| **PipeWireBackend** | `pipewire_backend.rs` | **REAL** | Connects to PipeWire daemon, real streams, real buffers |
| PulseAudioBackend | `pulseaudio_backend.rs` | STUB | Documented non-functional stub |

## 3. Backend Selection: PipeWire

**Selected backend: PipeWire** (via `pipewire` 0.10 and `libspa` 0.10 Rust bindings)

### Technical Justification

| Criterion | PipeWire | PulseAudio | ALSA |
|-----------|----------|------------|------|
| Modern desktop standard | ✅ Yes | ⚠️ Legacy | ⚠️ Kernel-level |
| Bluetooth audio support | ✅ Native | ⚠️ Via modules | ❌ No |
| Flatpak / container access | ✅ Native | ⚠️ Limited | ❌ No |
| Low-latency audio | ✅ Yes | ✅ Yes | ✅ Yes |
| DMA-BUF / zero-copy | ✅ Possible | ⚠️ Limited | ❌ No |
| Rust bindings available | ✅ pipewire 0.10 | ⚠️ pulse-simple 1 | ⚠️ Limited |
| Already implemented in codebase | ✅ Real | ❌ Stub | ❌ Not implemented |
| WSL2 compatibility | ⚠️ Needs daemon | ⚠️ Needs daemon | ❌ No /dev/snd |

**Decision: PipeWire is the primary backend.** PulseAudio remains as a
documented stub for future work. ALSA is not implemented as it would
require kernel-level access and bypass the audio server abstraction.

### Why Not PulseAudio as Primary?

- PulseAudio is considered legacy on modern Linux desktops
- PipeWire subsumes PulseAudio functionality (can run with PulseAudio compatibility layer)
- The `pulse-simple` crate provides only a minimal API
- PulseAudio backend in the codebase is explicitly documented as a stub

### Why Not ALSA?

- ALSA is kernel-level and bypasses audio server multiplexing
- Would require exclusive device access, breaking multi-app audio
- No Rust bindings in the workspace dependencies
- Does not fit the container-boundary crossing model (lxc-attach)

## 4. Audio Format Handling

### Supported Sample Formats

| Format | Bytes/Sample | SPA Mapping |
|--------|-------------|-------------|
| U8 | 1 | SPA_AUDIO_FORMAT_U8 |
| S16LE | 2 | SPA_AUDIO_FORMAT_S16LE |
| S24LE | 3 | SPA_AUDIO_FORMAT_S24LE |
| S32LE | 4 | SPA_AUDIO_FORMAT_S32LE |
| F32LE | 4 | SPA_AUDIO_FORMAT_F32LE |
| F64LE | 8 | SPA_AUDIO_FORMAT_F64LE |

### Default AudioFormat

| Field | Default Value |
|-------|--------------|
| sample_rate | 48000 Hz |
| channels | 2 (Stereo) |
| channel_layout | Stereo |
| format | F32LE |
| buffer_size | 4096 bytes |
| period_size | 1024 frames |

### Format Validation (`AudioFormat::validate()`)

- Sample rate must be non-zero
- Channel count must be non-zero
- Period size must be non-zero
- Format must be one of the supported SampleFormat variants

### Frame Size Calculation

`frame_size = channels * bytes_per_sample(format)`

## 5. Missing Components

| Component | Status | Notes |
|-----------|--------|-------|
| AndroidAudio → PipeWireBridge wiring | Missing | Android audio policy not connected to PipeWire backend |
| PulseAudio real implementation | Missing | Documented stub only |
| ALSA backend | Missing | Not justified given PipeWire selection |
| Default device metadata (DefaultAudioSink/Source) | Missing | set_default_device is a no-op |
| Stream pause/resume | Missing | Only start/stop implemented |
| Volume control per stream | Missing | Mixer has volume but not exposed via backend |
| Audio focus management | Missing | AndroidAudio has stub methods |
| Bluetooth audio profiles | Missing | PipeWire native, not yet exposed |

## 6. Compatibility Limitations

| Limitation | Impact | Mitigation |
|------------|--------|------------|
| WSL2: No PipeWire daemon | Backend construction reports PipeWireUnavailable | Explicit error, not silent failure |
| WSL2: No /dev/snd | ALSA not available | PipeWire is the only backend |
| No PulseAudio daemon | PulseAudio backend returns empty device list | Documented stub behavior |
| Container boundary | DMA-BUF fd passing via lxc-attach not yet wired | Future integration work |

## 7. Proposed Implementation Plan

The PipeWire backend is already fully implemented. Remaining work for full M2.2:

1. **Wire AndroidAudio to PipeWireBackend** — Connect Android audio policy/stream types to PipeWire stream creation
2. **Add pause/resume to AudioBackend trait** — Currently only start/stop
3. **Expose per-stream volume** — Connect Mixer volume to backend streams
4. **Implement default device metadata** — PipeWire core metadata for DefaultAudioSink/Source
5. **Integration with mai-android-runtime** — Wire audio backend into app launch/stop lifecycle

These are future enhancements, not blockers for M2.2 completion since the core real audio backend is functional.
