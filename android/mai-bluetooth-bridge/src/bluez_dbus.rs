//! Real BlueZ D-Bus backend using `gdbus` with zero external crate dependencies.
//!
//! Honors `DBUS_SYSTEM_BUS_ADDRESS` automatically (via `gdbus --system`), never
//! invokes a shell, validates all MAC addresses / object paths / UUIDs strictly,
//! enforces wall-clock timeouts without pipe deadlocks, retries only read-only
//! `GetManagedObjects` on transient transport errors, and parses GVariant
//! `ObjectManager.GetManagedObjects` output into typed BlueZ structures.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use crate::{
    BluetoothAdapter, BluetoothBackend, BluetoothDevice, BluetoothError, BluetoothTransport,
    ConnectionState, DiscoveryTransport, GattCharacteristic, GattDescriptor, GattService,
};

const BLUEZ_BUS_NAME: &str = "org.bluez";
const OBJECT_MANAGER_IFACE: &str = "org.freedesktop.DBus.ObjectManager";
const ADAPTER_IFACE: &str = "org.bluez.Adapter1";
const DEVICE_IFACE: &str = "org.bluez.Device1";
const GATT_MANAGER_IFACE: &str = "org.bluez.GattManager1";
const LE_ADV_MANAGER_IFACE: &str = "org.bluez.LEAdvertisingManager1";
const GATT_SERVICE_IFACE: &str = "org.bluez.GattService1";
const GATT_CHAR_IFACE: &str = "org.bluez.GattCharacteristic1";
const GATT_DESC_IFACE: &str = "org.bluez.GattDescriptor1";
const AGENT_MANAGER_IFACE: &str = "org.bluez.AgentManager1";

const MAX_GVARIANT_DEPTH: usize = 64;

/// Well-known Classic BR/EDR service UUID prefixes (16-bit short form in base UUID).
const CLASSIC_UUID_PREFIXES: &[&str] = &[
    "00001101-", // SPP
    "00001108-", // HSP
    "0000110a-", // A2DP Source
    "0000110b-", // A2DP Sink
    "0000110c-", // AVRCP Target
    "0000110e-", // AVRCP Controller
    "00001112-", // HSP AG
    "0000111e-", // HFP
    "0000111f-", // HFP AG
    "00001124-", // HID
];

/// Well-known GATT / BLE service UUID prefixes.
const BLE_UUID_PREFIXES: &[&str] = &[
    "00001800-", // Generic Access
    "00001801-", // Generic Attribute
    "0000180a-", // Device Information
    "0000180d-", // Heart Rate
    "0000180f-", // Battery Service
    "00001812-", // HID over GATT
];

/// Runtime health snapshot for the host BlueZ D-Bus stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluezHealth {
    pub gdbus_available: bool,
    pub dbus_reachable: bool,
    pub bluez_owned: bool,
    pub adapter_present: bool,
    pub adapter_powered: bool,
    pub agent_manager_available: bool,
    pub gatt_manager_available: bool,
    pub supports_classic: bool,
    pub supports_ble: bool,
    pub error: Option<String>,
}

/// Configuration for [`BluezDbusBackend`].
#[derive(Debug, Clone)]
pub struct BluezDbusConfig {
    /// Path or binary name for `gdbus`.
    pub gdbus_bin: PathBuf,
    /// Optional `bluetoothctl` binary for persistent radio-dwell scanning
    /// (`bluetoothctl --timeout <secs> scan on|le|bredr`, executed directly without a shell).
    pub bluetoothctl_bin: Option<PathBuf>,
    /// Optional explicit adapter object path (e.g., `/org/bluez/hci0`).
    pub adapter_path: Option<String>,
    /// Per-call timeout enforced both via `--timeout` and wall-clock kill.
    pub timeout: Duration,
    /// Number of retries on transient D-Bus transport disconnects (read-only `GetManagedObjects` only).
    pub max_retries: u32,
    /// Require Classic / DualMode devices to be paired or bonded before `Device1.Connect`.
    /// Unpaired BLE-only devices are allowed to connect directly.
    pub require_paired_before_connect: bool,
}

impl Default for BluezDbusConfig {
    fn default() -> Self {
        Self {
            gdbus_bin: PathBuf::from("gdbus"),
            bluetoothctl_bin: None,
            adapter_path: None,
            timeout: Duration::from_secs(10),
            max_retries: 2,
            require_paired_before_connect: true,
        }
    }
}

/// Strict validation of a Bluetooth MAC address (`AA:BB:CC:DD:EE:FF`).
pub fn validate_mac_address(addr: &str) -> Result<String, BluetoothError> {
    let trimmed = addr.trim();
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() != 6
        || !parts
            .iter()
            .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(BluetoothError::InvalidState(format!(
            "invalid Bluetooth MAC address: {trimmed}"
        )));
    }
    Ok(trimmed.to_ascii_uppercase())
}

/// Strict validation of a BlueZ D-Bus object path.
pub fn validate_object_path(path: &str) -> Result<&str, BluetoothError> {
    let valid_prefix = path == "/org/bluez" || path.starts_with("/org/bluez/");
    if !valid_prefix
        || path.ends_with('/')
        || path.contains("..")
        || path.contains("//")
        || !path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'/' || b == b'_')
    {
        return Err(BluetoothError::InvalidState(format!(
            "invalid BlueZ object path: {path}"
        )));
    }
    Ok(path)
}

/// Strict validation of a Bluetooth UUID string (4-hex, 8-hex, or 8-4-4-4-12).
pub fn validate_uuid(uuid: &str) -> Result<String, BluetoothError> {
    let trimmed = uuid.trim();
    let b = trimmed.as_bytes();
    let valid = match b.len() {
        4 | 8 => b.iter().all(u8::is_ascii_hexdigit),
        36 => {
            b[8] == b'-'
                && b[13] == b'-'
                && b[18] == b'-'
                && b[23] == b'-'
                && b.iter()
                    .enumerate()
                    .all(|(i, c)| matches!(i, 8 | 13 | 18 | 23) || c.is_ascii_hexdigit())
        }
        _ => false,
    };
    if !valid {
        return Err(BluetoothError::InvalidState(format!(
            "invalid Bluetooth UUID: {trimmed}"
        )));
    }
    Ok(trimmed.to_ascii_lowercase())
}

