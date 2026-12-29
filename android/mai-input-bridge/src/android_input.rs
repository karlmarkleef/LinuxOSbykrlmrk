//! Android input injection for MAI Input Bridge
//!
//! Real Linux uinput backend for injecting Android input events into the
//! Linux input subsystem through a virtual input device.
//!
//! The uinput device lifecycle follows the modern kernel interface:
//!   1. open /dev/uinput (O_RDWR | O_CLOEXEC)
//!   2. UI_SET_EVBIT / UI_SET_KEYBIT / UI_SET_RELBIT / UI_SET_ABSBIT ioctls
//!   3. UI_ABS_SETUP for absolute axes
//!   4. UI_DEV_SETUP ioctl (struct uinput_setup)
//!   5. UI_DEV_CREATE ioctl -> kernel creates the device
//!   6. write(struct input_event) to inject events
//!   7. UI_DEV_DESTROY ioctl + OwnedFd-based close on drop (RAII)
//!
//! No shell commands are used to simulate input, no fake device handles are
//! created, and no synthetic host input is injected outside of tests which
//! use controlled virtual devices.

use crate::{
    ButtonState, InputBridgeError, InputEvent, InputEventType, KeyState, PointerAxis, PointerButton,
};
use libc::{c_int, c_void, timeval};
use nix::fcntl::{OFlag, open};
use nix::sys::stat::Mode;
use std::collections::HashSet;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::path::Path;
use std::sync::Mutex;
use tracing::{debug, info, warn};

/// ioctl direction bits (Linux kernel `asm/ioctl.h` encoding).
const DIR_NONE: u32 = 0;
const DIR_WRITE: u32 = 1;

/// Linux kernel ioctl command encoding:
///   nr   : bits [0:7]
///   type : bits [8:15]
///   size : bits [16:29]
///   dir  : bits [30:31]
const fn ioctl_cmd(dir: u32, ty: u32, nr: u32, size: u32) -> libc::c_ulong {
    ((dir as libc::c_ulong & 0x3) << 30)
        | ((ty as libc::c_ulong & 0xff) << 8)
        | (nr as libc::c_ulong & 0xff)
        | ((size as libc::c_ulong & 0x3fff) << 16)
}

/// Uinput ioctl base character.
///
/// Must match `UINPUT_IOCTL_BASE` from `<linux/uinput.h>`, which is the
/// uppercase `'U'` (0x55). The lowercase `'u'` (0x75) produces ioctl
/// numbers outside the driver's ioctl space, so every uinput ioctl is
/// rejected with `EINVAL` (this was the root cause of the
/// `uinput ioctl set_bit failed: Invalid argument (os error 22)`
/// failure in M4.18.9F.1).
const UINPUT_IOCTL_BASE: u32 = b'U' as u32;

/// UI_SET_EVBIT   = _IOW('u', 100, int)
const UI_SET_EVBIT: libc::c_ulong = ioctl_cmd(
    DIR_WRITE,
    UINPUT_IOCTL_BASE,
    100,
    std::mem::size_of::<c_int>() as u32,
);
/// UI_SET_KEYBIT  = _IOW('u', 101, int)
const UI_SET_KEYBIT: libc::c_ulong = ioctl_cmd(
    DIR_WRITE,
    UINPUT_IOCTL_BASE,
    101,
    std::mem::size_of::<c_int>() as u32,
);
/// UI_SET_RELBIT  = _IOW('u', 102, int)
const UI_SET_RELBIT: libc::c_ulong = ioctl_cmd(
    DIR_WRITE,
    UINPUT_IOCTL_BASE,
    102,
    std::mem::size_of::<c_int>() as u32,
);
/// UI_SET_ABSBIT  = _IOW('u', 103, int)
const UI_SET_ABSBIT: libc::c_ulong = ioctl_cmd(
    DIR_WRITE,
    UINPUT_IOCTL_BASE,
    103,
    std::mem::size_of::<c_int>() as u32,
);
/// UI_DEV_SETUP   = _IOW('u', 3, struct uinput_setup)
const UI_DEV_SETUP: libc::c_ulong = ioctl_cmd(
    DIR_WRITE,
    UINPUT_IOCTL_BASE,
    3,
    std::mem::size_of::<libc::uinput_setup>() as u32,
);
/// UI_ABS_SETUP   = _IOW('u', 4, struct uinput_abs_setup)
const UI_ABS_SETUP: libc::c_ulong = ioctl_cmd(
    DIR_WRITE,
    UINPUT_IOCTL_BASE,
    4,
    std::mem::size_of::<libc::uinput_abs_setup>() as u32,
);
/// UI_DEV_CREATE  = _IO('u', 1)   (no argument)
const UI_DEV_CREATE: libc::c_ulong = ioctl_cmd(DIR_NONE, UINPUT_IOCTL_BASE, 1, 0);
/// UI_DEV_DESTROY = _IO('u', 2)   (no argument)
const UI_DEV_DESTROY: libc::c_ulong = ioctl_cmd(DIR_NONE, UINPUT_IOCTL_BASE, 2, 0);

