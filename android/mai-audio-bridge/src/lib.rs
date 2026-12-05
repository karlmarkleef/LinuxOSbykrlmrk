//! MAI Audio Bridge - Android audio to PipeWire/PulseAudio routing
//!
//! This crate provides audio routing between Android applications
// running in Waydroid and the Mark Linux PipeWire/PulseAudio audio system.

pub mod android_audio;
pub mod device;
pub mod mixer;
pub mod pipewire_backend;
pub mod pulseaudio_backend;
pub mod stream;

pub use self::android_audio::{AndroidAudio, format_for_stream_type};
pub use self::pipewire_backend::PipeWireBackend;
pub use self::pulseaudio_backend::PulseAudioBackend;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{RwLock, mpsc};
use tracing::{debug, error, info, warn};
use uuid::Uuid;

/// Result type for audio bridge operations
pub type AudioBridgeResult<T> = Result<T, AudioBridgeError>;

/// Audio Bridge specific errors
#[derive(Error, Debug)]
pub enum AudioBridgeError {
    #[error("PipeWire not available: {0}")]
    PipeWireUnavailable(String),

    #[error("PulseAudio not available: {0}")]
    PulseAudioUnavailable(String),

    #[error("Audio device not found: {0}")]
    DeviceNotFound(String),

    #[error("Stream creation failed: {0}")]
    StreamCreationFailed(String),

    #[error("Format not supported: {0}")]
    FormatNotSupported(String),

    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    #[error("IPC error: {0}")]
    IpcError(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),

    #[error("Configuration error: {0}")]
    ConfigError(String),

    #[error("Stream error: {0}")]
    StreamError(String),

    #[error("Device busy: {0}")]
    DeviceBusy(String),

    #[error("Format negotiation failed: {0}")]
    FormatNegotiationFailed(String),
}

/// Audio sample format
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SampleFormat {
    S16LE,
    S24LE,
    S32LE,
    F32LE,
    F64LE,
    U8,
}

impl SampleFormat {
    pub fn default() -> Self {
        SampleFormat::F32LE
    }

    /// Bytes per sample for this interleaved sample format.
    pub fn bytes_per_sample(&self) -> usize {
        match self {
            SampleFormat::U8 => 1,
            SampleFormat::S16LE => 2,
            SampleFormat::S24LE => 3,
            SampleFormat::S32LE => 4,
            SampleFormat::F32LE => 4,
            SampleFormat::F64LE => 8,
        }
    }
}

/// Audio channel layout
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChannelLayout {
    Mono,
    Stereo,
    Quad,
    Surround40,
    Surround51,
    Surround71,
    Custom(u32),
}

impl Default for ChannelLayout {
    fn default() -> Self {
        ChannelLayout::Stereo
    }
}

/// Audio stream format
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u32,
    pub channel_layout: ChannelLayout,
    pub format: SampleFormat,
    pub buffer_size: usize,
    pub period_size: usize,
}

impl Default for AudioFormat {
    fn default() -> Self {
        Self {
            sample_rate: 48000,
            channels: 2,
            channel_layout: ChannelLayout::Stereo,
            format: SampleFormat::F32LE,
            buffer_size: 4096,
            period_size: 1024,
        }
    }
}

impl AudioFormat {
    /// Frame size in bytes: `channels * bytes_per_sample`.
    pub fn frame_size(&self) -> usize {
        self.channels as usize * self.format.bytes_per_sample()
    }

    /// Buffer duration in seconds for the configured `period_size`.
    pub fn period_duration_secs(&self) -> f64 {
        self.period_size as f64 / self.sample_rate as f64
    }

    /// Validate the format: non-zero sample rate, channels and period size,
    /// and a supported sample format.
    pub fn validate(&self) -> Result<(), AudioBridgeError> {
        if self.sample_rate == 0 {
            return Err(AudioBridgeError::FormatNotSupported(
                "sample rate must be non-zero".to_string(),
            ));
        }
        if self.channels == 0 {
            return Err(AudioBridgeError::FormatNotSupported(
                "channel count must be non-zero".to_string(),
            ));
        }
        if self.period_size == 0 {
            return Err(AudioBridgeError::FormatNotSupported(
                "period size must be non-zero".to_string(),
            ));
        }
        match self.format {
            SampleFormat::U8
            | SampleFormat::S16LE
            | SampleFormat::S24LE
            | SampleFormat::S32LE
            | SampleFormat::F32LE
            | SampleFormat::F64LE => Ok(()),
        }
    }
}