/// Minimal GVariant value representation sufficient for BlueZ `ObjectManager` output.
#[derive(Debug, Clone, PartialEq)]
enum GVariant {
    Str(String),
    Bool(bool),
    Int(i64),
    Bytes(Vec<u8>),
    Array(Vec<GVariant>),
    Dict(BTreeMap<String, GVariant>),
    Other(String),
}

impl GVariant {
    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(n) => Some(*n),
            _ => None,
        }
    }

    fn as_dict(&self) -> Option<&BTreeMap<String, GVariant>> {
        match self {
            Self::Dict(d) => Some(d),
            _ => None,
        }
    }

    fn as_string_vec(&self) -> Vec<String> {
        match self {
            Self::Array(items) => items
                .iter()
                .filter_map(|i| i.as_str().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Convert a scalar GVariant dict key (string, integer, boolean, etc.) into a map key string.
    fn into_key_string(self) -> Result<String, BluetoothError> {
        match self {
            Self::Str(s) => Ok(s),
            Self::Int(n) => Ok(n.to_string()),
            Self::Bool(b) => Ok(b.to_string()),
            Self::Other(s) => Ok(s),
            Self::Bytes(_) | Self::Array(_) | Self::Dict(_) => Err(BluetoothError::InvalidState(
                "composite key in GVariant dict is unsupported".to_string(),
            )),
        }
    }
}

struct GVariantParser<'a> {
    input: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> GVariantParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input: input.as_bytes(),
            pos: 0,
            depth: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.input.len() && self.input[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.input.get(self.pos).copied()
    }

    fn starts_with(&self, s: &str) -> bool {
        self.input[self.pos..].starts_with(s.as_bytes())
    }

    fn consume_keyword(&mut self, kw: &str) -> bool {
        let kb = kw.as_bytes();
        if self.input[self.pos..].starts_with(kb)
            && self
                .input
                .get(self.pos + kb.len())
                .is_some_and(u8::is_ascii_whitespace)
        {
            self.pos += kb.len();
            self.skip_ws();
            true
        } else {
            false
        }
    }

    fn skip_type_annotation(&mut self) {
        self.skip_ws();
        if self.peek() == Some(b'@') {
            self.pos += 1;
            while self.pos < self.input.len() && !self.input[self.pos].is_ascii_whitespace() {
                self.pos += 1;
            }
            self.skip_ws();
        }
    }

    fn read_hex_u32(&mut self, digits: usize) -> Result<u32, BluetoothError> {
        if self.pos + digits > self.input.len() {
            return Err(BluetoothError::InvalidState(
                "truncated hex escape in GVariant string".to_string(),
            ));
        }
        let slice = &self.input[self.pos..self.pos + digits];
        let hex_str = std::str::from_utf8(slice).map_err(|_| {
            BluetoothError::InvalidState("invalid hex escape in GVariant string".to_string())
        })?;
        let val = u32::from_str_radix(hex_str, 16).map_err(|_| {
            BluetoothError::InvalidState("invalid hex escape in GVariant string".to_string())
        })?;
        self.pos += digits;
        Ok(val)
    }

    fn parse_quoted_bytes(&mut self, quote: u8) -> Result<Vec<u8>, BluetoothError> {
        if self.peek() != Some(quote) {
            return Err(BluetoothError::InvalidState(
                "expected quoted string in GVariant".to_string(),
            ));
        }
        self.pos += 1;
        let mut out = Vec::new();
        while self.pos < self.input.len() {
            let b = self.input[self.pos];
            self.pos += 1;
            if b == quote {
                return Ok(out);
            }
            if b == b'\\' {
                if self.pos >= self.input.len() {
                    return Err(BluetoothError::InvalidState(
                        "unterminated escape in GVariant string".to_string(),
                    ));
                }
                let esc = self.input[self.pos];
                self.pos += 1;
                match esc {
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'a' => out.push(0x07),
                    b'b' => out.push(0x08),
                    b'f' => out.push(0x0c),
                    b'v' => out.push(0x0b),
                    b'\\' => out.push(b'\\'),
                    b'\'' => out.push(b'\''),
                    b'"' => out.push(b'"'),
                    b'0'..=b'7' => {
                        let mut val = u32::from(esc - b'0');
                        for _ in 0..2 {
                            if let Some(d @ b'0'..=b'7') = self.peek() {
                                self.pos += 1;
                                val = val * 8 + u32::from(d - b'0');
                            } else {
                                break;
                            }
                        }
                        if val > 0xff {
                            return Err(BluetoothError::InvalidState(
                                "octal escape out of range in GVariant string".to_string(),
                            ));
                        }
                        out.push(val as u8);
                    }
                    b'x' => {
                        let byte = self.read_hex_u32(2)?;
                        out.push(byte as u8);
                    }
                    b'u' => {
                        let code = self.read_hex_u32(4)?;
                        let ch = if (0xD800..=0xDBFF).contains(&code) && self.starts_with("\\u") {
                            self.pos += 2;
                            let low = self.read_hex_u32(4)?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err(BluetoothError::InvalidState(
                                    "invalid UTF-16 surrogate pair in GVariant".to_string(),
                                ));
                            }
                            let combined = 0x10000 + (((code - 0xD800) << 10) | (low - 0xDC00));
                            char::from_u32(combined).ok_or_else(|| {
                                BluetoothError::InvalidState(
                                    "invalid Unicode scalar in GVariant".to_string(),
                                )
                            })?
                        } else {
                            char::from_u32(code).ok_or_else(|| {
                                BluetoothError::InvalidState(
                                    "invalid Unicode escape in GVariant".to_string(),
                                )
                            })?
                        };
                        let mut utf8 = [0u8; 4];
                        out.extend_from_slice(ch.encode_utf8(&mut utf8).as_bytes());
                    }
                    b'U' => {
                        let code = self.read_hex_u32(8)?;
                        let ch = char::from_u32(code).ok_or_else(|| {
                            BluetoothError::InvalidState(
                                "invalid Unicode escape in GVariant".to_string(),
                            )
                        })?;
                        let mut utf8 = [0u8; 4];
                        out.extend_from_slice(ch.encode_utf8(&mut utf8).as_bytes());
                    }
                    other => out.push(other),
                }
            } else {
                out.push(b);
            }
        }
        Err(BluetoothError::InvalidState(
            "unterminated string in GVariant".to_string(),
        ))
    }

    fn parse_quoted(&mut self, quote: u8) -> Result<String, BluetoothError> {
        let bytes = self.parse_quoted_bytes(quote)?;
        Ok(match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
        })
    }

    fn parse_value(&mut self) -> Result<GVariant, BluetoothError> {
        if self.depth >= MAX_GVARIANT_DEPTH {
            return Err(BluetoothError::InvalidState(
                "GVariant nesting depth exceeded".to_string(),
            ));
        }
        self.depth += 1;
        let res = self.parse_value_inner();
        self.depth -= 1;
        res
    }

    fn parse_value_inner(&mut self) -> Result<GVariant, BluetoothError> {
        self.skip_type_annotation();
        if self.starts_with("b'") {
            self.pos += 1;
            return Ok(GVariant::Bytes(self.parse_quoted_bytes(b'\'')?));
        }
        if self.starts_with("b\"") {
            self.pos += 1;
            return Ok(GVariant::Bytes(self.parse_quoted_bytes(b'"')?));
        }
        match self.peek() {
            Some(b'<') => {
                self.pos += 1;
                let inner = self.parse_value()?;
                self.skip_ws();
                if self.peek() != Some(b'>') {
                    return Err(BluetoothError::InvalidState(
                        "expected '>' closing GVariant variant".to_string(),
                    ));
                }
                self.pos += 1;
                Ok(inner)
            }
            Some(b'{') => self.parse_dict(),
            Some(b'[') => self.parse_array(),
            Some(b'\'') => Ok(GVariant::Str(self.parse_quoted(b'\'')?)),
            Some(b'"') => Ok(GVariant::Str(self.parse_quoted(b'"')?)),
            Some(b'(') => {
                self.pos += 1;
                self.skip_ws();
                if self.peek() == Some(b')') {
                    self.pos += 1;
                    return Ok(GVariant::Array(Vec::new()));
                }
                let first = self.parse_value()?;
                self.skip_ws();
                while self.peek() == Some(b',') {
                    self.pos += 1;
                    self.skip_ws();
                    if self.peek() == Some(b')') {
                        break;
                    }
                    let _ = self.parse_value()?;
                    self.skip_ws();
                }
                if self.peek() != Some(b')') {
                    return Err(BluetoothError::InvalidState(
                        "expected ')' closing GVariant tuple".to_string(),
                    ));
                }
                self.pos += 1;
                Ok(first)
            }
            Some(_) => self.parse_atom(),
            None => Err(BluetoothError::InvalidState(
                "unexpected end of GVariant input".to_string(),
            )),
        }
    }

    fn parse_dict(&mut self) -> Result<GVariant, BluetoothError> {
        self.pos += 1; // '{'
        let mut map = BTreeMap::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                break;
            }
            let key = self.parse_value()?.into_key_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(BluetoothError::InvalidState(
                    "expected ':' in GVariant dict".to_string(),
                ));
            }
            self.pos += 1;
            let value = self.parse_value()?;
            map.insert(key, value);
            self.skip_ws();
            if self.peek() == Some(b',') {
                self.pos += 1;
            } else if self.peek() == Some(b'}') {
                self.pos += 1;
                break;
            } else {
                return Err(BluetoothError::InvalidState(
                    "expected ',' or '}' in GVariant dict".to_string(),
                ));
            }
        }
        Ok(GVariant::Dict(map))
    }

    fn parse_array(&mut self) -> Result<GVariant, BluetoothError> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b']') {
                self.pos += 1;
                break;
            }
            items.push(self.parse_value()?);
            self.skip_ws();
            if self.peek() == Some(b',') {
                self.pos += 1;
            } else if self.peek() == Some(b']') {
                self.pos += 1;
                break;
            } else {
                return Err(BluetoothError::InvalidState(
                    "expected ',' or ']' in GVariant array".to_string(),
                ));
            }
        }
        Ok(GVariant::Array(items))
    }

    fn parse_atom(&mut self) -> Result<GVariant, BluetoothError> {
        if self.consume_keyword("just") {
            return self.parse_value();
        }
        for kw in [
            "objectpath",
            "signature",
            "string",
            "boolean",
            "handle",
            "int16",
            "uint16",
            "int32",
            "uint32",
            "int64",
            "uint64",
            "byte",
            "double",
        ] {
            if self.consume_keyword(kw) {
                if matches!(self.peek(), Some(b'\'') | Some(b'"')) {
                    return self.parse_value();
                }
                break;
            }
        }
        let start = self.pos;
        while self.pos < self.input.len()
            && !matches!(
                self.input[self.pos],
                b',' | b'}' | b']' | b')' | b'>' | b':' | b' ' | b'\n' | b'\r' | b'\t'
            )
        {
            self.pos += 1;
        }
        let token = std::str::from_utf8(&self.input[start..self.pos])
            .unwrap_or("")
            .trim();
        if token.is_empty() {
            return Err(BluetoothError::InvalidState(
                "empty atom in GVariant".to_string(),
            ));
        }
        match token {
            "true" => Ok(GVariant::Bool(true)),
            "false" => Ok(GVariant::Bool(false)),
            _ => {
                if let Some(hex) = token
                    .strip_prefix("0x")
                    .or_else(|| token.strip_prefix("0X"))
                {
                    if let Ok(n) = i64::from_str_radix(hex, 16) {
                        return Ok(GVariant::Int(n));
                    }
                }
                if let Ok(n) = token.parse::<i64>() {
                    Ok(GVariant::Int(n))
                } else {
                    Ok(GVariant::Other(token.to_string()))
                }
            }
        }
    }
}

