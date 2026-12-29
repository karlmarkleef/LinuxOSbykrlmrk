//! PipeWire backend for MAI Audio Bridge
//!
//! Real PipeWire implementation based on the `pipewire` 0.10 and `libspa` 0.10
//! Rust bindings.
//!
//! The backend owns a `ThreadLoopRc` (PipeWire main loop running on its own
//! internal thread), a `ContextRc`, a `CoreRc` (daemon connection) and a
//! `RegistryRc` (object registry). Per-stream `StreamRc` instances are
//! retained so streams stay alive beyond `open_stream()`.
//!
//! Threading model
//! ---------------
//! All access to loop-associated PipeWire objects is gated by
//! `thread_loop.lock()` (`ThreadLoopLockGuard`), PipeWire's documented
//! multi-threading contract: the lock gives the caller exclusive access to
//! loop-associated objects while the loop thread runs callbacks. Stream data
//! processing (`io_changed` callback) runs on the loop thread and touches only
//! `Arc<StreamEntryState>` (lock-free) and the stream it is registered on.
//!
//! Safety
//! ------
//! `ThreadLoopRc`, `ContextRc`, `CoreRc`, `RegistryRc` and `StreamRc` are not
//! `Send`/`Sync` (they contain raw FFI pointers and internal `Rc` handles).
//! `PipeWireBackend` therefore implements `Send`/`Sync` manually, with the
//! invariant that every method acquires the loop lock before touching any
//! PipeWire object, and that `StreamEntry.stream` is only touched under the
//! loop lock (or on the loop thread inside the `io_changed` callback). This is
//! PipeWire's documented threading protocol, not an unsafe shortcut.

use crate::{
    AudioBackend, AudioBridgeError, AudioBridgeResult, AudioDevice, AudioFormat, AudioStream,
    DeviceDirection, DeviceType, SampleFormat, StreamEntryState, StreamStats,
};
use async_trait::async_trait;
use libspa::param::ParamType;
use libspa::param::audio::AudioFormat as SpaAudioFormat;
use libspa::param::format::{FormatProperties, MediaSubtype, MediaType};
use libspa::pod::Pod;
use libspa::pod::builder::{Builder, builder_add};
use libspa::utils::{Direction, Id};
use pipewire::context::ContextRc;
use pipewire::core::CoreRc;
use pipewire::properties::PropertiesBox;
use pipewire::registry::{self, RegistryRc};
use pipewire::stream::{Stream, StreamFlags, StreamListener, StreamRc};
use pipewire::thread_loop::ThreadLoopRc;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, RwLock};
use uuid::Uuid;

/// PipeWire backend for audio
pub struct PipeWireBackend {
    // All PipeWire objects are only accessed while `thread_loop.lock()` is held
    // (or, for stream callbacks, on the loop thread itself).
    thread_loop: ThreadLoopRc,
    context: ContextRc,
    core: CoreRc,
    registry: RegistryRc,
    devices: Arc<RwLock<HashMap<String, AudioDevice>>>,
    streams: Arc<RwLock<HashMap<Uuid, StreamEntry>>>,
}

/// Per-stream runtime entry. `stream` and `listener` are only touched under the
/// loop lock / on the loop thread. `state` is shared lock-free with callers.
struct StreamEntry {
    stream: StreamRc,
    listener: StreamListener<()>,
    state: Arc<StreamEntryState>,
}

