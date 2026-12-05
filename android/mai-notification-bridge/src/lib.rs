//! MAI Notification Bridge - Android notifications to Wayland desktop
//!
//! This crate provides notification synchronization between Android's
// NotificationListenerService and the Mark Linux Wayland desktop via D-Bus.

pub mod android_listener;
pub mod notification_manager;
pub mod wayland_notifications;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{RwLock, mpsc};
use tracing::{debug, error, info, warn};
use uuid::Uuid;

/// Result type for notification bridge operations
pub type NotificationBridgeResult<T> = Result<T, NotificationBridgeError>;

/// Notification Bridge specific errors
#[derive(Error, Debug)]
pub enum NotificationBridgeError {
    #[error("D-Bus connection failed: {0}")]
    DBusConnectionFailed(String),

    #[error("Android NotificationListenerService not available")]
    AndroidListenerUnavailable,

    #[error("Notification format not supported: {0}")]
    FormatNotSupported(String),

    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    #[error("D-Bus error: {0}")]
    DBusError(#[from] zbus::Error),

    #[error("IPC error: {0}")]
    IpcError(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),

    #[error("Configuration error: {0}")]
    ConfigError(String),

    #[error("Timeout: {0}")]
    Timeout(String),
}

/// Android notification
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AndroidNotification {
    pub key: String,
    pub package_name: String,
    pub package_label: String,
    pub icon: Option<Vec<u8>>,
    pub title: String,
    pub text: String,
    pub sub_text: Option<String>,
    pub big_text: Option<String>,
    pub summary_text: Option<String>,
    pub large_icon: Option<Vec<u8>>,
    pub progress: Option<ProgressInfo>,
    pub media_info: Option<MediaInfo>,
    pub actions: Vec<NotificationAction>,
    pub category: NotificationCategory,
    pub priority: NotificationPriority,
    pub visibility: Visibility,
    pub flags: NotificationFlags,
    pub timestamp: SystemTime,
    pub tag: Option<String>,
    pub group_key: Option<String>,
    pub group_summary: bool,
    pub sort_key: Option<String>,
    pub color: Option<u32>,
    pub small_icon: Option<Vec<u8>>,
    pub channel_id: Option<String>,
    pub timeout: Option<Duration>,
    pub when: Option<SystemTime>,
    pub show_when: bool,
    pub use_chronometer: bool,
    pub chronometer_count_down: bool,
}

impl Default for AndroidNotification {
    fn default() -> Self {
        Self {
            key: String::new(),
            package_name: String::new(),
            package_label: String::new(),
            icon: None,
            title: String::new(),
            text: String::new(),
            sub_text: None,
            big_text: None,
            summary_text: None,
            large_icon: None,
            progress: None,
            media_info: None,
            actions: Vec::new(),
            category: NotificationCategory::Other,
            priority: NotificationPriority::Default,
            visibility: Visibility::Public,
            flags: NotificationFlags::default(),
            timestamp: SystemTime::now(),
            tag: None,
            group_key: None,
            group_summary: false,
            sort_key: None,
            color: None,
            small_icon: None,
            channel_id: None,
            timeout: None,
            when: None,
            show_when: true,
            use_chronometer: false,
            chronometer_count_down: false,
        }
    }
}

/// Notification progress info
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressInfo {
    pub max: i32,
    pub current: i32,
    pub indeterminate: bool,
    pub only_show_when: bool,
}

impl Default for ProgressInfo {
    fn default() -> Self {
        Self {
            max: 100,
            current: 0,
            indeterminate: false,
            only_show_when: false,
        }
    }
}

/// Media information for media notifications
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaInfo {
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_art: Option<Vec<u8>>,
    pub duration: Option<Duration>,
    pub current_position: Option<Duration>,
    pub playback_state: PlaybackState,
}

impl Default for MediaInfo {
    fn default() -> Self {
        Self {
            title: String::new(),
            artist: None,
            album: None,
            album_art: None,
            duration: None,
            current_position: None,
            playback_state: PlaybackState::Playing,
        }
    }
}

/// Playback state
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaybackState {
    Playing,
    Paused,
    Stopped,
    Buffering,
    Error,
}

impl Default for PlaybackState {
    fn default() -> Self {
        PlaybackState::Playing
    }
}

/// Notification action
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationAction {
    pub action_id: String,
    pub title: String,
    pub icon: Option<String>,
    pub action_type: ActionType,
    pub data: Option<serde_json::Value>,
}

impl Default for NotificationAction {
    fn default() -> Self {
        Self {
            action_id: String::new(),
            title: String::new(),
            icon: None,
            action_type: ActionType::Default,
            data: None,
        }
    }
}

/// Action type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionType {
    Default,
    Reply,
    Dismiss,
    OpenApp,
    OpenUrl,
    Custom,
}

impl Default for ActionType {
    fn default() -> Self {
        ActionType::Default
    }
}

/// Notification category
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotificationCategory {
    Alarm,
    Call,
    Email,
    Error,
    Event,
    Message,
    Navigation,
    Progress,
    Promo,
    Recommendation,
    Reminder,
    Service,
    Social,
    Status,
    System,
    Transport,
    Other,
}