/// Audio device info
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub description: String,
    pub device_type: DeviceType,
    pub direction: DeviceDirection,
    pub formats: Vec<AudioFormat>,
    pub default_format: Option<AudioFormat>,
    pub properties: HashMap<String, String>,
}

/// Device type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceType {
    Source, // Input (microphone)
    Sink,   // Output (speaker/headphones)
    Duplex, // Both
}

/// Stream direction
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceDirection {
    Input,
    Output,
    Duplex,
}

/// Shared state for an audio stream, owned jointly by the backend and the
/// [`AudioStream`] handle returned to callers.
///
/// Stream lifecycle states:
/// - `running=false, paused=false`: Created / Stopped
/// - `running=true, paused=false`: Running
/// - `running=true, paused=true`: Paused
/// - `running=false, paused=true`: INVALID (must never occur)
///
/// Volume is stored as a fixed-point value: 0 to 1000 representing 0.0 to 1.0.
#[derive(Debug)]
pub struct StreamEntryState {
    pub format: AudioFormat,
    pub direction: DeviceDirection,
    pub device_id: String,
    pub running: AtomicBool,
    pub paused: AtomicBool,
    /// Volume gain as fixed-point: 0 to 1000 representing 0.0 to 1.0.
    /// Applied when writing PCM data to the output device.
    pub volume: AtomicU64,
    /// When muted, silence is written instead of the actual PCM data.
    pub muted: AtomicBool,
    pub bytes_processed: AtomicU64,
    pub underruns: AtomicU64,
    pub overruns: AtomicU64,
    pub start_time: Mutex<Option<Instant>>,
    /// Pending PCM bytes waiting to be consumed by PipeWire (playback) or
    /// produced by PipeWire (capture).
    pub pending: Mutex<Vec<u8>>,
}

impl StreamEntryState {
    fn new(format: AudioFormat, direction: DeviceDirection, device_id: String) -> Self {
        Self {
            format,
            direction,
            device_id,
            running: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            volume: AtomicU64::new(1000), // 1.0 = full volume
            muted: AtomicBool::new(false),
            bytes_processed: AtomicU64::new(0),
            underruns: AtomicU64::new(0),
            overruns: AtomicU64::new(0),
            start_time: Mutex::new(None),
            pending: Mutex::new(Vec::new()),
        }
    }

    /// Transition from Stopped → Running. Fails if already running.
    pub fn start(&self) -> AudioBridgeResult<()> {
        if self.running.swap(true, Ordering::Relaxed) {
            return Err(AudioBridgeError::StreamError(
                "Stream already running".to_string(),
            ));
        }
        self.paused.store(false, Ordering::Relaxed);
        *self.start_time.lock().unwrap() = Some(Instant::now());
        Ok(())
    }

    /// Transition from Running → Paused. Fails if not running or already paused.
    pub fn pause(&self) -> AudioBridgeResult<()> {
        if !self.running.load(Ordering::Relaxed) {
            return Err(AudioBridgeError::StreamError(
                "Stream not running".to_string(),
            ));
        }
        if self.paused.swap(true, Ordering::Relaxed) {
            return Err(AudioBridgeError::StreamError(
                "Stream already paused".to_string(),
            ));
        }
        Ok(())
    }

    /// Transition from Paused → Running. Fails if not running or not paused.
    pub fn resume(&self) -> AudioBridgeResult<()> {
        if !self.running.load(Ordering::Relaxed) {
            return Err(AudioBridgeError::StreamError(
                "Stream not running".to_string(),
            ));
        }
        if !self.paused.swap(false, Ordering::Relaxed) {
            return Err(AudioBridgeError::StreamError(
                "Stream not paused".to_string(),
            ));
        }
        Ok(())
    }

    /// Transition from Running/Paused → Stopped. Fails if not running.
    pub fn stop(&self) -> AudioBridgeResult<()> {
        if !self.running.swap(false, Ordering::Relaxed) {
            return Err(AudioBridgeError::StreamError(
                "Stream not running".to_string(),
            ));
        }
        self.paused.store(false, Ordering::Relaxed);
        Ok(())
    }