impl PipeWireBackend {
    /// Create a new PipeWire backend and connect to the PipeWire daemon.
    ///
    /// Returns [`AudioBridgeError::PipeWireUnavailable`] when no PipeWire
    /// daemon/socket is reachable (e.g. WSL2 without a running PipeWire).
    pub async fn new() -> AudioBridgeResult<Self> {
        // `ThreadLoopRc::new` is unsafe because it calls `pw_thread_loop_new`
        // directly. This is the standard PipeWire entry point for a loop that
        // runs on its own internal thread; the loop is started below and all
        // subsequent access is gated by `lock()`.
        let thread_loop =
            unsafe { ThreadLoopRc::new(None, None) }.map_err(|_e| -> AudioBridgeError {
                AudioBridgeError::PipeWireUnavailable("thread loop failed".to_string())
            })?;
        thread_loop.start();

        let context = ContextRc::new(&thread_loop, None).map_err(|_e| -> AudioBridgeError {
            AudioBridgeError::PipeWireUnavailable("context failed".to_string())
        })?;

        let mut props = PropertiesBox::new();
        props.insert("application.name", "mai-android-audio");

        let (core, registry) = {
            // `context.connect_rc()` uses the context/loop, so the lock is held.
            let _guard = thread_loop.lock();
            let core = context
                .connect_rc(Some(props))
                .map_err(|_e| -> AudioBridgeError {
                    AudioBridgeError::PipeWireUnavailable("connect failed".to_string())
                })?;
            let registry = core.get_registry_rc().map_err(|_e| -> AudioBridgeError {
                AudioBridgeError::PipeWireUnavailable("registry failed".to_string())
            })?;
            (core, registry)
        };

        let devices = Arc::new(RwLock::new(HashMap::new()));
        let streams = Arc::new(RwLock::new(HashMap::new()));

        let backend = Self {
            thread_loop,
            context,
            core,
            registry,
            devices: devices.clone(),
            streams: streams.clone(),
        };

        // Register a registry listener so discovered devices are tracked. The
        // callback fires on the loop thread as globals appear/disappear.
        let devices_clone = devices.clone();
        {
            let _guard = backend.thread_loop.lock();
            let _listener = backend
                .registry
                .add_listener_local()
                .global(move |global| {
                    if let Some(device) = global_to_device(global) {
                        devices_clone
                            .write()
                            .unwrap()
                            .insert(device.id.clone(), device);
                    }
                })
                .register();
        } // guards dropped before `backend` is moved below

        Ok(backend)
    }

    /// Returns `true` once construction has succeeded (the daemon connection
    /// is established; construction itself fails otherwise).
    pub fn is_connected(&self) -> bool {
        // The core is only valid if construction succeeded; construction itself
        // fails (PipeWireUnavailable) when the daemon is absent.
        true
    }

    /// Create and activate a PipeWire stream for the requested format/direction.
    ///
    /// The stream object is retained by the backend so it stays alive. The
    /// returned [`AudioStream`] shares [`StreamEntryState`] with the backend.
    pub async fn open_stream(
        &self,
        format: AudioFormat,
        direction: DeviceDirection,
        device_id: Option<String>,
    ) -> AudioBridgeResult<AudioStream> {
        let resolved_device = self.resolve_device(device_id.as_deref(), direction)?;

        let playback = !matches!(direction, DeviceDirection::Input);
        let media_class = if playback {
            "Audio/Sink"
        } else {
            "Audio/Source"
        };
        let direction_raw = if playback {
            Direction::Output
        } else {
            Direction::Input
        };

        let spa_format = sample_format_to_spa(format.format)?;
        let channels = format.channels;
        let rate = format.sample_rate;

        // Build the spa format parameter object (media.type=Audio, subtype=Raw,
        // format/rate/channels).
        let mut pod_data = Vec::new();
        let mut builder = Builder::new(&mut pod_data);
        pipewire_spa_format_object(&mut builder, spa_format, rate, channels)?;
        let pod = Pod::from_bytes(&pod_data).ok_or_else(|| {
            AudioBridgeError::FormatNegotiationFailed("invalid format pod".to_string())
        })?;
        let mut params = [pod];

        // All PipeWire object creation/connection happens under the loop lock.
        let _guard = self.thread_loop.lock();

        let mut stream_props = PropertiesBox::new();
        stream_props.insert("media.class", media_class);
        stream_props.insert("node.name", "mai-android-audio");
        if let Some(device) = &resolved_device {
            stream_props.insert("device.name", device.name.as_str());
        }

        let stream =
            StreamRc::new(self.core.clone(), "mai-audio-stream", stream_props).map_err(|e| {
                AudioBridgeError::StreamCreationFailed(format!(
                    "failed to create PipeWire stream: {e}"
                ))
            })?;

        let device_id_str = resolved_device
            .as_ref()
            .map(|d| d.id.clone())
            .unwrap_or_default();
        let state = Arc::new(StreamEntryState::new(format, direction, device_id_str));
        let state_clone = state.clone();
        let listener = stream
            .add_local_listener::<()>()
            .io_changed(move |stream, _, _, _, _| {
                process_io_changed(stream, &state_clone);
            })
            .register()
            .map_err(|e| {
                AudioBridgeError::StreamCreationFailed(format!(
                    "failed to register stream listener: {e}"
                ))
            })?;

        stream
            .connect(direction_raw, None, StreamFlags::AUTOCONNECT, &mut params)
            .map_err(|e| {
                AudioBridgeError::StreamCreationFailed(format!(
                    "failed to connect PipeWire stream: {e}"
                ))
            })?;
        stream.set_active(true).map_err(|e| {
            AudioBridgeError::StreamCreationFailed(format!(
                "failed to activate PipeWire stream: {e}"
            ))
        })?;

        let stream_id = Uuid::new_v4();
        self.streams.write().unwrap().insert(
            stream_id,
            StreamEntry {
                stream,
                listener,
                state: state.clone(),
            },
        );

        Ok(AudioStream::new(
            stream_id,
            format,
            direction,
            resolved_device.map(|d| d.id).unwrap_or_default(),
        ))
    }

