//! MAI Input Bridge - Android input events from Wayland
//!
//! This crate provides input event translation between the Mark Linux
// Wayland desktop and Android applications running in Waydroid.

pub mod android_input;
pub mod wayland_input;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{RwLock, mpsc};
use tracing::{debug, error, info, warn};
use uuid::Uuid;

pub use self::android_input::AndroidInputHandler;
use self::wayland_input::WaylandInputHandler;

/// Result type for input bridge operations
pub type InputBridgeResult<T> = Result<T, InputBridgeError>;

/// Input Bridge specific errors
#[derive(Error, Debug)]
pub enum InputBridgeError {
    #[error("Wayland seat not available")]
    WaylandSeatUnavailable,

    #[error("Android input injection failed: {0}")]
    AndroidInputFailed(String),

    #[error("Event format not supported: {0}")]
    FormatNotSupported(String),

    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    #[error("IPC error: {0}")]
    IpcError(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),

    #[error("Configuration error: {0}")]
    ConfigError(String),

    #[error("Timeout: {0}")]
    Timeout(String),

    #[error("Internal error: {0}")]
    Internal(String),

    #[error("Device not found: {0}")]
    DeviceNotFound(String),

    #[error("Unsupported event type: {0}")]
    UnsupportedEvent(String),

    #[error("Invalid keycode: {0}")]
    InvalidKeycode(String),

    #[error("Device initialization failed: {0}")]
    DeviceInitializationFailed(String),

    #[error("Event write failed: {0}")]
    EventWriteFailed(String),

    #[error("Wayland connection failed: {0}")]
    WaylandConnectionFailed(String),

    #[error("Unsupported protocol: {0}")]
    UnsupportedProtocol(String),

    #[error("Device disconnected: {0}")]
    DeviceDisconnected(String),
}

/// Input event types
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub enum InputEventType {
    KeyPress,
    KeyRelease,
    PointerMotion,
    PointerButtonPress,
    PointerButtonRelease,
    PointerAxis,
    TouchDown,
    TouchUp,
    TouchMotion,
    TouchCancel,
    GestureSwipeBegin,
    GestureSwipeUpdate,
    GestureSwipeEnd,
    GesturePinchBegin,
    GesturePinchUpdate,
    GesturePinchEnd,
    GestureHoldBegin,
    GestureHoldEnd,
}

/// Keyboard key codes (Linux input event codes)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub struct KeyCode(pub u32);

impl KeyCode {
    pub fn new(code: u32) -> Self {
        Self(code)
    }

    pub fn code(&self) -> u32 {
        self.0
    }
}

/// Pointer button codes
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub enum PointerButton {
    Left = 272,
    Right = 273,
    Middle = 274,
    Side = 275,
    Extra = 276,
    Forward = 277,
    Back = 278,
    Task = 279,
}

/// Pointer axis
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub enum PointerAxis {
    Vertical,
    Horizontal,
}

/// Input event
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputEvent {
    pub event_type: InputEventType,
    pub timestamp: SystemTime,
    pub device_id: u32,
    pub key_code: Option<KeyCode>,
    pub key_state: Option<KeyState>,
    pub pointer_x: Option<f64>,
    pub pointer_y: Option<f64>,
    pub pointer_button: Option<PointerButton>,
    pub pointer_button_state: Option<ButtonState>,
    pub axis: Option<PointerAxis>,
    pub axis_value: Option<f64>,
    pub touch_id: Option<i32>,
    pub touch_x: Option<f64>,
    pub touch_y: Option<f64>,
    pub touch_pressure: Option<f64>,
    pub gesture_fingers: Option<u32>,
    pub gesture_dx: Option<f64>,
    pub gesture_dy: Option<f64>,
    pub gesture_scale: Option<f64>,
    pub gesture_rotation: Option<f64>,
}

/// Key state
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyState {
    Pressed,
    Released,
}

/// Button state
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ButtonState {
    Pressed,
    Released,
}