    /// Returns `true` when the stream is running and not paused.
    pub fn is_active(&self) -> bool {
        self.running.load(Ordering::Relaxed) && !self.paused.load(Ordering::Relaxed)
    }

    /// Set volume gain. Clamped to [0.0, 1.0].
    pub fn set_volume(&self, volume: f32) -> AudioBridgeResult<()> {
        let v = volume.clamp(0.0, 1.0) * 1000.0;
        self.volume.store(v as u64, Ordering::Relaxed);
        Ok(())
    }

    /// Get current volume gain in [0.0, 1.0].
    pub fn get_volume(&self) -> f32 {
        self.volume.load(Ordering::Relaxed) as f32 / 1000.0
    }

    /// Set mute state. When muted, silence is written instead of PCM data.
    pub fn set_mute(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
    }

    /// Returns `true` when the stream is muted.
    pub fn is_muted(&self) -> bool {
        self.muted.load(Ordering::Relaxed)
    }

    pub fn get_stats(&self) -> StreamStats {
        let duration = self
            .start_time
            .lock()
            .unwrap()
            .map(|t| t.elapsed())
            .unwrap_or_default();
        StreamStats {
            bytes_processed: self.bytes_processed.load(Ordering::Relaxed),
            duration,
            buffer_usage: 0.0,
            underruns: self.underruns.load(Ordering::Relaxed),
            overruns: self.overruns.load(Ordering::Relaxed),
        }
    }
}

/// Audio stream handle returned by [`AudioBackend::open_stream`].
///
/// The stream is owned by the backend; this handle shares [`StreamEntryState`]
/// so that running state, bytes processed and statistics are observed without
/// simulating a local audio buffer (no fake playback). Actual sample I/O is
/// performed through [`AudioBackend::write_stream`] /
/// [`AudioBackend::read_stream`].
#[derive(Debug, Clone)]
pub struct AudioStream {
    pub id: Uuid,
    pub state: Arc<StreamEntryState>,
}

impl AudioStream {
    pub fn new(
        id: Uuid,
        format: AudioFormat,
        direction: DeviceDirection,
        device_id: String,
    ) -> Self {
        Self {
            id,
            state: Arc::new(StreamEntryState::new(format, direction, device_id)),
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn format(&self) -> AudioFormat {
        self.state.format.clone()
    }

    pub fn direction(&self) -> DeviceDirection {
        self.state.direction
    }

    pub fn device_id(&self) -> &str {
        &self.state.device_id
    }

    pub fn is_running(&self) -> bool {
        self.state.running.load(Ordering::Relaxed)
    }

    /// Returns `true` when the stream is running and paused.
    pub fn is_paused(&self) -> bool {
        self.state.running.load(Ordering::Relaxed) && self.state.paused.load(Ordering::Relaxed)
    }

    /// Returns `true` when the stream is running and not paused (actively processing).
    pub fn is_active(&self) -> bool {
        self.state.is_active()
    }

    pub fn bytes_processed(&self) -> u64 {
        self.state.bytes_processed.load(Ordering::Relaxed)
    }

    pub fn start(&self) -> AudioBridgeResult<()> {
        if self.state.running.swap(true, Ordering::Relaxed) {
            return Err(AudioBridgeError::StreamError(
                "Stream already running".to_string(),
            ));
        }
        self.state.paused.store(false, Ordering::Relaxed);
        *self.state.start_time.lock().unwrap() = Some(Instant::now());
        Ok(())
    }

    pub fn stop(&self) -> AudioBridgeResult<()> {
        if !self.state.running.swap(false, Ordering::Relaxed) {
            return Err(AudioBridgeError::StreamError(
                "Stream not running".to_string(),
            ));
        }
        self.state.paused.store(false, Ordering::Relaxed);
        Ok(())
    }

    /// Transition from Running → Paused. Fails if not running or already paused.
    pub fn pause(&self) -> AudioBridgeResult<()> {
        self.state.pause()
    }

    /// Transition from Paused → Running. Fails if not running or not paused.
    pub fn resume(&self) -> AudioBridgeResult<()> {
        self.state.resume()
    }

    /// Set volume gain on this stream. Clamped to [0.0, 1.0].
    pub fn set_volume(&self, volume: f32) -> AudioBridgeResult<()> {
        self.state.set_volume(volume)
    }

    /// Get current volume gain in [0.0, 1.0].
    pub fn get_volume(&self) -> f32 {
        self.state.get_volume()
    }

    /// Set mute state on this stream.
    pub fn set_mute(&self, muted: bool) {
        self.state.set_mute(muted)
    }

    /// Returns `true` when the stream is muted.
    pub fn is_muted(&self) -> bool {
        self.state.is_muted()
    }

    pub fn get_stats(&self) -> StreamStats {
        let duration = self
            .state
            .start_time
            .lock()
            .unwrap()
            .map(|t| t.elapsed())
            .unwrap_or_default();
        StreamStats {
            bytes_processed: self.state.bytes_processed.load(Ordering::Relaxed),
            duration,
            buffer_usage: 0.0,
            underruns: self.state.underruns.load(Ordering::Relaxed),
            overruns: self.state.overruns.load(Ordering::Relaxed),
        }
    }
}

/// Stream statistics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamStats {
    pub bytes_processed: u64,
    pub duration: Duration,
    pub buffer_usage: f32,
    pub underruns: u64,
    pub overruns: u64,
}

/// Audio backend trait
#[async_trait::async_trait]
pub trait AudioBackend: Send + Sync {
    async fn enumerate_devices(&self) -> AudioBridgeResult<Vec<AudioDevice>>;
    async fn open_stream(
        &self,
        format: AudioFormat,
        direction: DeviceDirection,
        device_id: Option<String>,
    ) -> AudioBridgeResult<AudioStream>;
    async fn get_default_device(
        &self,
        direction: DeviceDirection,
    ) -> AudioBridgeResult<AudioDevice>;
    async fn set_default_device(
        &self,
        device_id: &str,
        direction: DeviceDirection,
    ) -> AudioBridgeResult<()>;
    fn name(&self) -> &'static str;

