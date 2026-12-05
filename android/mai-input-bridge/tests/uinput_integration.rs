//! Integration tests for the real uinput input backend.
//!
//! These tests exercise [`AndroidInputHandler`] against a real `/dev/uinput`
//! device node. They are skipped when `/dev/uinput` is unavailable (e.g. WSL2
//! without the `uinput` kernel module) -- a skip is explicitly not a pass.
//!
//! By default no input events are written to the host input subsystem
//! (respecting "do not inject arbitrary host input during automated tests").
//! Set `MAI_INPUT_TEST_UINPUT_WRITE=1` to also exercise event writing against
//! the controlled virtual device.

use mai_input_bridge::{
    AndroidInputHandler, InputBridgeError, InputEvent, InputEventType, KeyCode, KeyState,
};
use std::path::Path;

fn uinput_available() -> bool {
    Path::new("/dev/uinput").exists()
}

fn skip_if_no_uinput() {
    if !uinput_available() {
        eprintln!("skip: /dev/uinput not available (uinput kernel module not loaded)");
    }
}

fn minimal_key_event() -> InputEvent {
    InputEvent {
        event_type: InputEventType::KeyPress,
        timestamp: std::time::SystemTime::now(),
        device_id: 1,
        key_code: Some(KeyCode::new(28)),
        key_state: Some(KeyState::Pressed),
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

#[test]
fn android_handler_constructs_without_hardware() {
    // Construction must not require /dev/uinput.
    let _handler = AndroidInputHandler::new().expect("handler construction is infallible");
    assert!(!AndroidInputHandler::new().unwrap().is_created());
}

#[test]
fn inject_without_device_returns_device_not_found() {
    let handler = AndroidInputHandler::new().unwrap();
    let err = handler.inject_event(&minimal_key_event()).unwrap_err();
    assert!(
        matches!(err, InputBridgeError::DeviceNotFound(_)),
        "expected DeviceNotFound, got {err:?}"
    );
}

#[test]
fn uinput_lifecycle_create_destroy() {
    skip_if_no_uinput();
    if !uinput_available() {
        return; // explicitly skipped, not a pass
    }

    let mut handler = AndroidInputHandler::new().unwrap();
    assert!(!handler.is_created());

    handler
        .create_device()
        .expect("uinput device creation should succeed");
    assert!(handler.is_created());

    // Releasing nothing pressed must succeed.
    handler
        .release_pressed()
        .expect("release_pressed with no pressed keys");

    handler
        .destroy_device()
        .expect("uinput device destruction should succeed");
    assert!(!handler.is_created());

    // Drop should not panic after destroy.
    drop(handler);
}

#[test]
fn release_pressed_without_device_is_device_not_found() {
    skip_if_no_uinput();
    if !uinput_available() {
        return;
    }

    let handler = AndroidInputHandler::new().unwrap();
    let err = handler.release_pressed().unwrap_err();
    assert!(
        matches!(err, InputBridgeError::DeviceNotFound(_)),
        "expected DeviceNotFound, got {err:?}"
    );
}

#[test]
fn write_input_event_through_uinput() {
    // Opt-in: actually writes events to the host input subsystem through the
    // controlled virtual device. Only run with MAI_INPUT_TEST_UINPUT_WRITE=1.
    if std::env::var("MAI_INPUT_TEST_UINPUT_WRITE").is_err() {
        eprintln!("skip: MAI_INPUT_TEST_UINPUT_WRITE not set (event write opt-in)");
        return;
    }
    skip_if_no_uinput();
    if !uinput_available() {
        return;
    }

    let mut handler = AndroidInputHandler::new().unwrap();
    handler
        .create_device()
        .expect("uinput device creation should succeed");

    // Press then release KEY_ENTER through the virtual device.
    let mut press = minimal_key_event();
    handler
        .inject_event(&press)
        .expect("key press write should succeed");
    press.event_type = InputEventType::KeyRelease;
    press.key_state = Some(KeyState::Released);
    handler
        .inject_event(&press)
        .expect("key release write should succeed");

    handler
        .destroy_device()
        .expect("uinput device destruction should succeed");
}