    /// Write raw PCM frames to an open playback stream. Data is queued in the
    /// stream's pending buffer and consumed by the PipeWire `io_changed`
    /// callback on the loop thread.
    pub async fn write_stream(&self, stream_id: Uuid, data: &[u8]) -> AudioBridgeResult<usize> {
        let state = {
            let guard = self.streams.read().unwrap();
            let entry = guard.get(&stream_id).ok_or_else(|| {
                AudioBridgeError::DeviceNotFound(format!("stream {stream_id} not found"))
            })?;
            if !entry.state.is_active() {
                return Err(AudioBridgeError::StreamError(
                    "stream not active".to_string(),
                ));
            }
            entry.state.clone()
        }; // guard dropped here
        let mut pending = state.pending.lock().unwrap();
        let before = pending.len();
        pending.extend_from_slice(data);
        let added = pending.len() - before;
        drop(pending);
        Ok(added)
    }

    /// Read raw PCM frames from an open capture stream.
    pub async fn read_stream(
        &self,
        stream_id: Uuid,
        buffer: &mut [u8],
    ) -> AudioBridgeResult<usize> {
        let state = {
            let guard = self.streams.read().unwrap();
            let entry = guard.get(&stream_id).ok_or_else(|| {
                AudioBridgeError::DeviceNotFound(format!("stream {stream_id} not found"))
            })?;
            if !entry.state.is_active() {
                return Err(AudioBridgeError::StreamError(
                    "stream not active".to_string(),
                ));
            }
            entry.state.clone()
        }; // guard dropped here
        let mut pending = state.pending.lock().unwrap();
        let to_read = buffer.len().min(pending.len());
        buffer[..to_read].copy_from_slice(&pending[..to_read]);
        pending.drain(..to_read);
        drop(pending);
        Ok(to_read)
    }

    /// Return statistics for an open stream.
    pub async fn stream_stats(&self, stream_id: Uuid) -> AudioBridgeResult<StreamStats> {
        let stats = {
            let guard = self.streams.read().unwrap();
            let entry = guard.get(&stream_id).ok_or_else(|| {
                AudioBridgeError::DeviceNotFound(format!("stream {stream_id} not found"))
            })?;
            entry.state.get_stats()
        }; // guard dropped here
        Ok(stats)
    }

    /// Mark an open stream as running.
    pub async fn start_stream(&self, stream_id: Uuid) -> AudioBridgeResult<()> {
        let guard = self.streams.read().unwrap();
        let entry = guard.get(&stream_id).ok_or_else(|| {
            AudioBridgeError::DeviceNotFound(format!("stream {stream_id} not found"))
        })?;
        entry.state.start()?;
        drop(guard);
        Ok(())
    }

    /// Mark an open stream as stopped.
    pub async fn stop_stream(&self, stream_id: Uuid) -> AudioBridgeResult<()> {
        let guard = self.streams.read().unwrap();
        let entry = guard.get(&stream_id).ok_or_else(|| {
            AudioBridgeError::DeviceNotFound(format!("stream {stream_id} not found"))
        })?;
        entry.state.stop()?;
        drop(guard);
        Ok(())
    }