    /// Write raw PCM frames to an open stream. Default: not supported.
    async fn write_stream(&self, _stream_id: Uuid, _data: &[u8]) -> AudioBridgeResult<usize> {
        Err(AudioBridgeError::StreamError(
            "write_stream not supported by this backend".to_string(),
        ))
    }

    /// Read raw PCM frames from an open stream. Default: not supported.
    async fn read_stream(&self, _stream_id: Uuid, _buffer: &mut [u8]) -> AudioBridgeResult<usize> {
        Err(AudioBridgeError::StreamError(
            "read_stream not supported by this backend".to_string(),
        ))
    }

    /// Return statistics for an open stream. Default: not supported.
    async fn stream_stats(&self, _stream_id: Uuid) -> AudioBridgeResult<StreamStats> {
        Err(AudioBridgeError::StreamError(
            "stream_stats not supported by this backend".to_string(),
        ))
    }

    /// Mark an open stream as running. Default: not supported.
    async fn start_stream(&self, _stream_id: Uuid) -> AudioBridgeResult<()> {
        Err(AudioBridgeError::StreamError(
            "start_stream not supported by this backend".to_string(),
        ))
    }

    /// Mark an open stream as stopped. Default: not supported.
    async fn stop_stream(&self, _stream_id: Uuid) -> AudioBridgeResult<()> {
        Err(AudioBridgeError::StreamError(
            "stop_stream not supported by this backend".to_string(),
        ))
    }

    /// Pause an open stream without destroying resources. Default: not supported.
    async fn pause_stream(&self, _stream_id: Uuid) -> AudioBridgeResult<()> {
        Err(AudioBridgeError::StreamError(
            "pause_stream not supported by this backend".to_string(),
        ))
    }

    /// Resume a paused open stream. Default: not supported.
    async fn resume_stream(&self, _stream_id: Uuid) -> AudioBridgeResult<()> {
        Err(AudioBridgeError::StreamError(
            "resume_stream not supported by this backend".to_string(),
        ))
    }

    /// Set volume gain on an open stream. Clamped to [0.0, 1.0]. Default: not supported.
    async fn set_stream_volume(&self, _stream_id: Uuid, _volume: f32) -> AudioBridgeResult<()> {
        Err(AudioBridgeError::StreamError(
            "set_stream_volume not supported by this backend".to_string(),
        ))
    }

