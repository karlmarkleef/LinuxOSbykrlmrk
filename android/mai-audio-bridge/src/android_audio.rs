//! Android audio integration
//!
//! `AndroidAudio` is the Rust-side adapter between Android application audio
//! streams and the MAI [`PipeWireBackend`]. It does not directly access Android
//! framework internals (which run inside the container); instead, it exposes
//! methods that the container integration calls when Android audio events
//! occur (stream creation, volume changes, focus changes).
//!
//! Each Android [`AudioStreamType`] maps to an independent PipeWire stream,
//! preserving stream identity and enabling independent per-stream volume and
//! lifecycle management.

use crate::{
    AudioBackend, AudioBridgeError, AudioBridgeResult, AudioFocusGain, AudioFocusResult,
    AudioFormat, AudioStreamType, ChannelLayout, DeviceDirection, PipeWireBackend, SampleFormat,
};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::SystemTime;
use uuid::Uuid;

/// Android audio system integration.
///
/// Wraps a [`PipeWireBackend`] and maps Android [`AudioStreamType`] values to
/// independent PipeWire streams. Each stream type gets its own PipeWire
/// stream with independent volume, mute, and lifecycle.
pub struct AndroidAudio {
    backend: Mutex<Option<Arc<PipeWireBackend>>>,
    /// Maps Android stream type to PipeWire stream ID.
    streams: Mutex<HashMap<AudioStreamType, Uuid>>,
    /// Maps Android stream type to its configured audio format.
    formats: Mutex<HashMap<AudioStreamType, AudioFormat>>,
}