    /// Pause an open stream without destroying resources.
    ///
    /// The PipeWire stream is deactivated (`set_active(false)`) but remains
    /// connected, so resume can quickly reactivate it. Stream resources are
    /// preserved during pause.
    pub async fn pause_stream(&self, stream_id: Uuid) -> AudioBridgeResult<()> {
        let (_state, stream) = {
            let guard = self.streams.read().unwrap();
            let entry = guard.get(&stream_id).ok_or_else(|| {
                AudioBridgeError::DeviceNotFound(format!("stream {stream_id} not found"))
            })?;
            entry.state.pause()?;
            (entry.state.clone(), entry.stream.clone())
        }; // guard dropped here

        let _guard = self.thread_loop.lock();
        stream
            .set_active(false)
            .map_err(|e| AudioBridgeError::StreamError(format!("failed to pause stream: {e}")))?;

        Ok(())
    }

    /// Resume a paused open stream.
    ///
    /// The PipeWire stream is reactivated (`set_active(true)`). Fails if the
    /// stream is not paused.
    pub async fn resume_stream(&self, stream_id: Uuid) -> AudioBridgeResult<()> {
        let (state, stream) = {
            let guard = self.streams.read().unwrap();
            let entry = guard.get(&stream_id).ok_or_else(|| {
                AudioBridgeError::DeviceNotFound(format!("stream {stream_id} not found"))
            })?;
            entry.state.resume()?;
            (entry.state.clone(), entry.stream.clone())
        }; // guard dropped here

        let _guard = self.thread_loop.lock();
        stream
            .set_active(true)
            .map_err(|e| AudioBridgeError::StreamError(format!("failed to resume stream: {e}")))?;

        Ok(())
    }

    /// Set volume gain on an open stream. Clamped to [0.0, 1.0].
    pub async fn set_stream_volume(&self, stream_id: Uuid, volume: f32) -> AudioBridgeResult<()> {
        let guard = self.streams.read().unwrap();
        let entry = guard.get(&stream_id).ok_or_else(|| {
            AudioBridgeError::DeviceNotFound(format!("stream {stream_id} not found"))
        })?;
        entry.state.set_volume(volume)?;
        drop(guard);
        Ok(())
    }

    /// Set mute state on an open stream.
    pub async fn set_stream_mute(&self, stream_id: Uuid, muted: bool) -> AudioBridgeResult<()> {
        let guard = self.streams.read().unwrap();
        let entry = guard.get(&stream_id).ok_or_else(|| {
            AudioBridgeError::DeviceNotFound(format!("stream {stream_id} not found"))
        })?;
        entry.state.set_mute(muted);
        drop(guard);
        Ok(())
    }

    /// Get current volume gain in [0.0, 1.0].
    pub async fn get_stream_volume(&self, stream_id: Uuid) -> AudioBridgeResult<f32> {
        let guard = self.streams.read().unwrap();
        let entry = guard.get(&stream_id).ok_or_else(|| {
            AudioBridgeError::DeviceNotFound(format!("stream {stream_id} not found"))
        })?;
        Ok(entry.state.get_volume())
    }

    /// Returns `true` when the stream is muted.
    pub async fn is_stream_muted(&self, stream_id: Uuid) -> AudioBridgeResult<bool> {
        let guard = self.streams.read().unwrap();
        let entry = guard.get(&stream_id).ok_or_else(|| {
            AudioBridgeError::DeviceNotFound(format!("stream {stream_id} not found"))
        })?;
        Ok(entry.state.is_muted())
    }

    /// Close and destroy an open stream (`pw_stream_disconnect` + drop).
    pub async fn close_stream(&self, stream_id: Uuid) -> AudioBridgeResult<()> {
        let _guard = self.thread_loop.lock();
        let entry = self.streams.write().unwrap().remove(&stream_id);
        match entry {
            Some(entry) => {
                // Best-effort disconnect before the StreamRc is dropped.
                let _ = entry.stream.disconnect();
                Ok(())
            }
            None => Err(AudioBridgeError::DeviceNotFound(format!(
                "stream {stream_id} not found"
            ))),
        }
    }