    /// Set mute state on an open stream. Default: not supported.
    async fn set_stream_mute(&self, _stream_id: Uuid, _muted: bool) -> AudioBridgeResult<()> {
        Err(AudioBridgeError::StreamError(
            "set_stream_mute not supported by this backend".to_string(),
        ))
    }

    /// Get current volume gain in [0.0, 1.0]. Default: not supported.
    async fn get_stream_volume(&self, _stream_id: Uuid) -> AudioBridgeResult<f32> {
        Err(AudioBridgeError::StreamError(
            "get_stream_volume not supported by this backend".to_string(),
        ))
    }

    /// Returns `true` when the stream is muted. Default: not supported.
    async fn is_stream_muted(&self, _stream_id: Uuid) -> AudioBridgeResult<bool> {
        Err(AudioBridgeError::StreamError(
            "is_stream_muted not supported by this backend".to_string(),
        ))
    }
}

/// PipeWire backend

/// PulseAudio backend

/// Android audio integration

/// Audio stream types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AudioStreamType {
    VoiceCall = 0,
    System = 1,
    Ring = 2,
    Music = 3,
    Alarm = 4,
    Notification = 5,
    BluetoothSCO = 6,
    SystemEnforced = 7,
    DTMF = 8,
    TTS = 9,
    Accessibility = 10,
}

impl Default for AudioStreamType {
    fn default() -> Self {
        AudioStreamType::Music
    }
}

/// Audio focus gain types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioFocusGain {
    Gain = 1,
    GainTransient = 2,
    GainTransientMayDuck = 3,
    GainTransientExclusive = 4,
}