impl Default for NotificationCategory {
    fn default() -> Self {
        NotificationCategory::Other
    }
}

/// Notification priority
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotificationPriority {
    Min = -2,
    Low = -1,
    Default = 0,
    High = 1,
    Max = 2,
}

impl Default for NotificationPriority {
    fn default() -> Self {
        NotificationPriority::Default
    }
}

/// Notification visibility
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Visibility {
    Public = 1,
    Private = 0,
    Secret = -1,
}

impl Default for Visibility {
    fn default() -> Self {
        Visibility::Public
    }
}

/// Notification flags
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationFlags {
    pub auto_cancel: bool,
    pub ongoing: bool,
    pub only_alert_once: bool,
    pub no_clear: bool,
    pub foreground_service: bool,
    pub local_only: bool,
    pub group_summary: bool,
    pub group: bool,
    pub colorized: bool,
    pub show_when: bool,
    pub show_large_icon: bool,
    pub media_session: bool,
}

impl Default for NotificationFlags {
    fn default() -> Self {
        Self {
            auto_cancel: true,
            ongoing: false,
            only_alert_once: false,
            no_clear: false,
            foreground_service: false,
            local_only: false,
            group_summary: false,
            group: false,
            colorized: false,
            show_when: true,
            show_large_icon: true,
            media_session: false,
        }
    }
}

/// Notification channel
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationChannel {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub importance: NotificationImportance,
    pub light_color: Option<u32>,
    pub light_on_ms: u64,
    pub light_off_ms: u64,
    pub vibration_pattern: Option<Vec<u64>>,
    pub sound: Option<String>,
    pub audio_attributes: Option<AudioAttributes>,
    pub enable_vibration: bool,
    pub enable_lights: bool,
    pub show_badge: bool,
    pub lockscreen_visibility: Visibility,
    pub bypass_dnd: bool,
}

impl Default for NotificationChannel {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            description: None,
            importance: NotificationImportance::Default,
            light_color: None,
            light_on_ms: 0,
            light_off_ms: 0,
            vibration_pattern: None,
            sound: None,
            audio_attributes: None,
            enable_vibration: false,
            enable_lights: false,
            show_badge: true,
            lockscreen_visibility: Visibility::Private,
            bypass_dnd: false,
        }
    }
}

/// Notification importance
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotificationImportance {
    None = 0,
    Min = 1,
    Low = 2,
    Default = 3,
    High = 4,
    Max = 5,
}

impl Default for NotificationImportance {
    fn default() -> Self {
        NotificationImportance::Default
    }
}

/// Audio attributes
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioAttributes {
    pub content_type: AudioContentType,
    pub flags: AudioFlags,
    pub usage: AudioUsage,
}

impl Default for AudioAttributes {
    fn default() -> Self {
        Self {
            content_type: AudioContentType::Unknown,
            flags: AudioFlags::default(),
            usage: AudioUsage::Unknown,
        }
    }
}

/// Audio content type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioContentType {
    Unknown = 0,
    Speech = 1,
    Music = 2,
    Movie = 3,
    Sonification = 4,
    Ringtone = 5,
    Notification = 6,
    Alarm = 7,
    Communication = 8,
    VoiceCommunication = 9,
    Game = 10,
    Assist = 11,
    Accessibility = 12,
    System = 13,
}

/// Audio flags
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
pub struct AudioFlags {
    pub enforce_audibility: bool,
    pub hw_av_sync: bool,
    pub hw_hotword: bool,
    pub bypass_interruption_policy: bool,
    pub bypass_mute: bool,
}

/// Audio usage
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioUsage {
    Unknown = 0,
    Media = 1,
    VoiceCommunication = 2,
    VoiceCommunicationSignalling = 3,
    Alarm = 4,
    Notification = 5,
    NotificationRingtone = 6,
    NotificationCommunicationRequest = 7,
    NotificationCommunicationInstant = 8,
    NotificationCommunicationDelayed = 9,
    NotificationEvent = 10,
    AssistanceAccessibility = 11,
    AssistanceNavigationGuidance = 12,
    AssistanceSonification = 13,
    Game = 14,
    Assistant = 15,
    Emergency = 16,
    Safety = 17,
    VehicleStatus = 18,
    Announcement = 19,
}

impl Default for AudioUsage {
    fn default() -> Self {
        AudioUsage::Unknown
    }
}

/// Notification configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationConfig {
    pub max_history: usize,
    pub enable_android_listener: bool,
    pub enable_wayland_notifications: bool,
    pub default_priority: NotificationPriority,
    pub group_notifications: bool,
    pub enable_sounds: bool,
    pub enable_vibration: bool,
}

impl Default for NotificationConfig {
    fn default() -> Self {
        Self {
            max_history: 1000,
            enable_android_listener: true,
            enable_wayland_notifications: true,
            default_priority: NotificationPriority::Default,
            group_notifications: true,
            enable_sounds: true,
            enable_vibration: true,
        }
    }
}