/// Maximum device name length (matches `UINPUT_MAX_NAME_SIZE`).
const UINPUT_MAX_NAME_SIZE: usize = 80;

// ---------------------------------------------------------------------------
// evdev constants (from <linux/input.h> / <linux/input-event-codes.h>)
// ---------------------------------------------------------------------------

/// Bus type for virtual input devices (`<linux/uapi>/input.h`: BUS_VIRTUAL).
const BUS_VIRTUAL: u16 = 0x06;

/// Event types
const EV_SYN: u16 = 0x00;
const EV_KEY: u16 = 0x01;
const EV_REL: u16 = 0x02;
const EV_ABS: u16 = 0x03;

/// Synchronization report
const SYN_REPORT: u16 = 0;

/// Buttons / keys
const BTN_LEFT: u16 = 0x110;
const BTN_RIGHT: u16 = 0x111;
const BTN_MIDDLE: u16 = 0x112;
const BTN_TOUCH: u16 = 0x14a;

/// Relative axes
const REL_X: u16 = 0x00;
const REL_Y: u16 = 0x01;
const REL_WHEEL: u16 = 0x08;

/// Absolute axes
const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
const ABS_MT_SLOT: u16 = 0x2f;
const ABS_MT_TRACKING_ID: u16 = 0x39;
const ABS_MT_POSITION_X: u16 = 0x35;
const ABS_MT_POSITION_Y: u16 = 0x36;

/// Mirror of the kernel `struct input_event`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct LinuxInputEvent {
    pub time: timeval,
    pub event_type: u16,
    pub code: u16,
    pub value: i32,
}

impl LinuxInputEvent {
    pub fn new(event_type: u16, code: u16, value: i32) -> Self {
        Self {
            time: timeval {
                tv_sec: 0,
                tv_usec: 0,
            },
            event_type,
            code,
            value,
        }
    }
}

/// Keys and buttons currently reported as pressed to the kernel, so they can
/// be released on shutdown or device disconnection.
struct PressedState {
    keys: HashSet<u16>,
    buttons: HashSet<u16>,
}

/// Real uinput-backed Android input handler.
///
/// Owns an `OwnedFd` (RAII) to `/dev/uinput` and the lifetime of the created
/// virtual device. Dropping the handler destroys the device and closes the fd.
pub struct AndroidInputHandler {
    device_fd: Option<OwnedFd>,
    device_name: String,
    created: bool,
    pressed: Mutex<PressedState>,
}

impl AndroidInputHandler {
    pub fn new() -> Result<Self, InputBridgeError> {
        Ok(Self {
            device_fd: None,
            device_name: "MAI-Input".to_string(),
            created: false,
            pressed: Mutex::new(PressedState {
                keys: HashSet::new(),
                buttons: HashSet::new(),
            }),
        })
    }

    /// Returns `true` once a virtual device has been successfully created.
    pub fn is_created(&self) -> bool {
        self.created
    }

    /// Open the uinput device node (idempotent).
    pub fn open_device(&mut self) -> Result<RawFd, InputBridgeError> {
        if let Some(fd) = self.device_fd.as_ref() {
            return Ok(fd.as_raw_fd());
        }

        let path = Path::new("/dev/uinput");
        if !path.exists() {
            return Err(InputBridgeError::DeviceNotFound(
                "uinput device node /dev/uinput not found (is the `uinput` kernel module loaded?)"
                    .to_string(),
            ));
        }

        let raw = open(
            path,
            OFlag::O_RDWR | OFlag::O_CLOEXEC,
            Mode::S_IRUSR | Mode::S_IWUSR,
        )
        .map_err(|e| {
            InputBridgeError::PermissionDenied(format!("failed to open /dev/uinput: {e}"))
        })?;

        // SAFETY: `open` returned a valid fd; OwnedFd takes ownership and closes it on drop.
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        info!("Opened uinput device node: {:?}", path);
        self.device_fd = Some(fd);
        Ok(raw)
    }

