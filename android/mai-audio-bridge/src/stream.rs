//! Audio stream handling

use crate::{AudioBridgeError, AudioBridgeResult, AudioFormat, AudioStream, DeviceDirection};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// Audio stream handle
#[derive(Debug)]
pub struct AudioStreamHandle {
    pub id: Uuid,
    pub format: AudioFormat,
    pub direction: DeviceDirection,
    pub device_id: String,
    pub buffer: Arc<Mutex<Vec<u8>>>,
    pub position: usize,
    pub running: bool,
    pub start_time: Instant,
    pub bytes_processed: u64,
}

impl AudioStreamHandle {
    pub fn new(format: AudioFormat, direction: DeviceDirection, device_id: String) -> Self {
        Self {
            id: Uuid::new_v4(),
            format,
            direction,
            device_id,
            buffer: Arc::new(Mutex::new(Vec::new())),
            position: 0,
            running: false,
            start_time: Instant::now(),
            bytes_processed: 0,
        }
    }

    pub fn start(&mut self) -> AudioBridgeResult<()> {
        self.running = true;
        self.start_time = Instant::now();
        Ok(())
    }

    pub fn stop(&mut self) -> AudioBridgeResult<()> {
        self.running = false;
        Ok(())
    }

    pub fn write(&mut self, data: &[u8]) -> AudioBridgeResult<usize> {
        if !self.running {
            return Err(AudioBridgeError::StreamError(
                "Stream not running".to_string(),
            ));
        }

        let mut buffer = self.buffer.lock().unwrap();
        let len = data.len().min(buffer.len() - self.position);
        buffer[self.position..self.position + len].copy_from_slice(&data[..len]);
        self.position += len;
        self.bytes_processed += len as u64;
        Ok(len)
    }

    pub fn read(&mut self, buffer: &mut [u8]) -> AudioBridgeResult<usize> {
        if !self.running {
            return Err(AudioBridgeError::StreamError(
                "Stream not running".to_string(),
            ));
        }

        let buf = self.buffer.lock().unwrap();
        let len = buffer.len().min(buf.len() - self.position);
        buffer[..len].copy_from_slice(&buf[self.position..self.position + len]);
        self.position += len;
        self.bytes_processed += len as u64;
        Ok(len)
    }

    pub fn get_stats(&self) -> StreamStats {
        StreamStats {
            bytes_processed: self.bytes_processed,
            duration: self.start_time.elapsed(),
            buffer_usage: self.position as f32 / self.buffer.lock().unwrap().len() as f32,
            underruns: 0,
            overruns: 0,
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

/// Stream manager for managing multiple audio streams
pub struct StreamManager {
    streams: HashMap<Uuid, AudioStreamHandle>,
    max_streams: usize,
}

impl StreamManager {
    pub fn new(max_streams: usize) -> Self {
        Self {
            streams: HashMap::new(),
            max_streams,
        }
    }

    pub fn add_stream(&mut self, stream: AudioStreamHandle) -> Result<Uuid, AudioBridgeError> {
        if self.streams.len() >= self.max_streams {
            return Err(AudioBridgeError::StreamError(
                "Maximum streams reached".to_string(),
            ));
        }
        let id = stream.id;
        self.streams.insert(id, stream);
        Ok(id)
    }

    pub fn remove_stream(&mut self, id: Uuid) -> Option<AudioStreamHandle> {
        self.streams.remove(&id)
    }

    pub fn get_stream(&self, id: Uuid) -> Option<&AudioStreamHandle> {
        self.streams.get(&id)
    }

    pub fn get_stream_mut(&mut self, id: Uuid) -> Option<&mut AudioStreamHandle> {
        self.streams.get_mut(&id)
    }

    pub fn list_streams(&self) -> Vec<Uuid> {
        self.streams.keys().cloned().collect()
    }
}