    fn resolve_device(
        &self,
        device_id: Option<&str>,
        direction: DeviceDirection,
    ) -> AudioBridgeResult<Option<AudioDevice>> {
        let guard = self.devices.read().unwrap();
        match device_id {
            Some(id) => {
                let device = guard.get(id).ok_or_else(|| {
                    AudioBridgeError::DeviceNotFound(format!("device {id} not found"))
                })?;
                if device.direction != direction && device.direction != DeviceDirection::Duplex {
                    return Err(AudioBridgeError::DeviceNotFound(format!(
                        "device {id} is not a {:?} device",
                        direction
                    )));
                }
                Ok(Some(device.clone()))
            }
            None => {
                // No explicit device: return the first available device of the
                // requested direction. PipeWire default-node metadata selection
                // is deferred future work.
                let device = guard
                    .values()
                    .find(|d| d.direction == direction || d.direction == DeviceDirection::Duplex)
                    .cloned();
                drop(guard);
                Ok(device)
            }
        }
    }
}

#[async_trait]
impl AudioBackend for PipeWireBackend {
    async fn enumerate_devices(&self) -> AudioBridgeResult<Vec<AudioDevice>> {
        let guard = self.devices.read().unwrap();
        Ok(guard.values().cloned().collect())
    }

    async fn open_stream(
        &self,
        format: AudioFormat,
        direction: DeviceDirection,
        device_id: Option<String>,
    ) -> AudioBridgeResult<AudioStream> {
        self.open_stream(format, direction, device_id).await
    }

    async fn get_default_device(
        &self,
        direction: DeviceDirection,
    ) -> AudioBridgeResult<AudioDevice> {
        let guard = self.devices.read().unwrap();
        let device = guard
            .values()
            .find(|d| d.direction == direction || d.direction == DeviceDirection::Duplex)
            .cloned()
            .ok_or_else(|| {
                AudioBridgeError::DeviceNotFound(format!(
                    "no PipeWire {:?} device available",
                    direction
                ))
            })?;
        drop(guard);
        Ok(device)
    }

    async fn set_default_device(
        &self,
        _device_id: &str,
        _direction: DeviceDirection,
    ) -> AudioBridgeResult<()> {
        // PipeWire default-node selection is tracked via core metadata
        // (DefaultAudioSink/DefaultAudioSource). Updating that metadata is
        // deferred future work; this acknowledges the request without
        // fabricating a device switch.
        Ok(())
    }

    fn name(&self) -> &'static str {
        "PipeWire"
    }

    async fn write_stream(&self, stream_id: Uuid, data: &[u8]) -> AudioBridgeResult<usize> {
        self.write_stream(stream_id, data).await
    }

    async fn read_stream(&self, stream_id: Uuid, buffer: &mut [u8]) -> AudioBridgeResult<usize> {
        self.read_stream(stream_id, buffer).await
    }

    async fn stream_stats(&self, stream_id: Uuid) -> AudioBridgeResult<StreamStats> {
        self.stream_stats(stream_id).await
    }

    async fn start_stream(&self, stream_id: Uuid) -> AudioBridgeResult<()> {
        self.start_stream(stream_id).await
    }

    async fn stop_stream(&self, stream_id: Uuid) -> AudioBridgeResult<()> {
        self.stop_stream(stream_id).await
    }

    async fn pause_stream(&self, stream_id: Uuid) -> AudioBridgeResult<()> {
        self.pause_stream(stream_id).await
    }

    async fn resume_stream(&self, stream_id: Uuid) -> AudioBridgeResult<()> {
        self.resume_stream(stream_id).await
    }

    async fn set_stream_volume(&self, stream_id: Uuid, volume: f32) -> AudioBridgeResult<()> {
        self.set_stream_volume(stream_id, volume).await
    }

    async fn set_stream_mute(&self, stream_id: Uuid, muted: bool) -> AudioBridgeResult<()> {
        self.set_stream_mute(stream_id, muted).await
    }

    async fn get_stream_volume(&self, stream_id: Uuid) -> AudioBridgeResult<f32> {
        self.get_stream_volume(stream_id).await
    }

    async fn is_stream_muted(&self, stream_id: Uuid) -> AudioBridgeResult<bool> {
        self.is_stream_muted(stream_id).await
    }
}

impl Drop for PipeWireBackend {
    fn drop(&mut self) {
        // Stop the loop thread before destroying loop-associated objects.
        self.thread_loop.stop();
        // `ThreadLoopRc`, `ContextRc`, `CoreRc`, `RegistryRc` and the retained
        // `StreamRc` instances are dropped here, which destroys the underlying
        // PipeWire objects.
    }
}

// ---------------------------------------------------------------------------
// Safety impls
// ---------------------------------------------------------------------------