/// Parsed snapshot of BlueZ `ObjectManager.GetManagedObjects`.
#[derive(Debug, Clone, Default)]
pub struct BluezSnapshot {
    pub adapters: BTreeMap<String, BluetoothAdapter>,
    pub adapter_gatt_managers: BTreeMap<String, bool>,
    pub devices: BTreeMap<String, (String, BluetoothDevice)>, // path -> (adapter_path, device)
    pub gatt_services: Vec<(String, GattService)>,            // (device_path, service)
    pub gatt_characteristics: Vec<(String, GattCharacteristic)>, // (service_path, char)
    pub gatt_descriptors: Vec<(String, GattDescriptor)>,      // (char_path, descriptor)
    pub agent_manager_available: bool,
}

struct DeviceTransportHints {
    address_type: Option<String>,
    uuids: Vec<String>,
    class: Option<u32>,
    appearance: Option<u16>,
    has_advertising_data: bool,
}

fn classify_transport(hints: &DeviceTransportHints, has_gatt_services: bool) -> BluetoothTransport {
    let has_classic_uuid = hints.uuids.iter().any(|u| {
        let low = u.to_ascii_lowercase();
        CLASSIC_UUID_PREFIXES.iter().any(|p| low.starts_with(p))
    });
    let has_classic = has_classic_uuid || hints.class.is_some_and(|c| c != 0);

    let has_ble_uuid = hints.uuids.iter().any(|u| {
        let low = u.to_ascii_lowercase();
        BLE_UUID_PREFIXES.iter().any(|p| low.starts_with(p))
    });
    let is_random_addr = matches!(hints.address_type.as_deref(), Some("random"));
    let has_ble = has_ble_uuid
        || is_random_addr
        || hints.appearance.is_some_and(|a| a != 0)
        || hints.has_advertising_data
        || has_gatt_services;

    if has_classic && has_ble {
        BluetoothTransport::DualMode
    } else if has_classic {
        BluetoothTransport::Classic
    } else if has_ble {
        BluetoothTransport::Ble
    } else {
        BluetoothTransport::DualMode
    }
}