/// Audio focus result
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioFocusResult {
    Granted = 1,
    Failed = -1,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_format_bytes_per_sample() {
        assert_eq!(SampleFormat::U8.bytes_per_sample(), 1);
        assert_eq!(SampleFormat::S16LE.bytes_per_sample(), 2);
        assert_eq!(SampleFormat::S24LE.bytes_per_sample(), 3);
        assert_eq!(SampleFormat::S32LE.bytes_per_sample(), 4);
        assert_eq!(SampleFormat::F32LE.bytes_per_sample(), 4);
        assert_eq!(SampleFormat::F64LE.bytes_per_sample(), 8);
    }

    #[test]
    fn audio_format_frame_size() {
        let fmt = AudioFormat {
            sample_rate: 48000,
            channels: 2,
            channel_layout: ChannelLayout::Stereo,
            format: SampleFormat::F32LE,
            buffer_size: 4096,
            period_size: 1024,
        };
        assert_eq!(fmt.frame_size(), 2 * 4); // 2 channels * 4 bytes

        let mono_s16 = AudioFormat {
            channels: 1,
            format: SampleFormat::S16LE,
            ..fmt
        };
        assert_eq!(mono_s16.frame_size(), 1 * 2);

        let quad_f32 = AudioFormat {
            channels: 4,
            format: SampleFormat::F32LE,
            ..fmt
        };
        assert_eq!(quad_f32.frame_size(), 4 * 4);
    }

    #[test]
    fn audio_format_period_duration_secs() {
        let fmt = AudioFormat::default();
        // 1024 frames / 48000 Hz
        assert!((fmt.period_duration_secs() - (1024.0 / 48000.0)).abs() < 1e-9);
    }

    #[test]
    fn audio_format_validate() {
        let valid = AudioFormat::default();
        assert!(valid.validate().is_ok());

        let mut invalid = AudioFormat::default();
        invalid.sample_rate = 0;
        assert!(matches!(
            invalid.validate().unwrap_err(),
            AudioBridgeError::FormatNotSupported(_)
        ));

        let mut invalid = AudioFormat::default();
        invalid.channels = 0;
        assert!(invalid.validate().is_err());

        let mut invalid = AudioFormat::default();
        invalid.period_size = 0;
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn audio_stream_lifecycle() {
        let fmt = AudioFormat::default();
        let stream = AudioStream::new(
            Uuid::new_v4(),
            fmt,
            DeviceDirection::Output,
            "dev".to_string(),
        );

        assert!(!stream.is_running());
        assert!(!stream.is_paused());
        assert!(!stream.is_active());
        assert_eq!(stream.bytes_processed(), 0);

        stream.start().unwrap();
        assert!(stream.is_running());
        assert!(!stream.is_paused());
        assert!(stream.is_active());

        // Double start is an error.
        assert!(stream.start().is_err());

        // Pause a running stream.
        stream.pause().unwrap();
        assert!(stream.is_running());
        assert!(stream.is_paused());
        assert!(!stream.is_active());

        // Pause again is an error.
        assert!(stream.pause().is_err());

        // Resume from paused.
        stream.resume().unwrap();
        assert!(stream.is_running());
        assert!(!stream.is_paused());
        assert!(stream.is_active());

        // Resume again is an error.
        assert!(stream.resume().is_err());

        // Stop a paused stream.
        stream.pause().unwrap();
        stream.stop().unwrap();
        assert!(!stream.is_running());
        assert!(!stream.is_paused());
        assert!(!stream.is_active());

        // Stop when not running is an error.
        assert!(stream.stop().is_err());

        // Pause when not running is an error.
        assert!(stream.pause().is_err());

        // Resume when not running is an error.
        assert!(stream.resume().is_err());

        let stats = stream.get_stats();
        assert_eq!(stats.bytes_processed, 0);
        assert_eq!(stats.underruns, 0);
        assert_eq!(stats.overruns, 0);
    }

    #[test]
    fn audio_stream_pause_resume_transitions() {
        let fmt = AudioFormat::default();
        let stream = AudioStream::new(
            Uuid::new_v4(),
            fmt,
            DeviceDirection::Output,
            "dev".to_string(),
        );

        // Pause without start is an error.
        assert!(stream.pause().is_err());

        // Resume without start is an error.
        assert!(stream.resume().is_err());

        stream.start().unwrap();

        // Full pause/resume cycle.
        stream.pause().unwrap();
        assert!(stream.is_paused());
        stream.resume().unwrap();
        assert!(!stream.is_paused());

        // Multiple pause/resume cycles.
        for _ in 0..3 {
            stream.pause().unwrap();
            assert!(stream.is_paused());
            stream.resume().unwrap();
            assert!(!stream.is_paused());
        }

        // Stop from paused.
        stream.pause().unwrap();
        stream.stop().unwrap();
        assert!(!stream.is_running());
        assert!(!stream.is_paused());

        // Can start again after stop.
        stream.start().unwrap();
        assert!(stream.is_running());
        assert!(!stream.is_paused());
        stream.stop().unwrap();
    }

    #[test]
    fn audio_stream_volume_mute() {
        let fmt = AudioFormat::default();
        let stream = AudioStream::new(
            Uuid::new_v4(),
            fmt,
            DeviceDirection::Output,
            "dev".to_string(),
        );

        // Default volume is 1.0.
        assert!((stream.get_volume() - 1.0).abs() < 1e-6);
        assert!(!stream.is_muted());

        // Set volume to 0.5.
        stream.set_volume(0.5).unwrap();
        assert!((stream.get_volume() - 0.5).abs() < 1e-6);

        // Volume is clamped to [0.0, 1.0].
        stream.set_volume(-0.5).unwrap();
        assert!((stream.get_volume() - 0.0).abs() < 1e-6);

        stream.set_volume(2.0).unwrap();
        assert!((stream.get_volume() - 1.0).abs() < 1e-6);

        // Mute.
        stream.set_mute(true);
        assert!(stream.is_muted());

        // Unmute.
        stream.set_mute(false);
        assert!(!stream.is_muted());
    }

    #[test]
    fn audio_bridge_error_display() {
        let e = AudioBridgeError::PipeWireUnavailable("no daemon".to_string());
        assert!(e.to_string().contains("PipeWire"));
        let e = AudioBridgeError::DeviceNotFound("dev-x".to_string());
        assert!(e.to_string().contains("dev-x"));
        let e = AudioBridgeError::FormatNotSupported("rate".to_string());
        assert!(e.to_string().contains("rate"));
        let e = AudioBridgeError::FormatNegotiationFailed("params".to_string());
        assert!(e.to_string().contains("params"));
        let e = AudioBridgeError::StreamError("not running".to_string());
        assert!(e.to_string().contains("not running"));
    }
}