    /// Create a virtual input device advertising keyboard, pointer and touch
    /// capabilities.
    pub fn create_device(&mut self) -> Result<(), InputBridgeError> {
        let fd = self.open_device()?;

        // Event types this device can emit.
        for &evbit in &[EV_KEY, EV_REL, EV_ABS, EV_SYN] {
            set_bit(fd, UI_SET_EVBIT, evbit as c_int)?;
        }

        // Keyboard keys we expose (a sane, deterministic subset of evdev).
        for &key in &[
            1, 28, 57, 14, 15, 58, 42, 54, 29, 97, 56, 100, 125, 126, // modifiers / nav
            2, 3, 4, 5, 6, 7, 8, 9, 10, 11, // digits 1-0
            16, 17, 18, 19, 20, 21, 22, 23, 24, 25, // Q-P
            30, 31, 32, 33, 34, 35, 36, 37, 38, // A-L
            39, 74, 40, 75, 41, 68, // punctuation / grave
            44, 45, 46, // comma, period, slash
            59, 60, 61, 62, 63, 64, 65, 66, 67, 68, // F1-F10
            87, 88, // F11, F12
        ] {
            set_bit(fd, UI_SET_KEYBIT, key as c_int)?;
        }

        // Pointer buttons.
        for &btn in &[BTN_LEFT, BTN_RIGHT, BTN_MIDDLE, BTN_TOUCH] {
            set_bit(fd, UI_SET_KEYBIT, btn as c_int)?;
        }

        // Relative axes: pointer motion + scroll.
        for &rel in &[REL_X, REL_Y, REL_WHEEL] {
            set_bit(fd, UI_SET_RELBIT, rel as c_int)?;
        }

        // Absolute axes: multi-touch.
        for &abs_code in &[
            ABS_X,
            ABS_Y,
            ABS_MT_SLOT,
            ABS_MT_TRACKING_ID,
            ABS_MT_POSITION_X,
            ABS_MT_POSITION_Y,
        ] {
            set_bit(fd, UI_SET_ABSBIT, abs_code as c_int)?;
        }

        // Absolute axis ranges.
        let absinfo = libc::input_absinfo {
            value: 0,
            minimum: 0,
            maximum: 4096,
            fuzz: 0,
            flat: 0,
            resolution: 0,
        };
        for &code in &[ABS_X, ABS_Y, ABS_MT_POSITION_X, ABS_MT_POSITION_Y] {
            setup_abs(fd, code, &absinfo)?;
        }
        let slot_info = libc::input_absinfo {
            value: 0,
            minimum: 0,
            maximum: 15,
            fuzz: 0,
            flat: 0,
            resolution: 0,
        };
        setup_abs(fd, ABS_MT_SLOT, &slot_info)?;
        let tracking_info = libc::input_absinfo {
            value: -1,
            minimum: -1,
            maximum: 65535,
            fuzz: 0,
            flat: 0,
            resolution: 0,
        };
        setup_abs(fd, ABS_MT_TRACKING_ID, &tracking_info)?;

        // Device identity + name.
        let mut setup = unsafe { std::mem::zeroed::<libc::uinput_setup>() };
        setup.id = libc::input_id {
            bustype: BUS_VIRTUAL,
            vendor: 0x1D6B, // Linux Foundation
            product: 0x0001,
            version: 1,
        };
        let name_bytes = self.device_name.as_bytes();
        let len = name_bytes.len().min(UINPUT_MAX_NAME_SIZE - 1);
        let name_i8: Vec<i8> = name_bytes[..len].iter().map(|b| *b as i8).collect();
        setup.name[..len].copy_from_slice(&name_i8);
        setup.name[len] = 0; // NUL-terminate
        setup.ff_effects_max = 0;

        ioctl_write_ptr(fd, UI_DEV_SETUP, &setup)?;
        ioctl_none(fd, UI_DEV_CREATE)?;

        self.created = true;
        info!("Created uinput virtual device '{}'", self.device_name);
        Ok(())
    }

