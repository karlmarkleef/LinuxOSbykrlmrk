//! Audio mixer for MAI Audio Bridge

use crate::{AudioBridgeError, AudioBridgeResult, AudioFormat};
use std::collections::HashMap;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;

/// Audio mixer for mixing multiple audio streams
pub struct Mixer {
    input_streams: HashMap<u32, AudioInput>,
    output_format: AudioFormat,
    sample_buffer: Vec<f32>,
    max_channels: u32,
}

impl Mixer {
    pub fn new() -> Self {
        Self {
            input_streams: HashMap::new(),
            output_format: AudioFormat::default(),
            sample_buffer: Vec::new(),
            max_channels: 8,
        }
    }

    pub fn set_output_format(&mut self, format: AudioFormat) {
        self.output_format = format;
    }

    pub fn add_input(&mut self, stream_id: u32, format: AudioFormat) -> AudioBridgeResult<()> {
        if self.input_streams.contains_key(&stream_id) {
            return Err(AudioBridgeError::StreamError(
                "Stream ID already exists".to_string(),
            ));
        }

        let input = AudioInput {
            stream_id,
            format,
            buffer: VecDeque::new(),
            volume: 1.0,
            pan: 0.0,
            muted: false,
        };

        self.input_streams.insert(stream_id, input);
        Ok(())
    }

    pub fn remove_input(&mut self, stream_id: u32) -> bool {
        self.input_streams.remove(&stream_id).is_some()
    }

    pub fn set_input_volume(&mut self, stream_id: u32, volume: f32) -> AudioBridgeResult<()> {
        if let Some(input) = self.input_streams.get_mut(&stream_id) {
            input.volume = volume.clamp(0.0, 1.0);
            Ok(())
        } else {
            Err(AudioBridgeError::StreamError(
                "Stream not found".to_string(),
            ))
        }
    }

    pub fn set_input_pan(&mut self, stream_id: u32, pan: f32) -> AudioBridgeResult<()> {
        if let Some(input) = self.input_streams.get_mut(&stream_id) {
            input.pan = pan.clamp(-1.0, 1.0);
            Ok(())
        } else {
            Err(AudioBridgeError::StreamError(
                "Stream not found".to_string(),
            ))
        }
    }

    pub fn mute_input(&mut self, stream_id: u32, muted: bool) -> AudioBridgeResult<()> {
        if let Some(input) = self.input_streams.get_mut(&stream_id) {
            input.muted = muted;
            Ok(())
        } else {
            Err(AudioBridgeError::StreamError(
                "Stream not found".to_string(),
            ))
        }
    }

    /// Mix all input streams into output buffer
    pub fn mix(&mut self, output: &mut [f32]) -> AudioBridgeResult<usize> {
        if self.input_streams.is_empty() {
            // Fill with silence
            output.fill(0.0);
            return Ok(0);
        }

        let frames = output.len() / self.output_format.channels as usize;
        let mut mixed = 0;

        for frame in 0..frames {
            for ch in 0..self.output_format.channels as usize {
                let mut sample = 0.0f32;
                let mut active_inputs = 0;

                for input in self.input_streams.values_mut() {
                    if input.muted {
                        continue;
                    }

                    if let Some(sample_val) = input.buffer.pop_front() {
                        // Apply volume and pan
                        let pan = input.pan;
                        let left_gain = input.volume * (1.0 - pan.max(0.0));
                        let right_gain = input.volume * (1.0 + pan.min(0.0));

                        let gain = if ch == 0 { left_gain } else { right_gain };
                        sample += sample_val * gain;
                        active_inputs += 1;
                    }
                }

                // Prevent clipping
                sample = sample.clamp(-1.0, 1.0);

                let idx = frame * self.output_format.channels as usize + ch;
                if idx < output.len() {
                    output[idx] = sample;
                }
                mixed += 1;
            }
        }

        Ok(mixed)
    }
}

/// Audio input stream for mixing
struct AudioInput {
    stream_id: u32,
    format: AudioFormat,
    buffer: VecDeque<f32>,
    volume: f32,
    pan: f32, // -1.0 = left, 0.0 = center, 1.0 = right
    muted: bool,
}

impl Default for Mixer {
    fn default() -> Self {
        Self::new()
    }
}
