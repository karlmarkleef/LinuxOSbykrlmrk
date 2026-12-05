# MAI M2.2.2 — Android Audio Routing — Audit Report

**Date:** 2026-11-19  
**Milestone:** M2.2.2 — Android Audio Routing  
**Component:** `mai-audio-bridge`, `mai-android-runtime`  
**Status:** AUDIT COMPLETE

## 1. Existing Architecture Inspected

### 1.1 Crate Structure (`mai-audio-bridge`)

```
android/mai-audio-bridge/
├── Cargo.toml
├── src/
│   ├── lib.rs            # Core types, AudioBackend trait, error types
│   ├── device.rs         # DeviceManager (device registration/lookup)
│   ├── mixer.rs          # Mixer (multi-stream mixing with volume/pan/mute)
│   ├── stream.rs         # AudioStreamHandle, StreamManager
│   ├── android_audio.rs  # AndroidAudio (STUB - disconnected from PipeWireBackend)
│   ├── pipewire_backend.rs  # REAL PipeWire backend (pause/resume from M2.2.1)
│   └── pulseaudio_backend.rs # Documented stub
└── tests/
    └── audio_integration.rs
```

### 1.2 Core Components

| Component | File | Status | Details |
|-----------|------|--------|---------|
| `AudioBackend` trait | `lib.rs:446` | REAL | Full async trait with pause/resume (M2.2.1) |
| `StreamEntryState` | `lib.rs:219` | REAL | running/paused atomics, no volume/mute |
| `AudioStream` | `lib.rs:333` | REAL | start/stop/pause/resume methods |
| `PipeWireBackend` | `pipewire_backend.rs` | REAL | Connects to PipeWire daemon, real streams |
| `AndroidAudio` | `android_audio.rs` | STUB | All methods return defaults, no PipeWireBackend connection |
| `Mixer` | `mixer.rs` | REAL | Multi-stream mixing with per-stream volume/pan/mute |
| `DeviceManager` | `device.rs` | REAL | Device registration/lookup |

### 1.3 Data Flow (Current)

```
Android App Audio
        |
        v
AudioTrack/AudioFlinger (in container)
        |
        v  [lxc-attach boundary]
MAI Android Runtime (mai-android-runtime)
        |
        v  Creates PipeWire stream directly
PipeWireBackend (mai-audio-bridge)
        |
        v
PipeWire daemon → ALSA → Hardware
```

**Gap:** `AndroidAudio` is a disconnected stub. `AndroidRuntime` creates PipeWire streams directly without going through `AndroidAudio`. No Android `AudioStreamType` → MAI stream mapping exists.

### 1.4 `AndroidRuntime` Audio Integration (Current)

In `mai-android-runtime/src/lib.rs`:
- `audio_backend: Option<Arc<PipeWireBackend>>` field (line 149)
- `with_audio_backend()` builder (line 205)
- `launch_app_inner()`: Creates one PipeWire playback stream per app (lines 269-293)
- `stop_app_inner()`: Closes the PipeWire stream (lines 393-398)
- `AppProcessInfo.audio_route: Option<AudioRoute>` with `stream_id` and `direction` (line 83)

### 1.5 `AndroidAudio` Stub (Current)

All methods are no-ops:
- `get_audio_policy()` → returns default `AudioPolicy`
- `set_stream_volume()` → returns `Ok(())`
- `get_stream_volume()` → returns `1.0`
- `request_audio_focus()` → returns `Granted`
- `abandon_audio_focus()` → returns `Ok(())`

No `PipeWireBackend` reference. No stream management. No Android `AudioStreamType` → MAI stream mapping.

### 1.6 Missing Components

| Component | Status | Notes |
|-----------|--------|-------|
| `AndroidAudio` → `PipeWireBackend` connection | MISSING | `AndroidAudio` has no backend reference |
| Android `AudioStreamType` → MAI stream mapping | MISSING | No mapping between Android stream types and PipeWire streams |
| Per-stream volume control in trait | MISSING | `AudioBackend` lacks `set_stream_volume`/`set_stream_mute` |
| Volume/mute in `StreamEntryState` | MISSING | Only `running`/`paused` atomics |
| `Mixer` integration with backend | MISSING | `Mixer` exists but isn't used by `PipeWireBackend` |
| Device routing (default sink/source) | MISSING | `set_default_device` is a no-op |
| Audio capture (AudioRecord → PipeWire) | MISSING | Not investigated or implemented |
| Runtime lifecycle integration | PARTIAL | `AndroidRuntime` creates streams directly but not via `AndroidAudio` |

### 1.7 Integration Boundary

The Android framework (AudioTrack, AudioFlinger, AudioPolicyService) runs inside the Android container (Waydroid/LXC). Rust code cannot directly access Android framework internals. The integration boundary is:

```
Android Container (AudioTrack → AudioFlinger)
        |
        v  [lxc-attach / container boundary]
Rust-side AndroidAudio adapter
        |
        v
MAI Audio Bridge (PipeWireBackend)
        |
        v
PipeWire daemon → Linux audio hardware
```

The `AndroidAudio` struct is the Rust-side adapter. It should expose methods that the container integration calls when Android audio events occur (stream creation, volume changes, focus changes).

## 2. Backend Selection Justification

**PipeWire remains the primary audio backend** (already selected in M2.2). No change needed.

Rationale:
- `pipewire` 0.10 and `libspa` 0.10 bindings are already in workspace dependencies
- `PipeWireBackend` is fully implemented with pause/resume (M2.2.1)
- PipeWire is the modern Linux desktop audio standard with Bluetooth support
- PulseAudio remains a documented stub; ALSA is not justified

## 3. Proposed Implementation Plan

### 3.1 Phase 1: Volume/Mute in AudioBackend Trait

Add to `StreamEntryState`:
- `volume: AtomicU64` (fixed-point 0-1000 representing 0.0-1.0)
- `muted: AtomicBool`
- `set_volume()`/`get_volume()`/`set_mute()`/`is_muted()` methods

Add to `AudioBackend` trait:
- `set_stream_volume()`/`set_stream_mute()`/`get_stream_volume()`/`is_stream_muted()`

Implement in `PipeWireBackend`:
- Volume/mute storage in `StreamEntryState`
- Volume application in `process_io_changed` for F32LE format (default)

### 3.2 Phase 2: `AndroidAudio` → `PipeWireBackend` Connection

Rewrite `AndroidAudio` to:
- Hold `Option<Arc<PipeWireBackend>>`
- Maintain `HashMap<AudioStreamType, Uuid>` for stream type → stream ID mapping
- Maintain `HashMap<AudioStreamType, AudioFormat>` for format tracking
- Provide `open_stream_for_type()`, `close_stream_for_type()`, `set_stream_volume()`, `set_stream_mute()`, `get_stream_for_type()`

### 3.3 Phase 3: Android Stream Type Mapping

Map Android `AudioStreamType` to PipeWire media class and format:

| Android Stream Type | PipeWire Media Class | Priority | Format |
|---------------------|---------------------|----------|--------|
| Music | Audio/Sink | Normal | F32LE, 48kHz, Stereo |
| Notification | Audio/Sink | High | F32LE, 48kHz, Stereo |
| Alarm | Audio/Sink | Highest | F32LE, 48kHz, Stereo |
| VoiceCall | Audio/Sink | Highest | F32LE, 16kHz, Mono |
| System | Audio/Sink | Medium | F32LE, 48kHz, Stereo |
| Ring | Audio/Sink | High | F32LE, 48kHz, Stereo |
| Accessibility | Audio/Sink | High | F32LE, 48kHz, Stereo |
| DTMF | Audio/Sink | High | F32LE, 48kHz, Mono |
| TTS | Audio/Sink | Medium | F32LE, 48kHz, Mono |
| BluetoothSCO | Audio/Sink | Highest | F32LE, 16kHz, Mono |
| SystemEnforced | Audio/Sink | Highest | F32LE, 48kHz, Stereo |
| VoiceCall | Audio/Source | Highest | F32LE, 16kHz, Mono |

### 3.4 Phase 4: Runtime Integration

Integrate `AndroidAudio` with `AndroidRuntime`:
- Add `android_audio: Option<Arc<AndroidAudio>>` field
- Add `with_android_audio()` builder
- On `launch_app_inner`: Create stream via `AndroidAudio` if available
- On `stop_app_inner`: Close stream via `AndroidAudio`

### 3.5 Phase 5: Audio Capture (Documented)

AudioRecord → PipeWire capture is feasible but requires Android container to expose capture APIs. Documented as future work.

## 4. Testing Plan

### Unit Tests (`src/lib.rs`)
- Android stream type → format mapping validation
- Volume range clamping (0.0-1.0)
- Multiple stream type → stream ID mapping
- Stream lifecycle via AndroidAudio (open/close)

### Integration Tests (`tests/audio_integration.rs`)
- AndroidAudio with PipeWireBackend (skips without daemon)
- Multiple concurrent streams with independent volume
- Mute/unmute
- Stream destruction on app stop
- Operations on non-existent stream types

### Skipped Tests (no PipeWire daemon in WSL2)
- All PipeWire-dependent integration tests

## 5. Strict Engineering Rules Compliance

- ✅ Real PipeWire backend reused (no replacement)
- ✅ No fake audio devices
- ✅ No fake playback
- ✅ No placeholder success responses
- ✅ No silently swallowed errors
- ✅ No unnecessary dependencies
- ✅ No unrelated refactoring
- ✅ No false hardware validation claims
- ✅ AndroidAudio integration clearly documented as Rust-side adapter (cannot access Android framework internals directly)