/// Input device
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputDevice {
    pub id: u32,
    pub name: String,
    pub device_type: InputDeviceType,
    pub capabilities: Vec<InputEventType>,
}

impl Default for InputDevice {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            device_type: InputDeviceType::Unknown,
            capabilities: Vec::new(),
        }
    }
}

/// Input device type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputDeviceType {
    Keyboard,
    Pointer,
    Touchscreen,
    Tablet,
    Gesture,
    Unknown,
}

/// Input configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputConfig {
    pub enable_keyboard: bool,
    pub enable_pointer: bool,
    pub enable_touch: bool,
    pub enable_gestures: bool,
    pub keyboard_repeat_rate: u32,
    pub keyboard_repeat_delay: u32,
    pub pointer_acceleration: f64,
    pub touch_slop: f64,
    pub gesture_threshold: f64,
}

impl Default for InputConfig {
    fn default() -> Self {
        Self {
            enable_keyboard: true,
            enable_pointer: true,
            enable_touch: true,
            enable_gestures: true,
            keyboard_repeat_rate: 25,
            keyboard_repeat_delay: 600,
            pointer_acceleration: 1.0,
            touch_slop: 8.0,
            gesture_threshold: 10.0,
        }
    }
}

/// Input bridge main entry point
pub struct InputBridge {
    wayland_input: Arc<WaylandInput>,
    android_input: Arc<AndroidInput>,
    event_translator: Arc<EventTranslator>,
    config: InputConfig,
    running: Arc<AtomicBool>,
}

impl InputBridge {
    pub fn new(config: InputConfig) -> Result<Self, InputBridgeError> {
        let wayland_input = Arc::new(WaylandInput::new()?);
        let android_input = Arc::new(AndroidInput::new()?);
        let event_translator = Arc::new(EventTranslator::new(config.clone()));

        Ok(Self {
            wayland_input,
            android_input,
            event_translator,
            config,
            running: Arc::new(AtomicBool::new(false)),
        })
    }

    pub async fn start(&self) -> Result<(), InputBridgeError> {
        info!("Starting Input Bridge");
        self.running.store(true, Ordering::Relaxed);

        // Start input event processing loop
        let running = self.running.clone();

        tokio::spawn(async move {
            while running.load(Ordering::Relaxed) {
                // Wayland event polling is future work (seat listeners not yet
                // bound). For now we just sleep so the task does not hot-loop.
                tokio::time::sleep(Duration::from_millis(16)).await;
            }
        });

        info!("Input Bridge started");
        Ok(())
    }

    pub async fn stop(&self) -> Result<(), InputBridgeError> {
        self.running.store(false, Ordering::Relaxed);
        // Release any keys/buttons still held so nothing is left "stuck" after
        // the bridge stops.
        if let Err(e) = self.android_input.release_and_destroy().await {
            warn!("failed to release input state on stop: {e}");
        }
        info!("Input Bridge stopped");
        Ok(())
    }

    pub async fn inject_event(&self, event: InputEvent) -> Result<(), InputBridgeError> {
        // Translate and inject the event to Android
        let translated = self.event_translator.translate(event).await?;
        self.android_input.inject(translated).await
    }
}

/// Wayland input interface.
///
/// Attempts a real connection to the Wayland display on construction. When no
/// compositor is available (e.g. WSL2 without Wayland), it degrades to an
/// unconnected state rather than fabricating a connection or polling physical
/// devices.
pub struct WaylandInput {
    handler: Option<WaylandInputHandler>,
}

impl WaylandInput {
    pub fn new() -> Result<Self, InputBridgeError> {
        let handler = match WaylandInputHandler::new() {
            Ok(h) => Some(h),
            Err(InputBridgeError::WaylandConnectionFailed(msg)) => {
                warn!("Wayland unavailable, running without Wayland input: {msg}");
                None
            }
            Err(e) => return Err(e),
        };
        Ok(Self { handler })
    }