    /// Translate and inject a single [`InputEvent`] into the uinput device.
    ///
    /// Each logical event may produce one or more `struct input_event` writes,
    /// terminated by an `EV_SYN / SYN_REPORT` so the consumer observes the
    /// batch atomically.
    pub fn inject_event(&self, event: &InputEvent) -> Result<(), InputBridgeError> {
        let fd = self
            .device_fd
            .as_ref()
            .ok_or_else(|| InputBridgeError::DeviceNotFound("uinput device not open".to_string()))?
            .as_raw_fd();

        let mut events: Vec<LinuxInputEvent> = Vec::new();

        match event.event_type {
            InputEventType::KeyPress | InputEventType::KeyRelease => {
                let code = event.key_code.map(|k| k.code()).ok_or_else(|| {
                    InputBridgeError::InvalidKeycode("key event missing keycode".to_string())
                })? as u16;
                let value = if event.key_state == Some(KeyState::Pressed) {
                    1i32
                } else {
                    0
                };
                events.push(LinuxInputEvent::new(EV_KEY, code, value));

                let mut pressed = self.pressed.lock().map_err(|_| {
                    InputBridgeError::Internal("pressed state mutex poisoned".to_string())
                })?;
                if event.key_state == Some(KeyState::Pressed) {
                    pressed.keys.insert(code);
                } else {
                    pressed.keys.remove(&code);
                }
            }
            InputEventType::PointerButtonPress | InputEventType::PointerButtonRelease => {
                let btn = event.pointer_button.ok_or_else(|| {
                    InputBridgeError::UnsupportedEvent(
                        "pointer button event missing button".to_string(),
                    )
                })?;
                let code = button_code(btn);
                let value = if event.pointer_button_state == Some(ButtonState::Pressed) {
                    1i32
                } else {
                    0
                };
                events.push(LinuxInputEvent::new(EV_KEY, code, value));

                let mut pressed = self.pressed.lock().map_err(|_| {
                    InputBridgeError::Internal("pressed state mutex poisoned".to_string())
                })?;
                if value == 1 {
                    pressed.buttons.insert(code);
                } else {
                    pressed.buttons.remove(&code);
                }
            }
            InputEventType::PointerMotion => {
                let x = event.pointer_x.unwrap_or(0.0) as i32;
                let y = event.pointer_y.unwrap_or(0.0) as i32;
                if x != 0 {
                    events.push(LinuxInputEvent::new(EV_REL, REL_X, x));
                }
                if y != 0 {
                    events.push(LinuxInputEvent::new(EV_REL, REL_Y, y));
                }
            }
            InputEventType::PointerAxis => {
                let value = event.axis_value.unwrap_or(0.0) as i32;
                let axis = match event.axis {
                    Some(PointerAxis::Vertical) | Some(PointerAxis::Horizontal) => REL_WHEEL,
                    None => REL_WHEEL,
                };
                events.push(LinuxInputEvent::new(EV_REL, axis, value));
            }
            InputEventType::TouchDown | InputEventType::TouchUp | InputEventType::TouchMotion => {
                let slot = event.touch_id.unwrap_or(0);
                events.push(LinuxInputEvent::new(EV_ABS, ABS_MT_SLOT, slot));
                match event.event_type {
                    InputEventType::TouchDown => {
                        events.push(LinuxInputEvent::new(EV_ABS, ABS_MT_TRACKING_ID, slot));
                    }
                    InputEventType::TouchUp => {
                        events.push(LinuxInputEvent::new(EV_ABS, ABS_MT_TRACKING_ID, -1));
                    }
                    InputEventType::TouchMotion => {}
                    _ => {}
                }
                if let (Some(x), Some(y)) = (event.touch_x, event.touch_y) {
                    events.push(LinuxInputEvent::new(EV_ABS, ABS_MT_POSITION_X, x as i32));
                    events.push(LinuxInputEvent::new(EV_ABS, ABS_MT_POSITION_Y, y as i32));
                }
                if event.event_type == InputEventType::TouchDown {
                    events.push(LinuxInputEvent::new(EV_KEY, BTN_TOUCH, 1));
                } else if event.event_type == InputEventType::TouchUp {
                    events.push(LinuxInputEvent::new(EV_KEY, BTN_TOUCH, 0));
                }
            }
            InputEventType::TouchCancel => {
                let slot = event.touch_id.unwrap_or(0);
                events.push(LinuxInputEvent::new(EV_ABS, ABS_MT_SLOT, slot));
                events.push(LinuxInputEvent::new(EV_ABS, ABS_MT_TRACKING_ID, -1));
                events.push(LinuxInputEvent::new(EV_KEY, BTN_TOUCH, 0));
            }
            _ => {
                // Gestures are not expressible as a single uinput event; do not
                // fabricate input. Return success so the caller can continue.
                return Ok(());
            }
        }

        events.push(LinuxInputEvent::new(EV_SYN, SYN_REPORT, 0));
        write_events(fd, &events)?;
        Ok(())
    }