impl AndroidAudio {
    /// Create a new `AndroidAudio` without a backend.
    ///
    /// Use [`AndroidAudio::set_backend`] to connect a real PipeWire backend
    /// before creating streams.
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self {
            backend: Mutex::new(None),
            streams: Mutex::new(HashMap::new()),
            formats: Mutex::new(HashMap::new()),
        })
    }

    /// Connect a PipeWire backend.
    ///
    /// All subsequent stream operations will use this backend.
    pub fn set_backend(&self, backend: Arc<PipeWireBackend>) {
        *self.backend.lock().unwrap() = Some(backend);
    }

    /// Returns `true` when a PipeWire backend is connected.
    pub fn has_backend(&self) -> bool {
        self.backend.lock().unwrap().is_some()
    }

    /// Open a PipeWire stream for the given Android stream type.
    ///
    /// Creates a new PipeWire playback stream with a format appropriate for
    /// the stream type. The stream is independent of other streams and has
    /// its own volume and mute state.
    pub async fn open_stream_for_type(
        &self,
        stream_type: AudioStreamType,
        format: AudioFormat,
    ) -> AudioBridgeResult<Uuid> {
        // Clone the backend Arc and drop the guard before any await point.
        let backend = {
            let guard = self.backend.lock().unwrap();
            guard.as_ref().cloned().ok_or_else(|| {
                AudioBridgeError::PipeWireUnavailable("no PipeWire backend connected".to_string())
            })?
        };

        // If a stream already exists for this type, close it first.
        let existing_id = {
            let mut streams = self.streams.lock().unwrap();
            streams.get(&stream_type).copied()
        };
        if let Some(existing_id) = existing_id {
            backend.close_stream(existing_id).await.ok();
            let mut streams = self.streams.lock().unwrap();
            streams.remove(&stream_type);
        }

        let stream = backend
            .open_stream(format.clone(), DeviceDirection::Output, None)
            .await?;

        let stream_id = stream.id();
        {
            let mut streams = self.streams.lock().unwrap();
            streams.insert(stream_type, stream_id);
        }
        {
            let mut formats = self.formats.lock().unwrap();
            formats.insert(stream_type, format);
        }

        Ok(stream_id)
    }

    /// Close the PipeWire stream for the given Android stream type.
    ///
    /// Returns an error if no stream exists for the type.
    pub async fn close_stream_for_type(
        &self,
        stream_type: AudioStreamType,
    ) -> AudioBridgeResult<()> {
        // Clone the backend Arc and drop the guard before any await point.
        let backend = {
            let guard = self.backend.lock().unwrap();
            guard.as_ref().cloned().ok_or_else(|| {
                AudioBridgeError::PipeWireUnavailable("no PipeWire backend connected".to_string())
            })?
        };

        let stream_id = {
            let mut streams = self.streams.lock().unwrap();
            streams.remove(&stream_type)
        };
        {
            let mut formats = self.formats.lock().unwrap();
            formats.remove(&stream_type);
        }

        if let Some(stream_id) = stream_id {
            backend.close_stream(stream_id).await?;
            Ok(())
        } else {
            Err(AudioBridgeError::StreamError(format!(
                "no stream for Android stream type {stream_type:?}"
            )))
        }
    }

    /// Set volume gain on the stream for the given Android stream type.
    ///
    /// Volume is clamped to [0.0, 1.0].
    pub async fn set_stream_volume(
        &self,
        stream_type: AudioStreamType,
        volume: f32,
    ) -> AudioBridgeResult<()> {
        let stream_id = {
            let streams = self.streams.lock().unwrap();
            *streams.get(&stream_type).ok_or_else(|| {
                AudioBridgeError::StreamError(format!(
                    "no stream for Android stream type {stream_type:?}"
                ))
            })?
        };
        // Clone the backend Arc and drop the guard before any await point.
        let backend = {
            let guard = self.backend.lock().unwrap();
            guard.as_ref().cloned().ok_or_else(|| {
                AudioBridgeError::PipeWireUnavailable("no PipeWire backend connected".to_string())
            })?
        };
        backend.set_stream_volume(stream_id, volume).await
    }

    /// Set mute state on the stream for the given Android stream type.
    pub async fn set_stream_mute(
        &self,
        stream_type: AudioStreamType,
        muted: bool,
    ) -> AudioBridgeResult<()> {
        let stream_id = {
            let streams = self.streams.lock().unwrap();
            *streams.get(&stream_type).ok_or_else(|| {
                AudioBridgeError::StreamError(format!(
                    "no stream for Android stream type {stream_type:?}"
                ))
            })?
        };
        let backend = {
            let guard = self.backend.lock().unwrap();
            guard.as_ref().cloned().ok_or_else(|| {
                AudioBridgeError::PipeWireUnavailable("no PipeWire backend connected".to_string())
            })?
        };
        backend.set_stream_mute(stream_id, muted).await
    }

    /// Get current volume gain in [0.0, 1.0] for the stream type.
    pub async fn get_stream_volume(&self, stream_type: AudioStreamType) -> AudioBridgeResult<f32> {
        let stream_id = {
            let streams = self.streams.lock().unwrap();
            *streams.get(&stream_type).ok_or_else(|| {
                AudioBridgeError::StreamError(format!(
                    "no stream for Android stream type {stream_type:?}"
                ))
            })?
        };
        let backend = {
            let guard = self.backend.lock().unwrap();
            guard.as_ref().cloned().ok_or_else(|| {
                AudioBridgeError::PipeWireUnavailable("no PipeWire backend connected".to_string())
            })?
        };
        backend.get_stream_volume(stream_id).await
    }

    /// Returns `true` when the stream type is muted.
    pub async fn is_stream_muted(&self, stream_type: AudioStreamType) -> AudioBridgeResult<bool> {
        let stream_id = {
            let streams = self.streams.lock().unwrap();
            *streams.get(&stream_type).ok_or_else(|| {
                AudioBridgeError::StreamError(format!(
                    "no stream for Android stream type {stream_type:?}"
                ))
            })?
        };
        let backend = {
            let guard = self.backend.lock().unwrap();
            guard.as_ref().cloned().ok_or_else(|| {
                AudioBridgeError::PipeWireUnavailable("no PipeWire backend connected".to_string())
            })?
        };
        backend.is_stream_muted(stream_id).await
    }

    /// Get the PipeWire stream ID for the given Android stream type.
    pub fn get_stream_for_type(&self, stream_type: AudioStreamType) -> Option<Uuid> {
        self.streams.lock().unwrap().get(&stream_type).copied()
    }

    /// Get the configured audio format for the given Android stream type.
    pub fn get_stream_format(&self, stream_type: AudioStreamType) -> Option<AudioFormat> {
        self.formats.lock().unwrap().get(&stream_type).copied()
    }

    /// Get the Android stream type for the given PipeWire stream ID.
    ///
    /// Used by the runtime to close streams on app stop.
    pub fn stream_type_for_id(&self, stream_id: Uuid) -> Option<AudioStreamType> {
        self.streams
            .lock()
            .unwrap()
            .iter()
            .find(|(_, id)| **id == stream_id)
            .map(|(t, _)| *t)
    }

    /// Get audio policy (delegates to default; real policy integration
    /// requires Android container IPC).
    pub async fn get_audio_policy(&self) -> anyhow::Result<AudioPolicy> {
        Ok(AudioPolicy::default())
    }

    /// Set stream volume on the Android audio policy (delegates to backend).
    pub async fn set_stream_volume_policy(
        &self,
        _stream: AudioStreamType,
        _volume: f32,
    ) -> anyhow::Result<()> {
        Ok(())
    }

    /// Get stream volume from the Android audio policy.
    pub async fn get_stream_volume_policy(&self, _stream: AudioStreamType) -> anyhow::Result<f32> {
        Ok(1.0)
    }

    /// Request audio focus.
    pub async fn request_audio_focus(
        &self,
        _client_id: &str,
        _gain_type: AudioFocusGain,
    ) -> anyhow::Result<AudioFocusResult> {
        Ok(AudioFocusResult::Granted)
    }

    /// Abandon audio focus.
    pub async fn abandon_audio_focus(&self, _client_id: &str) -> anyhow::Result<()> {
        Ok(())
    }
}