fn parent_path(path: &str) -> &str {
    path.rsplit_once('/').map(|(p, _)| p).unwrap_or("/")
}

/// Parse raw `gdbus call ... GetManagedObjects` stdout into a [`BluezSnapshot`].
pub fn parse_managed_objects(raw: &str) -> Result<BluezSnapshot, BluetoothError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(BluetoothError::InvalidState(
            "empty GetManagedObjects response".to_string(),
        ));
    }
    let mut parser = GVariantParser::new(trimmed);
    let root = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.input.len() {
        return Err(BluetoothError::InvalidState(
            "trailing bytes in GetManagedObjects response".to_string(),
        ));
    }
    let objects = root.as_dict().ok_or_else(|| {
        BluetoothError::InvalidState("GetManagedObjects did not return a dict".to_string())
    })?;

    let mut snap = BluezSnapshot::default();
    let mut device_hints: BTreeMap<String, DeviceTransportHints> = BTreeMap::new();
    let mut devices_with_gatt: BTreeSet<String> = BTreeSet::new();

    for (path, ifaces_val) in objects {
        let Some(ifaces) = ifaces_val.as_dict() else {
            continue;
        };
        if ifaces.contains_key(AGENT_MANAGER_IFACE) {
            snap.agent_manager_available = true;
        }
        if let Some(adapter_props) = ifaces.get(ADAPTER_IFACE).and_then(GVariant::as_dict) {
            let id = path.rsplit('/').next().unwrap_or("hci0").to_string();
            let address = adapter_props
                .get("Address")
                .and_then(GVariant::as_str)
                .unwrap_or("00:00:00:00:00:00")
                .to_ascii_uppercase();
            let powered = adapter_props
                .get("Powered")
                .and_then(GVariant::as_bool)
                .unwrap_or(false);
            let discovering = adapter_props
                .get("Discovering")
                .and_then(GVariant::as_bool)
                .unwrap_or(false);
            let roles = adapter_props
                .get("Roles")
                .map(GVariant::as_string_vec)
                .unwrap_or_default();
            let has_gatt_mgr = ifaces.contains_key(GATT_MANAGER_IFACE);
            let has_le_adv_mgr = ifaces.contains_key(LE_ADV_MANAGER_IFACE);
            let has_ble_role = roles.iter().any(|r| r == "central" || r == "peripheral");
            let supports_ble = has_gatt_mgr || has_le_adv_mgr || has_ble_role;

            let class_opt = adapter_props.get("Class").and_then(GVariant::as_i64);
            let has_classic_class = class_opt.is_some_and(|c| c != 0);
            let has_classic_role = roles
                .iter()
                .any(|r| r == "bredr" || r == "classic" || r == "central-peripheral");
            let supports_classic =
                has_classic_class || has_classic_role || class_opt != Some(0) || !supports_ble;

            snap.adapter_gatt_managers
                .insert(path.clone(), has_gatt_mgr);
            snap.adapters.insert(
                path.clone(),
                BluetoothAdapter {
                    id,
                    address,
                    powered,
                    discovering,
                    supports_ble,
                    supports_classic,
                },
            );
        }
        if let Some(dev_props) = ifaces.get(DEVICE_IFACE).and_then(GVariant::as_dict) {
            let Some(addr) = dev_props.get("Address").and_then(GVariant::as_str) else {
                continue;
            };
            let adapter_path = dev_props
                .get("Adapter")
                .and_then(GVariant::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| parent_path(path).to_string());
            let name = dev_props
                .get("Alias")
                .and_then(GVariant::as_str)
                .or_else(|| dev_props.get("Name").and_then(GVariant::as_str))
                .unwrap_or(addr)
                .to_string();
            let paired = dev_props
                .get("Paired")
                .and_then(GVariant::as_bool)
                .unwrap_or(false);
            let bonded = dev_props
                .get("Bonded")
                .and_then(GVariant::as_bool)
                .unwrap_or(false);
            let trusted = dev_props
                .get("Trusted")
                .and_then(GVariant::as_bool)
                .unwrap_or(false);
            let services_resolved = dev_props
                .get("ServicesResolved")
                .and_then(GVariant::as_bool)
                .unwrap_or(false);
            let connected = dev_props
                .get("Connected")
                .and_then(GVariant::as_bool)
                .unwrap_or(false);
            let rssi = dev_props
                .get("RSSI")
                .and_then(GVariant::as_i64)
                .and_then(|v| i16::try_from(v).ok());
            let address_type = dev_props
                .get("AddressType")
                .and_then(GVariant::as_str)
                .map(str::to_string);
            let uuids = dev_props
                .get("UUIDs")
                .map(GVariant::as_string_vec)
                .unwrap_or_default();
            let class = dev_props
                .get("Class")
                .and_then(GVariant::as_i64)
                .and_then(|v| u32::try_from(v).ok());
            let appearance = dev_props
                .get("Appearance")
                .and_then(GVariant::as_i64)
                .and_then(|v| u16::try_from(v).ok());
            let has_advertising_data = dev_props
                .get("AdvertisingData")
                .and_then(GVariant::as_dict)
                .is_some_and(|d| !d.is_empty());

            device_hints.insert(
                path.clone(),
                DeviceTransportHints {
                    address_type,
                    uuids,
                    class,
                    appearance,
                    has_advertising_data,
                },
            );
            snap.devices.insert(
                path.clone(),
                (
                    adapter_path,
                    BluetoothDevice {
                        address: addr.to_ascii_uppercase(),
                        name,
                        transport: BluetoothTransport::DualMode,
                        paired,
                        bonded,
                        trusted,
                        services_resolved,
                        state: if connected {
                            ConnectionState::Connected
                        } else {
                            ConnectionState::Disconnected
                        },
                        rssi,
                    },
                ),
            );
        }
        if let Some(svc_props) = ifaces.get(GATT_SERVICE_IFACE).and_then(GVariant::as_dict) {
            let uuid = svc_props
                .get("UUID")
                .and_then(GVariant::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let primary = svc_props
                .get("Primary")
                .and_then(GVariant::as_bool)
                .unwrap_or(false);
            let dev_path = svc_props
                .get("Device")
                .and_then(GVariant::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| parent_path(path).to_string());
            devices_with_gatt.insert(dev_path.clone());
            snap.gatt_services.push((
                dev_path,
                GattService {
                    path: path.clone(),
                    uuid,
                    primary,
                    characteristics: Vec::new(),
                },
            ));
        }
        if let Some(chr_props) = ifaces.get(GATT_CHAR_IFACE).and_then(GVariant::as_dict) {
            let uuid = chr_props
                .get("UUID")
                .and_then(GVariant::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let svc_path = chr_props
                .get("Service")
                .and_then(GVariant::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| parent_path(path).to_string());
            let flags = chr_props
                .get("Flags")
                .map(GVariant::as_string_vec)
                .unwrap_or_default();
            snap.gatt_characteristics.push((
                svc_path,
                GattCharacteristic {
                    path: path.clone(),
                    uuid,
                    flags,
                    descriptors: Vec::new(),
                },
            ));
        }
        if let Some(desc_props) = ifaces.get(GATT_DESC_IFACE).and_then(GVariant::as_dict) {
            let uuid = desc_props
                .get("UUID")
                .and_then(GVariant::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let chr_path = desc_props
                .get("Characteristic")
                .and_then(GVariant::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| parent_path(path).to_string());
            snap.gatt_descriptors.push((
                chr_path,
                GattDescriptor {
                    path: path.clone(),
                    uuid,
                },
            ));
        }
    }

    // Finalize device transport classification using GattService1 children too.
    for (dev_path, (_, dev)) in &mut snap.devices {
        if let Some(hints) = device_hints.get(dev_path) {
            dev.transport = classify_transport(hints, devices_with_gatt.contains(dev_path));
        }
    }

    // Attach descriptors onto their owning characteristics first.
    for (chr_path, desc) in &snap.gatt_descriptors {
        for (_, chr) in &mut snap.gatt_characteristics {
            if &chr.path == chr_path {
                chr.descriptors.push(desc.clone());
            }
        }
    }

    // Attach characteristics (with their descriptors) onto their owning services.
    for (svc_path, chr) in &snap.gatt_characteristics {
        for (_, svc) in &mut snap.gatt_services {
            if &svc.path == svc_path {
                svc.characteristics.push(chr.clone());
            }
        }
    }
    Ok(snap)
}

enum ProcessRunError {
    Spawn(std::io::Error),
    Timeout,
    Wait(std::io::Error),
}

struct ProcessOutput {
    status: ExitStatus,
    stdout: String,
    stderr: String,
}

/// Spawn a subprocess and concurrently drain stdout & stderr while enforcing a wall-clock deadline.
///
/// Prevents the classic 64 KiB Linux pipe deadlock when `gdbus` returns a large
/// `GetManagedObjects` payload while the parent waits for process exit.
fn run_command_with_timeout(
    cmd: &mut Command,
    timeout: Duration,
) -> Result<ProcessOutput, ProcessRunError> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(ProcessRunError::Spawn)?;

    let stdout_handle = child.stdout.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });
    let stderr_handle = child.stderr.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(h) = stdout_handle {
                    let _ = h.join();
                }
                if let Some(h) = stderr_handle {
                    let _ = h.join();
                }
                return Err(ProcessRunError::Timeout);
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(h) = stdout_handle {
                    let _ = h.join();
                }
                if let Some(h) = stderr_handle {
                    let _ = h.join();
                }
                return Err(ProcessRunError::Wait(e));
            }
        }
    };

    let stdout_bytes = stdout_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr_bytes = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    Ok(ProcessOutput {
        status,
        stdout: String::from_utf8_lossy(&stdout_bytes).into_owned(),
        stderr: String::from_utf8_lossy(&stderr_bytes).into_owned(),
    })
}