    /// Release every key and button currently marked as pressed, then clear
    /// the tracked state. Used on shutdown and device disconnection.
    pub fn release_pressed(&self) -> Result<(), InputBridgeError> {
        let fd = self
            .device_fd
            .as_ref()
            .ok_or_else(|| InputBridgeError::DeviceNotFound("uinput device not open".to_string()))?
            .as_raw_fd();

        let pressed = self
            .pressed
            .lock()
            .map_err(|_| InputBridgeError::Internal("pressed state mutex poisoned".to_string()))?;
        let mut events: Vec<LinuxInputEvent> = Vec::new();
        for &key in &pressed.keys {
            events.push(LinuxInputEvent::new(EV_KEY, key, 0));
        }
        for &btn in &pressed.buttons {
            events.push(LinuxInputEvent::new(EV_KEY, btn, 0));
        }
        drop(pressed);

        if events.is_empty() {
            return Ok(());
        }
        events.push(LinuxInputEvent::new(EV_SYN, SYN_REPORT, 0));
        write_events(fd, &events)?;

        let mut pressed = self
            .pressed
            .lock()
            .map_err(|_| InputBridgeError::Internal("pressed state mutex poisoned".to_string()))?;
        pressed.keys.clear();
        pressed.buttons.clear();
        Ok(())
    }

    /// Destroy the virtual input device (`UI_DEV_DESTROY`).
    pub fn destroy_device(&mut self) -> Result<(), InputBridgeError> {
        if !self.created {
            return Ok(());
        }
        let fd = self
            .device_fd
            .as_ref()
            .ok_or_else(|| InputBridgeError::DeviceNotFound("uinput device not open".to_string()))?
            .as_raw_fd();

        // Best-effort release of anything still pressed before destroying.
        let _ = self.release_pressed();

        if let Err(e) = ioctl_none(fd, UI_DEV_DESTROY) {
            warn!("uinput UI_DEV_DESTROY failed: {e}");
        }
        self.created = false;
        info!("Destroyed uinput virtual device '{}'", self.device_name);
        Ok(())
    }
}

impl Drop for AndroidInputHandler {
    fn drop(&mut self) {
        if let Some(fd) = &self.device_fd {
            let raw = fd.as_raw_fd();
            if self.created {
                let _ = ioctl_none(raw, UI_DEV_DESTROY);
            }
            // `OwnedFd` closes the fd automatically when it drops.
        }
    }
}

impl Default for AndroidInputHandler {
    fn default() -> Self {
        Self::new().expect("AndroidInputHandler::new is infallible")
    }
}

// ---------------------------------------------------------------------------
// Low-level ioctl / write helpers
// ---------------------------------------------------------------------------

fn set_bit(fd: RawFd, request: libc::c_ulong, bit: c_int) -> Result<(), InputBridgeError> {
    let ret = unsafe { libc::ioctl(fd, request, bit) };
    ioctl_result(ret, "set_bit")
}

fn setup_abs(fd: RawFd, code: u16, absinfo: &libc::input_absinfo) -> Result<(), InputBridgeError> {
    let req = libc::uinput_abs_setup {
        code,
        absinfo: *absinfo,
    };
    let ret = unsafe {
        libc::ioctl(
            fd,
            UI_ABS_SETUP,
            &req as *const libc::uinput_abs_setup as *const c_void,
        )
    };
    ioctl_result(ret, "UI_ABS_SETUP")
}

fn ioctl_write_ptr<T>(fd: RawFd, request: libc::c_ulong, arg: &T) -> Result<(), InputBridgeError> {
    let ret = unsafe { libc::ioctl(fd, request, arg as *const T as *const c_void) };
    ioctl_result(ret, "ioctl_write_ptr")
}

fn ioctl_none(fd: RawFd, request: libc::c_ulong) -> Result<(), InputBridgeError> {
    let ret = unsafe { libc::ioctl(fd, request) };
    ioctl_result(ret, "ioctl_none")
}