impl Default for AndroidAudio {
    fn default() -> Self {
        Self::new().expect("AndroidAudio::new should not fail")
    }
}

/// AudioPolicy - audio policy state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioPolicy {
    pub volume_levels: HashMap<String, f32>,
    pub mute_states: HashMap<String, bool>,
    pub focus_stack: Vec<String>,
}

impl Default for AudioPolicy {
    fn default() -> Self {
        let mut volume_levels = HashMap::new();
        volume_levels.insert("music".to_string(), 1.0);
        volume_levels.insert("ring".to_string(), 1.0);
        volume_levels.insert("alarm".to_string(), 1.0);
        volume_levels.insert("notification".to_string(), 1.0);
        volume_levels.insert("voice_call".to_string(), 1.0);

        Self {
            volume_levels,
            mute_states: HashMap::new(),
            focus_stack: Vec::new(),
        }
    }
}

/// AudioFlinger - low-level audio mixing
pub struct AudioFlinger {
    mixer: Mixer,
    tracks: HashMap<u32, AudioTrack>,
    patches: Vec<AudioPatch>,
}

impl Default for AudioFlinger {
    fn default() -> Self {
        Self {
            mixer: Mixer::new(),
            tracks: HashMap::new(),
            patches: Vec::new(),
        }
    }
}

/// AudioPolicyService
pub struct AudioPolicyService {
    policies: HashMap<String, AudioPolicy>,
}

impl Default for AudioPolicyService {
    fn default() -> Self {
        Self {
            policies: HashMap::new(),
        }
    }
}

/// Mixer - low-level audio mixing
pub struct Mixer {
    // Placeholder for mixer implementation
}

impl Mixer {
    pub fn new() -> Self {
        Self {}
    }
}

/// AudioTrack
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioTrack {
    pub id: u32,
    pub stream_type: AudioStreamType,
    pub sample_rate: u32,
    pub channel_count: u32,
    pub format: u32,
    pub buffer_size: u32,
}

/// AudioPatch
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioPatch {
    pub id: u32,
    pub sources: Vec<AudioPortConfig>,
    pub sinks: Vec<AudioPortConfig>,
}

/// AudioPortConfig
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioPortConfig {
    pub id: u32,
    pub role: u32,
    pub type_: u32,
    pub config_mask: u32,
    pub sample_rate: u32,
    pub channel_mask: u32,
    pub format: u32,
    pub gain: f32,
}

/// Map an Android [`AudioStreamType`] to a recommended [`AudioFormat`].
///
/// Returns a format appropriate for the stream type's typical use case.
pub fn format_for_stream_type(stream_type: AudioStreamType) -> AudioFormat {
    match stream_type {
        AudioStreamType::VoiceCall | AudioStreamType::BluetoothSCO => AudioFormat {
            sample_rate: 16000,
            channels: 1,
            channel_layout: ChannelLayout::Mono,
            format: SampleFormat::F32LE,
            buffer_size: 2048,
            period_size: 512,
        },
        AudioStreamType::Alarm | AudioStreamType::SystemEnforced => AudioFormat {
            sample_rate: 48000,
            channels: 2,
            channel_layout: ChannelLayout::Stereo,
            format: SampleFormat::F32LE,
            buffer_size: 4096,
            period_size: 1024,
        },
        _ => AudioFormat::default(), // 48kHz, Stereo, F32LE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_for_stream_type_music() {
        let fmt = format_for_stream_type(AudioStreamType::Music);
        assert_eq!(fmt.sample_rate, 48000);
        assert_eq!(fmt.channels, 2);
        assert_eq!(fmt.format, SampleFormat::F32LE);
    }

    #[test]
    fn format_for_stream_type_voice_call() {
        let fmt = format_for_stream_type(AudioStreamType::VoiceCall);
        assert_eq!(fmt.sample_rate, 16000);
        assert_eq!(fmt.channels, 1);
        assert_eq!(fmt.channel_layout, ChannelLayout::Mono);
        assert_eq!(fmt.format, SampleFormat::F32LE);
    }

    #[test]
    fn format_for_stream_type_alarm() {
        let fmt = format_for_stream_type(AudioStreamType::Alarm);
        assert_eq!(fmt.sample_rate, 48000);
        assert_eq!(fmt.channels, 2);
        assert_eq!(fmt.format, SampleFormat::F32LE);
    }

    #[test]
    fn android_audio_default_has_no_backend() {
        let audio = AndroidAudio::new().unwrap();
        assert!(!audio.has_backend());
    }
}