fn is_transient_dbus_error(stderr: &str) -> bool {
    stderr.contains("NoReply")
        || stderr.contains("Disconnected")
        || stderr.contains("Timeout")
        || stderr.contains("Connection reset")
}

fn map_dbus_error(stderr: &str, fallback_addr: Option<&str>) -> BluetoothError {
    let msg = stderr.trim();
    if msg.contains("org.freedesktop.DBus.Error.AccessDenied") {
        BluetoothError::PermissionDenied("BLUEZ_DBUS_POLICY")
    } else if msg.contains("ServiceUnknown")
        || msg.contains("NotReady")
        || ((msg.contains("DoesNotExist") || msg.contains("UnknownObject"))
            && msg.contains("/org/bluez/hci")
            && !msg.contains("/dev_"))
    {
        BluetoothError::AdapterUnavailable
    } else if msg.contains("DoesNotExist") || msg.contains("UnknownObject") {
        BluetoothError::DeviceNotFound(fallback_addr.unwrap_or("unknown").to_string())
    } else {
        BluetoothError::InvalidState(format!("BlueZ D-Bus call failed: {msg}"))
    }
}

/// Real BlueZ D-Bus backend backed by `gdbus` with wall-clock timeout and read-only retries.
pub struct BluezDbusBackend {
    config: BluezDbusConfig,
    discovery_transport: DiscoveryTransport,
}

impl BluezDbusBackend {
    pub fn new(config: BluezDbusConfig) -> Self {
        Self {
            config,
            discovery_transport: DiscoveryTransport::Auto,
        }
    }