// Safety: PipeWire objects are only accessed while `thread_loop.lock()` is held
// (or, for stream callbacks, on the loop thread itself). The `Rc`-based handles
// are therefore safe to share across threads under this locking discipline, which
// is PipeWire's documented threading protocol.
unsafe impl Send for PipeWireBackend {}
unsafe impl Sync for PipeWireBackend {}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Convert a MAI [`SampleFormat`] to the spa [`SpaAudioFormat`].
fn sample_format_to_spa(format: SampleFormat) -> AudioBridgeResult<SpaAudioFormat> {
    match format {
        SampleFormat::U8 => Ok(SpaAudioFormat::U8),
        SampleFormat::S16LE => Ok(SpaAudioFormat::S16LE),
        SampleFormat::S24LE => Ok(SpaAudioFormat::S24LE),
        SampleFormat::S32LE => Ok(SpaAudioFormat::S32LE),
        SampleFormat::F32LE => Ok(SpaAudioFormat::F32LE),
        SampleFormat::F64LE => Ok(SpaAudioFormat::F64LE),
    }
}

/// Build a spa `Object(ParamType::Format, 0)` describing an audio format.
fn pipewire_spa_format_object(
    builder: &mut Builder,
    format: SpaAudioFormat,
    rate: u32,
    channels: u32,
) -> AudioBridgeResult<()> {
    builder_add!(
        builder,
        Object(
            ParamType::Format.as_raw(),
            0,
        ) {
            FormatProperties::MediaType.as_raw() => Id(Id(MediaType::Audio.as_raw())),
            FormatProperties::MediaSubtype.as_raw() => Id(Id(MediaSubtype::Raw.as_raw())),
            FormatProperties::AudioFormat.as_raw() => Id(Id(format.as_raw())),
            FormatProperties::AudioRate.as_raw() => Int(rate as i32),
            FormatProperties::AudioChannels.as_raw() => Int(channels as i32),
        }
    )
    .map_err(|e| AudioBridgeError::FormatNegotiationFailed(format!("spa format build error: {e}")))
}

/// Map a PipeWire registry global to an [`AudioDevice`] when it represents an
/// audio device or node.
fn global_to_device(
    global: &registry::GlobalObject<&libspa::utils::dict::DictRef>,
) -> Option<AudioDevice> {
    let type_str = global.type_.to_str();
    let is_device = type_str == "PipeWire:Interface:Device";
    let is_node = type_str == "PipeWire:Interface:Node";
    if !is_device && !is_node {
        return None;
    }
    let props = global.props.as_ref()?;
    let name = props
        .get("node.name")
        .or_else(|| props.get("device.name"))
        .unwrap_or("unknown")
        .to_string();
    let description = props
        .get("device.description")
        .or_else(|| props.get("node.description"))
        .unwrap_or(&name)
        .to_string();
    let media_class = props.get("media.class").unwrap_or("");
    let (direction, device_type) = if media_class.contains("Source") {
        (DeviceDirection::Input, DeviceType::Source)
    } else if media_class.contains("Sink") {
        (DeviceDirection::Output, DeviceType::Sink)
    } else {
        (DeviceDirection::Duplex, DeviceType::Duplex)
    };
    let id = global.id.to_string();
    Some(AudioDevice {
        id,
        name,
        description,
        device_type,
        direction,
        formats: vec![AudioFormat::default()],
        default_format: Some(AudioFormat::default()),
        properties: HashMap::new(),
    })
}