    pub async fn get_events(&self) -> Result<Vec<InputEvent>, InputBridgeError> {
        match &self.handler {
            Some(h) => h.poll_events().await,
            // Not connected: honestly no events are available (no fake polling).
            None => Ok(Vec::new()),
        }
    }
}

impl Default for WaylandInput {
    fn default() -> Self {
        Self::new().unwrap_or_else(|e| {
            warn!("WaylandInput::default failed, running degraded: {e}");
            Self { handler: None }
        })
    }
}

/// Android input interface backed by a real Linux uinput virtual device.
///
/// The handler is interior-mutable so `inject` (called through `Arc`) can
/// lazily create the device and mutate pressed-key state.
pub struct AndroidInput {
    handler: std::sync::Mutex<AndroidInputHandler>,
}

impl AndroidInput {
    pub fn new() -> Result<Self, InputBridgeError> {
        // Construction does not touch hardware: the uinput device is opened and
        // created lazily on first injection, so this works even in
        // environments without /dev/uinput (e.g. WSL2 without the module).
        Ok(Self {
            handler: std::sync::Mutex::new(AndroidInputHandler::new()?),
        })
    }

    /// Inject a (already Linux-translated) input event into the uinput device.
    pub async fn inject(&self, event: InputEvent) -> Result<(), InputBridgeError> {
        let mut handler = self.handler.lock().map_err(|_| {
            InputBridgeError::Internal("android handler mutex poisoned".to_string())
        })?;
        // Lazily initialize the virtual device on first use.
        if !handler.is_created() {
            handler.create_device()?;
        }
        handler.inject_event(&event)
    }

    /// Release every key/button still reported as pressed and destroy the
    /// virtual device. Called on shutdown / disconnection to avoid stuck-key
    /// states.
    pub async fn release_and_destroy(&self) -> Result<(), InputBridgeError> {
        let mut handler = self.handler.lock().map_err(|_| {
            InputBridgeError::Internal("android handler mutex poisoned".to_string())
        })?;
        handler.release_pressed()?;
        handler.destroy_device()
    }
}

impl Default for AndroidInput {
    fn default() -> Self {
        Self::new().expect("AndroidInput::new is infallible at construction time")
    }
}

/// Event translator for converting between Wayland and Android input events
pub struct EventTranslator {
    config: InputConfig,
    key_map: HashMap<u32, u32>, // Linux key codes to Android key codes
    android_to_linux_keys: HashMap<u32, u32>, // Android key codes to Linux key codes
    pressed_keys: std::sync::Mutex<HashSet<u32>>,
}