fn ioctl_result(ret: c_int, op: &'static str) -> Result<(), InputBridgeError> {
    if ret < 0 {
        let e = std::io::Error::last_os_error();
        Err(InputBridgeError::DeviceInitializationFailed(format!(
            "uinput ioctl {op} failed: {e}"
        )))
    } else {
        Ok(())
    }
}

fn write_events(fd: RawFd, events: &[LinuxInputEvent]) -> Result<(), InputBridgeError> {
    for event in events {
        let ret = unsafe {
            libc::write(
                fd,
                event as *const LinuxInputEvent as *const c_void,
                std::mem::size_of::<LinuxInputEvent>(),
            )
        };
        if ret < 0 {
            let e = std::io::Error::last_os_error();
            return Err(InputBridgeError::EventWriteFailed(format!(
                "failed to write uinput event: {e}"
            )));
        }
        debug!(
            "wrote uinput event type={} code={} value={}",
            event.event_type, event.code, event.value
        );
    }
    Ok(())
}

/// Map a [`PointerButton`] to its evdev code.
fn button_code(button: PointerButton) -> u16 {
    match button {
        PointerButton::Left => BTN_LEFT,
        PointerButton::Right => BTN_RIGHT,
        PointerButton::Middle => BTN_MIDDLE,
        PointerButton::Side => 0x113,    // BTN_SIDE
        PointerButton::Extra => 0x114,   // BTN_EXTRA
        PointerButton::Forward => 0x115, // BTN_FORWARD
        PointerButton::Back => 0x116,    // BTN_BACK
        PointerButton::Task => 0x117,    // BTN_TASK
    }
}

// ---------------------------------------------------------------------------
// Regression tests (M4.18.9F.1)
//
// The root cause of the `uinput ioctl set_bit failed: Invalid argument (os
// error 22)` failure was the ioctl base character: it was lowercase
// `'u'` (0x75) while the kernel UAPI requires uppercase `'U'` (0x55).
// These tests pin the encoding of every uinput ioctl command against the
// values computed from the UAPI definitions.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// `UINPUT_IOCTL_BASE` must be `'U'` (0x55), per `<linux/uinput.h>`.
    #[test]
    fn uinput_ioctl_base_matches_uapi() {
        assert_eq!(UINPUT_IOCTL_BASE, b'U' as u32);
    }

    /// `UI_SET_EVBIT = _IOW('U', 100, int)`, etc.
    #[test]
    fn set_bit_ioctl_encodings_match_uapi() {
        // _IOW('U', 100, int): dir=write(1), size=4, type='U', nr=100
        assert_eq!(UI_SET_EVBIT, 0x4004_5564);
        // _IOW('U', 101, int)
        assert_eq!(UI_SET_KEYBIT, 0x4004_5565);
        // _IOW('U', 102, int)
        assert_eq!(UI_SET_RELBIT, 0x4004_5566);
        // _IOW('U', 103, int)
        assert_eq!(UI_SET_ABSBIT, 0x4004_5567);
    }

    /// `UI_DEV_CREATE = _IO('U', 1)` and `UI_DEV_DESTROY = _IO('U', 2)`.
    #[test]
    fn device_create_destroy_ioctl_encodings_match_uapi() {
        assert_eq!(UI_DEV_CREATE, 0x5501);
        assert_eq!(UI_DEV_DESTROY, 0x5502);
    }

    /// `UI_DEV_SETUP = _IOW('U', 3, struct uinput_setup)`;
    /// `struct uinput_setup` is 92 bytes (input_id 8 + name[80] + ff_effects_max 4).
    #[test]
    fn dev_setup_ioctl_encoding_matches_uapi() {
        assert_eq!(UI_DEV_SETUP, 0x405C_5503);
        assert_eq!(std::mem::size_of::<libc::uinput_setup>(), 92);
    }

    /// `UI_ABS_SETUP = _IOW('U', 4, struct uinput_abs_setup)`;
    /// `struct uinput_abs_setup` is 28 bytes (code:2 + padding:2 + absinfo:24).
    #[test]
    fn abs_setup_ioctl_encoding_matches_uapi() {
        assert_eq!(UI_ABS_SETUP, 0x401C_5504);
        assert_eq!(std::mem::size_of::<libc::uinput_abs_setup>(), 28);
    }

    /// `BUS_VIRTUAL = 0x06` (from `<linux/uapi>/input.h`).
    #[test]
    fn bus_virtual_constant_is_correct() {
        assert_eq!(BUS_VIRTUAL, 0x06);
    }
}
