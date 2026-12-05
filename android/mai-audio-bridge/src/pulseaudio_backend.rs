//! PulseAudio backend for MAI Audio Bridge
//!
//! PulseAudio is not the primary MAI audio backend (PipeWire is). This
//! backend is a documented, non-functional stub: it does not open a real
//! PulseAudio connection and does not simulate audio playback. It exists so
//! the `AudioBackend` trait can be implemented for PulseAudio without
//! introducing fake behaviour or infinite recursion.

use crate::{
    AudioBackend, AudioBridgeError, AudioBridgeResult, AudioDevice, AudioFormat, AudioStream,
    DeviceDirection, DeviceType, StreamStats,
};
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::RwLock;
use uuid::Uuid;

/// PulseAudio backend for audio
pub struct PulseAudioBackend {
    devices: Arc<RwLock<HashMap<String, AudioDevice>>>,
    streams: Arc<RwLock<HashMap<Uuid, AudioStream>>>,
}

impl PulseAudioBackend {
    /// Create a new PulseAudio backend.
    ///
    /// No connection to PulseAudio is established here; establishing a real
    /// PulseAudio connection is deferred future work.
    pub async fn new() -> AudioBridgeResult<Self> {
        Ok(Self {
            devices: Arc::new(RwLock::new(HashMap::new())),
            streams: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    /// Create a local (non-PulseAudio) stream record without recursing.
    fn create_stream_local(
        &self,
        format: AudioFormat,
        direction: DeviceDirection,
        device_id: Option<String>,
    ) -> AudioBridgeResult<AudioStream> {
        let stream_id = Uuid::new_v4();
        let stream = AudioStream::new(stream_id, format, direction, device_id.unwrap_or_default());
        self.streams
            .write()
            .unwrap()
            .insert(stream_id, stream.clone());
        Ok(stream)
    }
}

#[async_trait]
impl AudioBackend for PulseAudioBackend {
    async fn enumerate_devices(&self) -> AudioBridgeResult<Vec<AudioDevice>> {
        // No real PulseAudio introspection; returns empty rather than fabricating
        // devices.
        Ok(Vec::new())
    }

    async fn open_stream(
        &self,
        format: AudioFormat,
        direction: DeviceDirection,
        device_id: Option<String>,
    ) -> AudioBridgeResult<AudioStream> {
        self.create_stream_local(format, direction, device_id)
    }

    async fn get_default_device(
        &self,
        direction: DeviceDirection,
    ) -> AudioBridgeResult<AudioDevice> {
        Ok(AudioDevice {
            id: "default".to_string(),
            name: "Default PulseAudio Device".to_string(),
            description: "Default PulseAudio device (stub)".to_string(),
            device_type: DeviceType::Duplex,
            direction,
            formats: vec![AudioFormat::default()],
            default_format: Some(AudioFormat::default()),
            properties: HashMap::new(),
        })
    }

    async fn set_default_device(
        &self,
        _device_id: &str,
        _direction: DeviceDirection,
    ) -> AudioBridgeResult<()> {
        Ok(())
    }

    fn name(&self) -> &'static str {
        "PulseAudio"
    }

    async fn write_stream(&self, _stream_id: Uuid, _data: &[u8]) -> AudioBridgeResult<usize> {
        Err(AudioBridgeError::StreamError(
            "PulseAudio backend does not support write_stream".to_string(),
        ))
    }

    async fn read_stream(&self, _stream_id: Uuid, _buffer: &mut [u8]) -> AudioBridgeResult<usize> {
        Err(AudioBridgeError::StreamError(
            "PulseAudio backend does not support read_stream".to_string(),
        ))
    }

    async fn stream_stats(&self, _stream_id: Uuid) -> AudioBridgeResult<StreamStats> {
        Err(AudioBridgeError::StreamError(
            "PulseAudio backend does not support stream_stats".to_string(),
        ))
    }

    async fn start_stream(&self, _stream_id: Uuid) -> AudioBridgeResult<()> {
        Err(AudioBridgeError::StreamError(
            "PulseAudio backend does not support start_stream".to_string(),
        ))
    }

    async fn stop_stream(&self, _stream_id: Uuid) -> AudioBridgeResult<()> {
        Err(AudioBridgeError::StreamError(
            "PulseAudio backend does not support stop_stream".to_string(),
        ))
    }

    async fn pause_stream(&self, _stream_id: Uuid) -> AudioBridgeResult<()> {
        Err(AudioBridgeError::StreamError(
            "PulseAudio backend does not support pause_stream".to_string(),
        ))
    }

    async fn resume_stream(&self, _stream_id: Uuid) -> AudioBridgeResult<()> {
        Err(AudioBridgeError::StreamError(
            "PulseAudio backend does not support resume_stream".to_string(),
        ))
    }

    async fn set_stream_volume(&self, _stream_id: Uuid, _volume: f32) -> AudioBridgeResult<()> {
        Err(AudioBridgeError::StreamError(
            "PulseAudio backend does not support set_stream_volume".to_string(),
        ))
    }

    async fn set_stream_mute(&self, _stream_id: Uuid, _muted: bool) -> AudioBridgeResult<()> {
        Err(AudioBridgeError::StreamError(
            "PulseAudio backend does not support set_stream_mute".to_string(),
        ))
    }

    async fn get_stream_volume(&self, _stream_id: Uuid) -> AudioBridgeResult<f32> {
        Err(AudioBridgeError::StreamError(
            "PulseAudio backend does not support get_stream_volume".to_string(),
        ))
    }

    async fn is_stream_muted(&self, _stream_id: Uuid) -> AudioBridgeResult<bool> {
        Err(AudioBridgeError::StreamError(
            "PulseAudio backend does not support is_stream_muted".to_string(),
        ))
    }
}