impl EventTranslator {
    pub fn new(config: InputConfig) -> Self {
        let mut key_map = HashMap::new();
        // Populate full key mappings (Linux evdev -> Android key codes).
        // Sources:
        //   https://github.com/torvalds/linux/blob/master/include/uapi/linux/input-event-codes.h
        //   https://developer.android.com/reference/android/view/KeyEvent
        let mappings = [
            (1, 111),   // ESC -> KEYCODE_ESCAPE (111; NOT 7 -- 7 is KEYCODE_0)
            (28, 66),   // ENTER -> KEYCODE_ENTER
            (57, 62),   // SPACE -> KEYCODE_SPACE
            (14, 67),   // BACKSPACE -> KEYCODE_DEL
            (15, 61),   // TAB -> KEYCODE_TAB
            (58, 115),  // CAPSLOCK -> KEYCODE_CAPS_LOCK
            (42, 59),   // LEFTSHIFT -> KEYCODE_SHIFT_LEFT
            (54, 60),   // RIGHTSHIFT -> KEYCODE_SHIFT_RIGHT
            (29, 113),  // LEFTCTRL -> KEYCODE_CTRL_LEFT
            (97, 114),  // RIGHTCTRL -> KEYCODE_CTRL_RIGHT
            (56, 57),   // LEFTALT -> KEYCODE_ALT_LEFT
            (100, 58),  // RIGHTALT -> KEYCODE_ALT_RIGHT
            (125, 122), // LEFTMETA -> KEYCODE_META_LEFT
            (126, 123), // RIGHTMETA -> KEYCODE_META_RIGHT
            (103, 19),  // UP -> KEYCODE_DPAD_UP
            (108, 20),  // DOWN -> KEYCODE_DPAD_DOWN
            (105, 21),  // LEFT -> KEYCODE_DPAD_LEFT
            (106, 22),  // RIGHT -> KEYCODE_DPAD_RIGHT
            (104, 23),  // PAGEUP -> KEYCODE_PAGE_UP
            (109, 24),  // PAGEDOWN -> KEYCODE_PAGE_DOWN
            (107, 122), // HOME -> KEYCODE_MOVE_HOME
            (102, 123), // END -> KEYCODE_MOVE_END
            (110, 125), // INSERT -> KEYCODE_INSERT
            (111, 112), // DELETE -> KEYCODE_FORWARD_DEL
            (119, 126), // PAUSE -> KEYCODE_BREAK
            (70, 127),  // SCROLLLOCK -> KEYCODE_SCROLL_LOCK
            (96, 116),  // NUMLOCK -> KEYCODE_NUM_LOCK
            (2, 8),     // 1 -> KEYCODE_1
            (3, 9),     // 2 -> KEYCODE_2
            (4, 10),    // 3 -> KEYCODE_3
            (5, 11),    // 4 -> KEYCODE_4
            (6, 12),    // 5 -> KEYCODE_5
            (7, 13),    // 6 -> KEYCODE_6
            (8, 14),    // 7 -> KEYCODE_7
            (9, 15),    // 8 -> KEYCODE_8
            (10, 16),   // 9 -> KEYCODE_9
            (11, 7),    // 0 -> KEYCODE_0
            (12, 69),   // - -> KEYCODE_MINUS
            (13, 70),   // = -> KEYCODE_EQUALS
            (16, 30),   // Q -> KEYCODE_Q
            (17, 31),   // W -> KEYCODE_W
            (18, 32),   // E -> KEYCODE_E
            (19, 33),   // R -> KEYCODE_R
            (20, 34),   // T -> KEYCODE_T
            (21, 35),   // Y -> KEYCODE_Y
            (22, 36),   // U -> KEYCODE_U
            (23, 37),   // I -> KEYCODE_I
            (24, 38),   // O -> KEYCODE_O
            (25, 39),   // P -> KEYCODE_P
            (26, 71),   // [ -> KEYCODE_LEFT_BRACKET
            (27, 72),   // ] -> KEYCODE_RIGHT_BRACKET
            (43, 73),   // \ -> KEYCODE_BACKSLASH
            (30, 29),   // A -> KEYCODE_A
            (31, 30),   // S -> KEYCODE_S
            (32, 31),   // D -> KEYCODE_D
            (33, 32),   // F -> KEYCODE_F
            (34, 33),   // G -> KEYCODE_G
            (35, 34),   // H -> KEYCODE_H
            (36, 35),   // J -> KEYCODE_J
            (37, 36),   // K -> KEYCODE_K
            (38, 37),   // L -> KEYCODE_L
            (39, 74),   // ; -> KEYCODE_SEMICOLON
            (40, 75),   // ' -> KEYCODE_APOSTROPHE
            (41, 68),   // ` -> KEYCODE_GRAVE
            (44, 76),   // , -> KEYCODE_COMMA
            (45, 77),   // . -> KEYCODE_PERIOD
            (46, 78),   // / -> KEYCODE_SLASH
            (59, 131),  // F1 -> KEYCODE_F1
            (60, 132),  // F2 -> KEYCODE_F2
            (61, 133),  // F3 -> KEYCODE_F3
            (62, 134),  // F4 -> KEYCODE_F4
            (63, 135),  // F5 -> KEYCODE_F5
            (64, 136),  // F6 -> KEYCODE_F6
            (65, 137),  // F7 -> KEYCODE_F7
            (66, 138),  // F8 -> KEYCODE_F8
            (67, 139),  // F9 -> KEYCODE_F9
            (68, 140),  // F10 -> KEYCODE_F10
            (87, 141),  // F11 -> KEYCODE_F11
            (88, 142),  // F12 -> KEYCODE_F12
        ];

        for (linux_code, android_code) in mappings {
            key_map.insert(linux_code, android_code);
        }

        let mut android_to_linux_keys = HashMap::new();
        for (linux_code, android_code) in &key_map {
            android_to_linux_keys.insert(*android_code, *linux_code);
        }

        Self {
            config,
            key_map,
            android_to_linux_keys,
            pressed_keys: std::sync::Mutex::new(HashSet::new()),
        }
    }

