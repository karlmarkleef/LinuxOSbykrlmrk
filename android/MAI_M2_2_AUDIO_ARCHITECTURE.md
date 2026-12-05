# MAI M2.2 — Audio Architecture Document

**Date:** 2026-11-18  
**Milestone:** M2.2 — Real Linux Audio Integration  
**Scope:** `android/mai-audio-bridge` crate  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

## 1. Design Goals

- Real Linux audio integration via PipeWire as the primary backend.
- No fake audio playback, no fake device enumeration, no simulated successful ops.
- Explicit error handling, RAII resource ownership, safe Rust (minimal, documented unsafe only where the C threading contract requires it).
- Preserve existing public APIs (`AudioBackend` trait, `AudioFormat`, `AudioDevice`, `AudioStream`, `AudioStreamType`); do not break M2.1.
- Keep Android audio handling (`AndroidAudio`) separate from Linux audio transport (`PipeWireBackend`).
- WSL2-safe: compiles and unit-tests without a PipeWire daemon; integration tests skip explicitly when the daemon is unavailable.

## 2. Audio Pipeline

```
Android Audio API (AndroidAudio)
        |  stream type, volume, focus, PCM samples
        v
MAI Audio Bridge (AudioBackend trait)
        |  AudioFormat (sample rate, channels, layout, format, buffer/period)
        v
Audio Format Conversion (SampleFormat/ChannelLayout <-> spa raw format)
        |  spa Pod format params
        v
Audio Buffer Management (PipeWire stream dequeue/queue + Buffer::datas_mut)
        |  raw PCM frames
        v
PipeWire Backend (ThreadLoopBox + Context/Core/Registry/Stream retained)
        |  PipeWire protocol over Unix socket
        v
Linux Audio System (PipeWire daemon -> ALSA/Bluetooth/etc.)
```

This is the reference pipeline; no unnecessary layers are introduced beyond format conversion and buffer management, which are required for real integration.

## 3. Component Responsibilities

### 3.1 PipeWireBackend (Linux transport)

Owns a real, long-lived PipeWire session:

- `ThreadLoopBox` — PipeWire main loop running on its own internal thread (`pw_thread_loop_start`).
- `ContextBox` + `CoreBox` — connection to the PipeWire daemon.
- `RegistryBox` — object registry for device/node enumeration.
- Per-stream `StreamBox` — retained so the stream stays alive beyond `open_stream()`.
- `Arc<RwLock<HashMap<String, AudioDevice>>>` — discovered devices.
- `Arc<RwLock<HashMap<Uuid, StreamEntry>>>` — active streams.

All access to loop-associated PipeWire objects is gated by `thread_loop.lock()` (`ThreadLoopLockGuard`), which is PipeWire's documented multi-threaded access protocol. Because the underlying FFI types are not `Send`/`Sync`, `PipeWireBackend` manually implements `Send`/`Sync` with a documented invariant (every method acquires the loop lock before touching PipeWire objects). This is legitimate, documented unsafe — not a shortcut.

### 3.2 Audio format conversion

Maps `SampleFormat` (S16LE, S24LE, S32LE, F32LE, F64LE, U8) and `ChannelLayout` (Mono, Stereo, ...) to PipeWire/spa audio format parameters:

- Sample format → spa `AUDIO_FORMAT_*` (raw format enum).
- Sample rate → spa `Rate` (u32).
- Channels → spa `Channels` (u32).
- Channel layout → spa `Channel` position array / `position` property.

Builds spa `Pod` format params (`ParamType::Format`, `MediaType::Audio`, `MediaSubtype::Raw`) for `stream.connect(params)`. Incompatible formats are rejected with `FormatNotSupported` / `FormatNegotiationFailed` — never silently reinterpreted.

### 3.3 Audio buffer management

For playback (sink):
1. Register `io_changed` listener on the stream.
2. On callback: `stream.dequeue_buffer()` → `Buffer`.
3. Write PCM frames into `Buffer::datas_mut()[0]`.
4. Drop `Buffer` → PipeWire queues it (`queue_raw_buffer`).

For capture (source): symmetric — dequeue (PipeWire-filled), read `datas_mut()`, drop (queue).

- `AudioStream`/`StreamEntry` tracks `bytes_processed`, `underruns`, `overruns`, `start_time`, `running`.
- Buffer duration and period size are derived from `AudioFormat.buffer_size`/`period_size` and sample rate (documented, not claimed as measured without hardware).