    fn run_gdbus(
        &self,
        args: &[String],
        retry_transient: bool,
        fallback_addr: Option<&str>,
    ) -> Result<String, BluetoothError> {
        let timeout_secs = self.config.timeout.as_secs().max(1);
        let max_attempts = if retry_transient {
            self.config.max_retries
        } else {
            0
        };
        let mut last_err = String::new();
        for attempt in 0..=max_attempts {
            let mut cmd = Command::new(&self.config.gdbus_bin);
            cmd.arg("call")
                .arg("--system")
                .arg("--timeout")
                .arg(timeout_secs.to_string())
                .args(args);

            let wall_timeout = self.config.timeout + Duration::from_secs(1);
            let output = match run_command_with_timeout(&mut cmd, wall_timeout) {
                Ok(out) => out,
                Err(ProcessRunError::Spawn(e)) => {
                    return Err(BluetoothError::InvalidState(format!(
                        "failed to invoke {}: {e}",
                        self.config.gdbus_bin.display()
                    )));
                }
                Err(ProcessRunError::Timeout) => {
                    return Err(BluetoothError::InvalidState(
                        "gdbus wall-clock timeout".to_string(),
                    ));
                }
                Err(ProcessRunError::Wait(e)) => {
                    return Err(BluetoothError::InvalidState(format!(
                        "wait error on gdbus: {e}"
                    )));
                }
            };

            if output.status.success() {
                return Ok(output.stdout);
            }
            last_err = if output.stderr.trim().is_empty() {
                format!("gdbus exited with {}", output.status)
            } else {
                output.stderr.trim().to_string()
            };
            if attempt < max_attempts && is_transient_dbus_error(&last_err) {
                std::thread::sleep(Duration::from_millis(100 * u64::from(attempt + 1)));
                continue;
            }
            return Err(map_dbus_error(&last_err, fallback_addr));
        }
        Err(map_dbus_error(&last_err, fallback_addr))
    }

    pub fn snapshot(&self) -> Result<BluezSnapshot, BluetoothError> {
        let out = self.run_gdbus(
            &[
                "--dest".to_string(),
                BLUEZ_BUS_NAME.to_string(),
                "--object-path".to_string(),
                "/".to_string(),
                "--method".to_string(),
                format!("{OBJECT_MANAGER_IFACE}.GetManagedObjects"),
            ],
            true,
            None,
        )?;
        parse_managed_objects(&out)
    }

    fn select_adapter<'a>(
        &self,
        snap: &'a BluezSnapshot,
    ) -> Result<(&'a str, &'a BluetoothAdapter), BluetoothError> {
        if let Some(ref wanted) = self.config.adapter_path {
            let safe = validate_object_path(wanted)?;
            snap.adapters
                .get_key_value(safe)
                .map(|(k, v)| (k.as_str(), v))
                .ok_or(BluetoothError::AdapterUnavailable)
        } else {
            snap.adapters
                .iter()
                .next()
                .map(|(k, v)| (k.as_str(), v))
                .ok_or(BluetoothError::AdapterUnavailable)
        }
    }

    fn should_use_bluetoothctl_scan(&self, snap: &BluezSnapshot) -> bool {
        self.config.bluetoothctl_bin.is_some()
            && self.config.adapter_path.is_none()
            && snap.adapters.len() <= 1
    }

    fn resolve_device(
        &self,
        snap: &BluezSnapshot,
        address: &str,
    ) -> Result<(String, String, BluetoothDevice), BluetoothError> {
        let norm = validate_mac_address(address)?;
        let (adapter_path, _) = self.select_adapter(snap)?;
        snap.devices
            .iter()
            .find(|(_, (ap, dev))| ap == adapter_path && dev.address == norm)
            .map(|(dp, (ap, dev))| (ap.clone(), dp.clone(), dev.clone()))
            .ok_or(BluetoothError::DeviceNotFound(norm))
    }

    /// Inspect host BlueZ D-Bus availability without mutating adapter state.
    pub fn health_check(&self) -> BluezHealth {
        let mut cmd = Command::new(&self.config.gdbus_bin);
        cmd.arg("call")
            .arg("--system")
            .arg("--timeout")
            .arg(self.config.timeout.as_secs().max(1).to_string())
            .arg("--dest")
            .arg("org.freedesktop.DBus")
            .arg("--object-path")
            .arg("/org/freedesktop/DBus")
            .arg("--method")
            .arg("org.freedesktop.DBus.NameHasOwner")
            .arg(BLUEZ_BUS_NAME);

        let wall_timeout = self.config.timeout + Duration::from_secs(1);
        let output = match run_command_with_timeout(&mut cmd, wall_timeout) {
            Ok(o) => o,
            Err(ProcessRunError::Spawn(e)) => {
                return BluezHealth {
                    gdbus_available: false,
                    dbus_reachable: false,
                    bluez_owned: false,
                    adapter_present: false,
                    adapter_powered: false,
                    agent_manager_available: false,
                    gatt_manager_available: false,
                    supports_classic: false,
                    supports_ble: false,
                    error: Some(format!("gdbus unavailable: {e}")),
                };
            }
            Err(ProcessRunError::Timeout) => {
                return BluezHealth {
                    gdbus_available: true,
                    dbus_reachable: false,
                    bluez_owned: false,
                    adapter_present: false,
                    adapter_powered: false,
                    agent_manager_available: false,
                    gatt_manager_available: false,
                    supports_classic: false,
                    supports_ble: false,
                    error: Some("gdbus health check wall-clock timeout".to_string()),
                };
            }
            Err(ProcessRunError::Wait(e)) => {
                return BluezHealth {
                    gdbus_available: true,
                    dbus_reachable: false,
                    bluez_owned: false,
                    adapter_present: false,
                    adapter_powered: false,
                    agent_manager_available: false,
                    gatt_manager_available: false,
                    supports_classic: false,
                    supports_ble: false,
                    error: Some(format!("wait error on gdbus: {e}")),
                };
            }
        };
        if !output.status.success() {
            return BluezHealth {
                gdbus_available: true,
                dbus_reachable: false,
                bluez_owned: false,
                adapter_present: false,
                adapter_powered: false,
                agent_manager_available: false,
                gatt_manager_available: false,
                supports_classic: false,
                supports_ble: false,
                error: Some(output.stderr.trim().to_string()),
            };
        }
        let owned = output.stdout.trim() == "(true,)";
        if !owned {
            return BluezHealth {
                gdbus_available: true,
                dbus_reachable: true,
                bluez_owned: false,
                adapter_present: false,
                adapter_powered: false,
                agent_manager_available: false,
                gatt_manager_available: false,
                supports_classic: false,
                supports_ble: false,
                error: Some("org.bluez has no owner on the system bus".to_string()),
            };
        }
        match self.snapshot() {
            Ok(snap) => {
                if let Ok((ap, adapter)) = self.select_adapter(&snap) {
                    BluezHealth {
                        gdbus_available: true,
                        dbus_reachable: true,
                        bluez_owned: true,
                        adapter_present: true,
                        adapter_powered: adapter.powered,
                        agent_manager_available: snap.agent_manager_available,
                        gatt_manager_available: snap
                            .adapter_gatt_managers
                            .get(ap)
                            .copied()
                            .unwrap_or(false),
                        supports_classic: adapter.supports_classic,
                        supports_ble: adapter.supports_ble,
                        error: None,
                    }
                } else {
                    BluezHealth {
                        gdbus_available: true,
                        dbus_reachable: true,
                        bluez_owned: true,
                        adapter_present: false,
                        adapter_powered: false,
                        agent_manager_available: snap.agent_manager_available,
                        gatt_manager_available: false,
                        supports_classic: false,
                        supports_ble: false,
                        error: Some("no org.bluez.Adapter1 object found".to_string()),
                    }
                }
            }
            Err(e) => BluezHealth {
                gdbus_available: true,
                dbus_reachable: true,
                bluez_owned: true,
                adapter_present: false,
                adapter_powered: false,
                agent_manager_available: false,
                gatt_manager_available: false,
                supports_classic: false,
                supports_ble: false,
                error: Some(e.to_string()),
            },
        }
    }

    /// Cancel an in-progress pairing session for `address`.
    pub fn cancel_pairing(&self, address: &str) -> Result<(), BluetoothError> {
        let norm = validate_mac_address(address)?;
        let snap = self.snapshot()?;
        let (_, dev_path, _) = self.resolve_device(&snap, &norm)?;
        validate_object_path(&dev_path)?;
        self.run_gdbus(
            &[
                "--dest".to_string(),
                BLUEZ_BUS_NAME.to_string(),
                "--object-path".to_string(),
                dev_path,
                "--method".to_string(),
                format!("{DEVICE_IFACE}.CancelPairing"),
            ],
            false,
            Some(&norm),
        )?;
        Ok(())
    }

    /// Remove a device object from the host adapter.
    pub fn remove_device(&self, address: &str) -> Result<(), BluetoothError> {
        let norm = validate_mac_address(address)?;
        let snap = self.snapshot()?;
        let (adapter_path, dev_path, _) = self.resolve_device(&snap, &norm)?;
        validate_object_path(&adapter_path)?;
        validate_object_path(&dev_path)?;
        self.run_gdbus(
            &[
                "--dest".to_string(),
                BLUEZ_BUS_NAME.to_string(),
                "--object-path".to_string(),
                adapter_path,
                "--method".to_string(),
                format!("{ADAPTER_IFACE}.RemoveDevice"),
                dev_path,
            ],
            false,
            Some(&norm),
        )?;
        Ok(())
    }

    /// Enumerate discovered GATT services, characteristics & descriptors for a BLE/dual-mode device.
    pub fn list_gatt(&self, address: &str) -> Result<Vec<GattService>, BluetoothError> {
        let snap = self.snapshot()?;
        let (_, dev_path, _) = self.resolve_device(&snap, address)?;
        Ok(snap
            .gatt_services
            .into_iter()
            .filter(|(dp, _)| dp == &dev_path)
            .map(|(_, svc)| svc)
            .collect())
    }
}