    pub async fn translate(&self, event: InputEvent) -> Result<InputEvent, InputBridgeError> {
        // Translate key codes if needed
        let mut translated = event;

        let android_code = translated
            .key_code
            .and_then(|kc| self.key_map.get(&kc.code()).copied());
        if let Some(android_code) = android_code {
            translated.key_code = Some(KeyCode::new(android_code));
        }

        Ok(translated)
    }

    /// Translate an Android input event into the corresponding Linux input event
    ///
    /// Performs Android keycode -> Linux keycode mapping, maintains key press
    /// state (deduplicating key-downs and tracking releases) and rejects
    /// unsupported or invalid events.
    pub async fn translate_android_to_linux(
        &self,
        event: InputEvent,
    ) -> Result<InputEvent, InputBridgeError> {
        let mut translated = event;

        match translated.event_type {
            InputEventType::KeyPress | InputEventType::KeyRelease => {
                let key_state = translated.key_state.ok_or_else(|| {
                    InputBridgeError::InvalidKeycode("missing key state".to_string())
                })?;
                let android_code = translated.key_code.ok_or_else(|| {
                    InputBridgeError::InvalidKeycode("missing keycode".to_string())
                })?;

                let linux_code = *self
                    .android_to_linux_keys
                    .get(&android_code.code())
                    .ok_or_else(|| {
                        InputBridgeError::InvalidKeycode(format!(
                            "unsupported android keycode {}",
                            android_code.code()
                        ))
                    })?;

                translated.key_code = Some(KeyCode::new(linux_code));

                let mut pressed = self.pressed_keys.lock().map_err(|_| {
                    InputBridgeError::Internal("key state mutex poisoned".to_string())
                })?;

                if key_state == KeyState::Pressed {
                    // Prevent duplicate key-down events
                    if pressed.contains(&linux_code) {
                        return Ok(translated);
                    }
                    pressed.insert(linux_code);
                } else if key_state == KeyState::Released {
                    pressed.remove(&linux_code);
                }
            }
            InputEventType::PointerButtonPress | InputEventType::PointerButtonRelease => {
                // Linux and Android pointer button codes are aligned (BTN_LEFT=272, ...)
                if translated.pointer_button.is_none() {
                    return Err(InputBridgeError::UnsupportedEvent(
                        "pointer button event missing button".to_string(),
                    ));
                }
            }
            InputEventType::PointerMotion | InputEventType::PointerAxis => {
                // Coordinate translation is performed by the receiving backend
            }
            InputEventType::TouchDown
            | InputEventType::TouchUp
            | InputEventType::TouchMotion
            | InputEventType::TouchCancel => {
                // Multi-touch pointer identity is managed by the backend
            }
            InputEventType::GestureSwipeBegin
            | InputEventType::GestureSwipeUpdate
            | InputEventType::GestureSwipeEnd
            | InputEventType::GesturePinchBegin
            | InputEventType::GesturePinchUpdate
            | InputEventType::GesturePinchEnd
            | InputEventType::GestureHoldBegin
            | InputEventType::GestureHoldEnd => {
                // Gesture events are passed through by the backend
            }
        }

        Ok(translated)
    }
}