### 3.4 AndroidAudio (Android side)

Keeps stubs for Android audio policy/flinger/focus (no real Android binder integration in scope). Delegates stream transport to the selected `AudioBackend`. `AudioFocusGain`/`AudioFocusResult` are consolidated here (defined once in `lib.rs`, re-exported/used by `android_audio.rs` — duplicate removed).

## 4. Threading Model

| Object | Thread affinity | Access rule |
|--------|----------------|-------------|
| `ThreadLoopBox` | Creation thread (owns internal loop thread) | Never moved after creation; accessed via `lock()` |
| `ContextBox`/`CoreBox`/`RegistryBox`/`StreamBox` | Loop thread | Only while `thread_loop.lock()` is held |
| Backend `Arc<RwLock<...>>` maps | Any thread | Lock-free concurrent read/write via RwLock |
| Stream `io_changed` callback | Loop thread | Closes over `Arc` clones of backend state |

`ThreadLoop::lock()` (`ThreadLoopLockGuard`) guarantees the loop thread is not accessing loop objects while the guard is held, satisfying PipeWire's threading contract from async tasks running on other threads.

## 5. Error Handling

All failures surface as explicit `AudioBridgeError` variants:

- `PipeWireUnavailable` — no PipeWire daemon/socket (connection refused).
- `DeviceNotFound` — requested device absent.
- `StreamCreationFailed` — PipeWire stream create/connect/activate failed.
- `FormatNotSupported` / `FormatNegotiationFailed` — format not accepted by backend.
- `PermissionDenied` — cannot open PipeWire socket.
- `DeviceBusy` — device/stream already in use.
- `StreamError` — stream not running / invalid op.
- `FormatNegotiationFailed` — spa param negotiation failed.

No silent swallowing; every PipeWire error code is mapped and propagated.

## 6. WSL2 Considerations

- PipeWire **system libraries are installed** (`libpipewire-0.3`, `libpulse`), so the crate compiles on WSL2.
- **No PipeWire daemon runs** in WSL2 → `context.connect()` fails at runtime.
- Integration tests detect daemon absence (socket/connection failure) and **skip explicitly**; skipped is never counted as passed.
- `cargo check` / `cargo test --lib` / `cargo clippy` / `cargo fmt` work without the daemon.

## 7. What Is NOT in Scope (deferred)

- PulseAudio real backend (existing `PulseAudioBackend` remains a documented, non-recursive stub; PipeWire is the primary backend).
- Real Android binder/AudioFlinger integration (`AndroidAudio` stays a stub).
- Latency measurements requiring hardware (figures documented as derived, not measured).
- ALSA/direct hardware access, Bluetooth SCO, hardware offload.
- `cpal` usage (declared dep unused; removed).

## 8. Files

| File | Role |
|------|------|
| `mai-audio-bridge/src/lib.rs` | Types, `AudioBackend` trait, consolidated focus enums |
| `mai-audio-bridge/src/pipewire_backend.rs` | Real PipeWire backend (retained loop/core/registry/streams) |
| `mai-audio-bridge/src/pulseaudio_backend.rs` | PulseAudio backend (recursion fixed; non-functional stub documented) |
| `mai-audio-bridge/src/android_audio.rs` | Android audio side (stubs; focus enums re-exported) |
| `mai-audio-bridge/src/device.rs` | `DeviceManager` (unchanged) |
| `mai-audio-bridge/src/mixer.rs` | `Mixer` (unchanged) |
| `mai-audio-bridge/src/stream.rs` | `AudioStreamHandle`/`StreamManager` (unchanged) |
| `mai-audio-bridge/Cargo.toml` | Remove unused `cpal` + `pulse-simple` |
| `tests/audio_integration.rs` | Integration tests (daemon-gated) |

## 9. Completion Criteria (M2.2)

- Real PipeWire backend implemented (retained streams, real enumeration).
- Audio stream lifecycle works (open → activate → write/read → close → destroy).
- Format handling validated by unit tests.
- Unit tests pass; available integration tests pass (daemon-gated).
- `cargo check --workspace`, `cargo test --workspace`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets` green.
- Documentation complete.
- Physical audio validation explicitly marked PENDING (no daemon/hardware in WSL2).

---
*Architecture document generated: 2026-11-18*