impl BluetoothBackend for BluezDbusBackend {
    fn adapter(&self) -> Result<BluetoothAdapter, BluetoothError> {
        let snap = self.snapshot()?;
        let (_, adapter) = self.select_adapter(&snap)?;
        Ok(adapter.clone())
    }

    fn list_devices(&self) -> Result<Vec<BluetoothDevice>, BluetoothError> {
        let snap = self.snapshot()?;
        let adapter_path = self.select_adapter(&snap)?.0.to_string();
        Ok(snap
            .devices
            .into_values()
            .filter(|(ap, _)| ap == &adapter_path)
            .map(|(_, dev)| dev)
            .collect())
    }

    fn set_discovery_filter(
        &mut self,
        transport: DiscoveryTransport,
    ) -> Result<(), BluetoothError> {
        let snap = self.snapshot()?;
        let (adapter_path, adapter) = self.select_adapter(&snap)?;
        if !adapter.powered {
            return Err(BluetoothError::AdapterUnavailable);
        }
        validate_object_path(adapter_path)?;
        self.discovery_transport = transport;
        if self.should_use_bluetoothctl_scan(&snap) {
            // Persistent bluetoothctl scan applies the transport directly via `scan on|le|bredr`.
            return Ok(());
        }
        let filter_arg = format!("{{'Transport': <'{}'>}}", transport.as_bluez_str());
        self.run_gdbus(
            &[
                "--dest".to_string(),
                BLUEZ_BUS_NAME.to_string(),
                "--object-path".to_string(),
                adapter_path.to_string(),
                "--method".to_string(),
                format!("{ADAPTER_IFACE}.SetDiscoveryFilter"),
                filter_arg,
            ],
            false,
            None,
        )?;
        Ok(())
    }