impl Default for EventTranslator {
    fn default() -> Self {
        Self::new(InputConfig::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    fn test_event() -> InputEvent {
        InputEvent {
            event_type: InputEventType::KeyPress,
            timestamp: SystemTime::now(),
            device_id: 1,
            key_code: None,
            key_state: None,
            pointer_x: None,
            pointer_y: None,
            pointer_button: None,
            pointer_button_state: None,
            axis: None,
            axis_value: None,
            touch_id: None,
            touch_x: None,
            touch_y: None,
            touch_pressure: None,
            gesture_fingers: None,
            gesture_dx: None,
            gesture_dy: None,
            gesture_scale: None,
            gesture_rotation: None,
        }
    }

    #[tokio::test]
    async fn android_key_to_linux_mapping() {
        let translator = EventTranslator::new(InputConfig::default());
        // KEYCODE_ENTER (66) -> linux KEY_ENTER (28)
        let mut ev = test_event();
        ev.key_code = Some(KeyCode::new(66));
        ev.key_state = Some(KeyState::Pressed);
        let out = translator.translate_android_to_linux(ev).await.unwrap();
        assert_eq!(out.key_code.unwrap().code(), 28);

        // KEYCODE_ESCAPE (111) -> linux KEY_ESC (1)
        let mut ev = test_event();
        ev.event_type = InputEventType::KeyPress;
        ev.key_code = Some(KeyCode::new(111));
        ev.key_state = Some(KeyState::Pressed);
        let out = translator.translate_android_to_linux(ev).await.unwrap();
        assert_eq!(out.key_code.unwrap().code(), 1);

        // KEYCODE_SPACE (62) -> linux KEY_SPACE (57)
        let mut ev = test_event();
        ev.key_code = Some(KeyCode::new(62));
        ev.key_state = Some(KeyState::Pressed);
        let out = translator.translate_android_to_linux(ev).await.unwrap();
        assert_eq!(out.key_code.unwrap().code(), 57);
    }

    #[tokio::test]
    async fn unsupported_android_keycode_is_invalid() {
        let translator = EventTranslator::new(InputConfig::default());
        // 99999 is not in the mapping table.
        let mut ev = test_event();
        ev.key_code = Some(KeyCode::new(99999));
        ev.key_state = Some(KeyState::Pressed);
        let err = translator.translate_android_to_linux(ev).await.unwrap_err();
        assert!(matches!(err, InputBridgeError::InvalidKeycode(_)));
    }

    #[tokio::test]
    async fn missing_keycode_is_invalid() {
        let translator = EventTranslator::new(InputConfig::default());
        let mut ev = test_event();
        ev.key_state = Some(KeyState::Pressed);
        // no key_code
        let err = translator.translate_android_to_linux(ev).await.unwrap_err();
        assert!(matches!(err, InputBridgeError::InvalidKeycode(_)));
    }

    #[tokio::test]
    async fn missing_key_state_is_invalid() {
        let translator = EventTranslator::new(InputConfig::default());
        let mut ev = test_event();
        ev.key_code = Some(KeyCode::new(66));
        // no key_state
        let err = translator.translate_android_to_linux(ev).await.unwrap_err();
        assert!(matches!(err, InputBridgeError::InvalidKeycode(_)));
    }

    #[tokio::test]
    async fn duplicate_key_down_is_deduplicated() {
        let translator = EventTranslator::new(InputConfig::default());
        let mut ev = test_event();
        ev.key_code = Some(KeyCode::new(66)); // ENTER
        ev.key_state = Some(KeyState::Pressed);

        let _ = translator
            .translate_android_to_linux(ev.clone())
            .await
            .unwrap();
        let _ = translator.translate_android_to_linux(ev).await.unwrap();

        let pressed = translator.pressed_keys.lock().expect("pressed keys mutex");
        // The linux code for ENTER (28) is present exactly once.
        assert!(pressed.contains(&28));
        assert_eq!(pressed.len(), 1);
    }

    #[tokio::test]
    async fn key_release_removes_from_pressed_set() {
        let translator = EventTranslator::new(InputConfig::default());
        let mut press = test_event();
        press.key_code = Some(KeyCode::new(66)); // ENTER
        press.key_state = Some(KeyState::Pressed);
        let _ = translator.translate_android_to_linux(press).await.unwrap();

        let mut release = test_event();
        release.event_type = InputEventType::KeyRelease;
        release.key_code = Some(KeyCode::new(66));
        release.key_state = Some(KeyState::Released);
        let _ = translator
            .translate_android_to_linux(release)
            .await
            .unwrap();

        let pressed = translator.pressed_keys.lock().expect("pressed keys mutex");
        assert!(!pressed.contains(&28));
        assert_eq!(pressed.len(), 0);
    }

    #[tokio::test]
    async fn pointer_button_requires_button() {
        let translator = EventTranslator::new(InputConfig::default());
        let mut ev = test_event();
        ev.event_type = InputEventType::PointerButtonPress;
        // no pointer_button
        let err = translator.translate_android_to_linux(ev).await.unwrap_err();
        assert!(matches!(err, InputBridgeError::UnsupportedEvent(_)));
    }

    #[tokio::test]
    async fn pointer_button_with_button_is_ok() {
        let translator = EventTranslator::new(InputConfig::default());
        let mut ev = test_event();
        ev.event_type = InputEventType::PointerButtonPress;
        ev.pointer_button = Some(PointerButton::Left);
        let out = translator.translate_android_to_linux(ev).await.unwrap();
        assert_eq!(out.pointer_button, Some(PointerButton::Left));
    }

    #[tokio::test]
    async fn scroll_axis_is_ok() {
        let translator = EventTranslator::new(InputConfig::default());
        let mut ev = test_event();
        ev.event_type = InputEventType::PointerAxis;
        ev.axis = Some(PointerAxis::Vertical);
        ev.axis_value = Some(3.0);
        let out = translator.translate_android_to_linux(ev).await.unwrap();
        assert_eq!(out.axis_value, Some(3.0));
    }

    #[tokio::test]
    async fn touch_down_and_up() {
        let translator = EventTranslator::new(InputConfig::default());
        let mut down = test_event();
        down.event_type = InputEventType::TouchDown;
        down.touch_id = Some(0);
        down.touch_x = Some(100.0);
        down.touch_y = Some(200.0);
        let out = translator.translate_android_to_linux(down).await.unwrap();
        assert_eq!(out.touch_id, Some(0));

        let mut up = test_event();
        up.event_type = InputEventType::TouchUp;
        up.touch_id = Some(0);
        let out = translator.translate_android_to_linux(up).await.unwrap();
        assert_eq!(out.touch_id, Some(0));
    }

    #[tokio::test]
    async fn multi_touch_identity_preserved() {
        let translator = EventTranslator::new(InputConfig::default());
        for id in [0i32, 1, 2] {
            let mut ev = test_event();
            ev.event_type = InputEventType::TouchDown;
            ev.touch_id = Some(id);
            ev.touch_x = Some(id as f64 * 100.0);
            ev.touch_y = Some(id as f64 * 100.0);
            let out = translator.translate_android_to_linux(ev).await.unwrap();
            assert_eq!(out.touch_id, Some(id));
        }
    }

    #[tokio::test]
    async fn touch_cancel_is_ok() {
        let translator = EventTranslator::new(InputConfig::default());
        let mut ev = test_event();
        ev.event_type = InputEventType::TouchCancel;
        ev.touch_id = Some(5);
        let out = translator.translate_android_to_linux(ev).await.unwrap();
        assert_eq!(out.touch_id, Some(5));
    }

    #[tokio::test]
    async fn gesture_events_pass_through() {
        let translator = EventTranslator::new(InputConfig::default());
        let mut ev = test_event();
        ev.event_type = InputEventType::GestureSwipeBegin;
        ev.gesture_fingers = Some(2);
        let out = translator.translate_android_to_linux(ev).await.unwrap();
        assert_eq!(out.gesture_fingers, Some(2));
    }
}