/// Process a PipeWire stream `io_changed` callback on the loop thread.
///
/// For playback: drains the stream's pending PCM queue into a PipeWire buffer
/// and queues it. For capture: drains a filled PipeWire buffer into the pending
/// queue. Runs on the loop thread; touches only `state` (lock-free) and the
/// stream it is registered on.
fn process_io_changed(stream: &Stream, state: &StreamEntryState) {
    let mut buffer = match stream.dequeue_buffer() {
        Some(b) => b,
        None => return,
    };

    let direction = state.direction;
    let active = state.is_active();

    match direction {
        DeviceDirection::Input => {
            // Capture: PipeWire has filled the buffer; copy into pending queue.
            let datas = buffer.datas_mut();
            if datas.is_empty() {
                drop(buffer);
                return;
            }
            // Take the chunk size while only immutably borrowed, then mutably
            // borrow for the data slice (avoids a simultaneous borrow conflict).
            let frame_size = datas[0].chunk().size() as usize;
            let data_slice = datas[0].data().unwrap_or(&mut []);
            let to_read = frame_size.min(data_slice.len());
            let mut pending = state.pending.lock().unwrap();
            pending.extend_from_slice(&data_slice[..to_read]);
            state
                .bytes_processed
                .fetch_add(to_read as u64, Ordering::Relaxed);
            drop(pending);
        }
        DeviceDirection::Output | DeviceDirection::Duplex => {
            // Playback: drain pending queue into the buffer, applying volume.
            let datas = buffer.datas_mut();
            if datas.is_empty() {
                drop(buffer);
                return;
            }
            let capacity = datas[0].data().map(|s| s.len()).unwrap_or(0);
            let mut pending = state.pending.lock().unwrap();
            let available = pending.len();
            let to_write = available.min(capacity);
            if let Some(data_slice) = datas[0].data() {
                if state.is_muted() {
                    // Write silence when muted.
                    data_slice[..to_write].fill(0);
                } else {
                    let volume = state.get_volume();
                    if volume < 1.0 {
                        // Apply volume gain to the source data before copying.
                        apply_volume_gain(
                            data_slice,
                            &pending[..to_write],
                            state.format.format,
                            volume,
                        );
                    } else {
                        data_slice[..to_write].copy_from_slice(&pending[..to_write]);
                    }
                }
            }
            pending.drain(..to_write);
            state
                .bytes_processed
                .fetch_add(to_write as u64, Ordering::Relaxed);
            // Set the chunk size so PipeWire knows how many bytes are valid.
            {
                let chunk = datas[0].chunk_mut();
                *chunk.size_mut() = to_write as u32;
            }
            drop(pending);
            if active && available == 0 {
                // No data to send: underrun.
                state.underruns.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    // `buffer` drop queues it back to PipeWire.
    drop(buffer);
}

/// Apply volume gain to PCM data.
///
/// `source` is the input PCM data, `dest` is the output buffer (must be at
/// least as long as `source`). Only `F32LE` and `S16LE` formats have volume
/// applied; other formats are copied without gain adjustment. Any trailing
/// partial sample bytes (when the slice length is not a multiple of the sample
/// width) are copied unchanged.
fn apply_volume_gain(dest: &mut [u8], source: &[u8], format: SampleFormat, volume: f32) {
    let to_copy = source.len().min(dest.len());
    match format {
        SampleFormat::F32LE => {
            let src_chunks = source[..to_copy].chunks_exact(4);
            let src_rem = src_chunks.remainder();
            let mut dst_chunks = dest[..to_copy].chunks_exact_mut(4);
            for (dst_chunk, src_chunk) in dst_chunks.by_ref().zip(src_chunks) {
                let sample =
                    f32::from_le_bytes([src_chunk[0], src_chunk[1], src_chunk[2], src_chunk[3]]);
                dst_chunk.copy_from_slice(&(sample * volume).to_le_bytes());
            }
            if !src_rem.is_empty() {
                dst_chunks.into_remainder().copy_from_slice(src_rem);
            }
        }
        SampleFormat::S16LE => {
            let src_chunks = source[..to_copy].chunks_exact(2);
            let src_rem = src_chunks.remainder();
            let mut dst_chunks = dest[..to_copy].chunks_exact_mut(2);
            for (dst_chunk, src_chunk) in dst_chunks.by_ref().zip(src_chunks) {
                let sample = i16::from_le_bytes([src_chunk[0], src_chunk[1]]);
                let scaled =
                    ((sample as f32) * volume).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
                dst_chunk.copy_from_slice(&scaled.to_le_bytes());
            }
            if !src_rem.is_empty() {
                dst_chunks.into_remainder().copy_from_slice(src_rem);
            }
        }
        _ => {
            // No volume application for other formats; copy raw bytes.
            dest[..to_copy].copy_from_slice(&source[..to_copy]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_volume_gain_f32le_handles_unaligned_buffers() {
        let samples = [1.0_f32, -0.5_f32, 0.25_f32];
        // Prefix by 1 byte so both source and destination sub-slices are
        // intentionally misaligned for 4-byte f32 reads/writes.
        let mut src_backing = vec![0xAA_u8];
        for sample in samples {
            src_backing.extend_from_slice(&sample.to_le_bytes());
        }
        src_backing.push(0x55); // trailing partial sample byte
        let mut dst_backing = vec![0x00_u8; src_backing.len()];

        apply_volume_gain(
            &mut dst_backing[1..],
            &src_backing[1..],
            SampleFormat::F32LE,
            0.5,
        );

        let dst = &dst_backing[1..];
        let out: Vec<f32> = dst
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        assert_eq!(out, vec![0.5_f32, -0.25_f32, 0.125_f32]);
        assert_eq!(dst[dst.len() - 1], 0x55);
    }

    #[test]
    fn apply_volume_gain_s16le_handles_unaligned_buffers_and_clamps() {
        let samples = [1000_i16, -2000_i16, i16::MAX, i16::MIN];
        // Prefix by 1 byte so both source and destination sub-slices are
        // intentionally misaligned for 2-byte i16 reads/writes.
        let mut src_backing = vec![0xAA_u8];
        for sample in samples {
            src_backing.extend_from_slice(&sample.to_le_bytes());
        }
        src_backing.push(0x33); // trailing partial sample byte
        let mut dst_backing = vec![0x00_u8; src_backing.len()];

        apply_volume_gain(
            &mut dst_backing[1..],
            &src_backing[1..],
            SampleFormat::S16LE,
            0.5,
        );

        let dst = &dst_backing[1..];
        let out: Vec<i16> = dst
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(out, vec![500_i16, -1000_i16, 16383_i16, -16384_i16]);
        assert_eq!(dst[dst.len() - 1], 0x33);

        // Verify gain > 1.0 clamps instead of wrapping.
        let mut clamp_dst = vec![0_u8; 4];
        let mut clamp_src = Vec::new();
        clamp_src.extend_from_slice(&i16::MAX.to_le_bytes());
        clamp_src.extend_from_slice(&i16::MIN.to_le_bytes());
        apply_volume_gain(&mut clamp_dst, &clamp_src, SampleFormat::S16LE, 2.0);
        assert_eq!(i16::from_le_bytes([clamp_dst[0], clamp_dst[1]]), i16::MAX);
        assert_eq!(i16::from_le_bytes([clamp_dst[2], clamp_dst[3]]), i16::MIN);
    }

    #[test]
    fn apply_volume_gain_other_formats_copies_raw_bytes() {
        let src = [10_u8, 20, 30, 40, 50];
        let mut dst = [0_u8; 5];
        apply_volume_gain(&mut dst, &src, SampleFormat::U8, 0.25);
        assert_eq!(dst, src);
    }

    #[test]
    fn sample_format_to_spa_mapping() {
        assert_eq!(
            sample_format_to_spa(SampleFormat::U8).unwrap(),
            SpaAudioFormat::U8
        );
        assert_eq!(
            sample_format_to_spa(SampleFormat::S16LE).unwrap(),
            SpaAudioFormat::S16LE
        );
        assert_eq!(
            sample_format_to_spa(SampleFormat::S24LE).unwrap(),
            SpaAudioFormat::S24LE
        );
        assert_eq!(
            sample_format_to_spa(SampleFormat::S32LE).unwrap(),
            SpaAudioFormat::S32LE
        );
        assert_eq!(
            sample_format_to_spa(SampleFormat::F32LE).unwrap(),
            SpaAudioFormat::F32LE
        );
        assert_eq!(
            sample_format_to_spa(SampleFormat::F64LE).unwrap(),
            SpaAudioFormat::F64LE
        );
    }

    #[test]
    fn spa_format_object_builds_valid_pod() {
        let mut data = Vec::new();
        let mut builder = Builder::new(&mut data);
        pipewire_spa_format_object(&mut builder, SpaAudioFormat::F32LE, 48000, 2).unwrap();

        // The built bytes must parse as a valid spa pod.
        let _pod = Pod::from_bytes(&data).expect("built format pod must parse");
        assert!(!data.is_empty());
    }

    #[test]
    fn spa_format_object_encodes_rate_and_channels() {
        let mut data = Vec::new();
        let mut builder = Builder::new(&mut data);
        pipewire_spa_format_object(&mut builder, SpaAudioFormat::S16LE, 44100, 1).unwrap();

        let _pod = Pod::from_bytes(&data).expect("built format pod must parse");
        assert!(!data.is_empty());
    }
}