    fn start_discovery(&mut self) -> Result<(), BluetoothError> {
        let snap = self.snapshot()?;
        let (adapter_path, adapter) = self.select_adapter(&snap)?;
        if !adapter.powered {
            return Err(BluetoothError::AdapterUnavailable);
        }
        validate_object_path(adapter_path)?;
        let use_btctl = self.should_use_bluetoothctl_scan(&snap);
        if use_btctl {
            let Some(ref btctl) = self.config.bluetoothctl_bin else {
                unreachable!("should_use_bluetoothctl_scan checked is_some()");
            };
            let transport = self.discovery_transport;
            self.discovery_transport = DiscoveryTransport::Auto;
            let scan_mode = match transport {
                DiscoveryTransport::Auto => "on",
                DiscoveryTransport::BrEdr => "bredr",
                DiscoveryTransport::Le => "le",
            };
            let dwell_secs = self.config.timeout.as_secs().max(1);
            let mut cmd = Command::new(btctl);
            cmd.arg("--timeout")
                .arg(dwell_secs.to_string())
                .arg("scan")
                .arg(scan_mode);
            let wall_timeout = Duration::from_secs(dwell_secs) + Duration::from_secs(2);
            return match run_command_with_timeout(&mut cmd, wall_timeout) {
                Ok(out) if out.status.success() => Ok(()),
                Ok(out) => {
                    let detail = if !out.stderr.trim().is_empty() {
                        out.stderr.trim().to_string()
                    } else if !out.stdout.trim().is_empty() {
                        out.stdout.trim().to_string()
                    } else {
                        format!("bluetoothctl exited with {}", out.status)
                    };
                    Err(map_dbus_error(&detail, None))
                }
                Err(ProcessRunError::Spawn(e)) => Err(BluetoothError::InvalidState(format!(
                    "failed to invoke {}: {e}",
                    btctl.display()
                ))),
                Err(ProcessRunError::Timeout) => Err(BluetoothError::InvalidState(
                    "bluetoothctl scan wall-clock timeout".to_string(),
                )),
                Err(ProcessRunError::Wait(e)) => Err(BluetoothError::InvalidState(format!(
                    "wait error on bluetoothctl: {e}"
                ))),
            };
        }
        self.run_gdbus(
            &[
                "--dest".to_string(),
                BLUEZ_BUS_NAME.to_string(),
                "--object-path".to_string(),
                adapter_path.to_string(),
                "--method".to_string(),
                format!("{ADAPTER_IFACE}.StartDiscovery"),
            ],
            false,
            None,
        )?;
        Ok(())
    }

    fn stop_discovery(&mut self) -> Result<(), BluetoothError> {
        self.discovery_transport = DiscoveryTransport::Auto;
        let snap = self.snapshot()?;
        let (adapter_path, _) = self.select_adapter(&snap)?;
        validate_object_path(adapter_path)?;
        match self.run_gdbus(
            &[
                "--dest".to_string(),
                BLUEZ_BUS_NAME.to_string(),
                "--object-path".to_string(),
                adapter_path.to_string(),
                "--method".to_string(),
                format!("{ADAPTER_IFACE}.StopDiscovery"),
            ],
            false,
            None,
        ) {
            Ok(_) => Ok(()),
            // On real BlueZ, ephemeral D-Bus clients lose their discovery reservation
            // upon disconnect, causing StopDiscovery to report Failed / No discovery started.
            Err(BluetoothError::InvalidState(ref msg))
                if msg.contains("No discovery started")
                    || msg.contains("org.bluez.Error.Failed") =>
            {
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    fn pair(&mut self, address: &str) -> Result<BluetoothDevice, BluetoothError> {
        let norm = validate_mac_address(address)?;
        let snap = self.snapshot()?;
        let (_, dev_path, _) = self.resolve_device(&snap, &norm)?;
        validate_object_path(&dev_path)?;
        match self.run_gdbus(
            &[
                "--dest".to_string(),
                BLUEZ_BUS_NAME.to_string(),
                "--object-path".to_string(),
                dev_path,
                "--method".to_string(),
                format!("{DEVICE_IFACE}.Pair"),
            ],
            false,
            Some(&norm),
        ) {
            Ok(_) => {}
            Err(BluetoothError::InvalidState(ref msg)) if msg.contains("AlreadyExists") => {}
            Err(e) => return Err(e),
        }
        let after = self.snapshot()?;
        let (_, _, dev) = self.resolve_device(&after, &norm)?;
        Ok(dev)
    }

    fn connect(&mut self, address: &str) -> Result<BluetoothDevice, BluetoothError> {
        let norm = validate_mac_address(address)?;
        let snap = self.snapshot()?;
        let (_, dev_path, dev) = self.resolve_device(&snap, &norm)?;
        let pairing_required =
            self.config.require_paired_before_connect && dev.transport != BluetoothTransport::Ble;
        if pairing_required && !(dev.paired || dev.bonded) {
            return Err(BluetoothError::InvalidState(format!(
                "device {} must be paired before connecting",
                dev.address
            )));
        }
        validate_object_path(&dev_path)?;
        match self.run_gdbus(
            &[
                "--dest".to_string(),
                BLUEZ_BUS_NAME.to_string(),
                "--object-path".to_string(),
                dev_path,
                "--method".to_string(),
                format!("{DEVICE_IFACE}.Connect"),
            ],
            false,
            Some(&norm),
        ) {
            Ok(_) => {}
            Err(BluetoothError::InvalidState(ref msg)) if msg.contains("AlreadyConnected") => {}
            Err(e) => return Err(e),
        }
        let after = self.snapshot()?;
        let (_, _, updated) = self.resolve_device(&after, &norm)?;
        Ok(updated)
    }

    fn disconnect(&mut self, address: &str) -> Result<BluetoothDevice, BluetoothError> {
        let norm = validate_mac_address(address)?;
        let snap = self.snapshot()?;
        let (_, dev_path, mut pre_dev) = self.resolve_device(&snap, &norm)?;
        validate_object_path(&dev_path)?;
        self.run_gdbus(
            &[
                "--dest".to_string(),
                BLUEZ_BUS_NAME.to_string(),
                "--object-path".to_string(),
                dev_path,
                "--method".to_string(),
                format!("{DEVICE_IFACE}.Disconnect"),
            ],
            false,
            Some(&norm),
        )?;
        let after = self.snapshot()?;
        match self.resolve_device(&after, &norm) {
            Ok((_, _, updated)) => Ok(updated),
            // BlueZ may immediately purge temporary/unpaired BLE devices after disconnect.
            Err(BluetoothError::DeviceNotFound(_)) => {
                pre_dev.state = ConnectionState::Disconnected;
                Ok(pre_dev)
            }
            Err(e) => Err(e),
        }
    }

    fn cancel_pairing(&mut self, address: &str) -> Result<(), BluetoothError> {
        BluezDbusBackend::cancel_pairing(self, address)
    }

    fn remove_device(&mut self, address: &str) -> Result<(), BluetoothError> {
        BluezDbusBackend::remove_device(self, address)
    }

    fn list_gatt(&self, address: &str) -> Result<Vec<GattService>, BluetoothError> {
        BluezDbusBackend::list_gatt(self, address)
    }
}
