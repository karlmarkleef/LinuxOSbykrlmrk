//! Restricted JSON-line IPC boundary between Android guests and host BlueZ.
//!
//! Enforces dual authorization:
//! 1. Host-side policy (`HostPolicy::allow_host_access`, derived from authenticated
//!    host broker peer credentials such as `SO_PEERCRED` / container policy — NEVER
//!    trusted solely from guest JSON) AND request-level `host_authorized`.
//! 2. Explicit Android runtime permissions (`BLUETOOTH`, `BLUETOOTH_SCAN`,
//!    `BLUETOOTH_CONNECT`, `ACCESS_FINE_LOCATION` when required).
//!
//! Unrestricted host D-Bus actions (raw method calls, adapter power/mode/alias
//! control, device trust/block mutation, agent registration, controller reset)
//! are unconditionally denied.
//!
//! Error messages emitted to guests are strictly sanitized so raw `gdbus` stderr,
//! host filesystem paths, and unbounded untrusted inputs are never echoed back.

use std::collections::BTreeSet;
use std::io::{BufRead, Write};
#[cfg(unix)]
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
#[cfg(target_os = "linux")]
use std::os::unix::io::AsRawFd;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(unix)]
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::time::Duration;

use crate::bluez_dbus::validate_mac_address;
use crate::{
    BluetoothAdapter, BluetoothBackend, BluetoothBridge, BluetoothDevice, BluetoothError,
    BluetoothTransport, ConnectionState, DiscoveryTransport, GattService,
};

/// Maximum accepted size of a single JSON-line IPC request (16 KiB).
pub const MAX_IPC_LINE_BYTES: usize = 16 * 1024;

/// Host-side access policy enforced independently of untrusted guest JSON fields.
///
/// Production deployments MUST construct [`HostPolicy`] from authenticated host
/// broker state (for example `SO_PEERCRED` UID/PID/cgroup verification on a Unix
/// domain socket paired with Mark Linux per-container Bluetooth policy) so a
/// compromised Android guest cannot self-escalate by sending `"host_authorized":true`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostPolicy {
    pub allow_host_access: bool,
}

impl Default for HostPolicy {
    fn default() -> Self {
        Self {
            allow_host_access: true,
        }
    }
}

/// Outcome of reading a single newline-delimited IPC line under a strict byte bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoundedLine {
    /// Clean EOF with no pending bytes.
    Eof,
    /// Valid UTF-8 line within `max_bytes` (trailing `\n` / `\r\n` removed).
    Line(String),
    /// Line exceeded `max_bytes`; excess bytes up to the next `\n` (or EOF) were discarded.
    TooLong,
    /// Line bytes were not valid UTF-8.
    InvalidUtf8,
}

/// Read one `\n`-delimited IPC frame without ever allocating more than `max_bytes + 1` bytes.
///
/// If an incoming line exceeds `max_bytes`, all remaining bytes up to the next `\n`
/// (or EOF) are drained and discarded in fixed buffer chunks so subsequent frames
/// remain cleanly synchronized without risking host OOM DoS.
pub fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    max_bytes: usize,
) -> std::io::Result<BoundedLine> {
    let mut buf = Vec::new();
    let mut exceeded = false;

    loop {
        let avail = reader.fill_buf()?;
        if avail.is_empty() {
            if buf.is_empty() && !exceeded {
                return Ok(BoundedLine::Eof);
            }
            break;
        }
        if let Some(nl_idx) = avail.iter().position(|&b| b == b'\n') {
            if !exceeded {
                let content = &avail[..nl_idx];
                let trimmed = content.strip_suffix(b"\r").unwrap_or(content);
                if buf.len() + trimmed.len() > max_bytes {
                    exceeded = true;
                } else {
                    buf.extend_from_slice(trimmed);
                }
            }
            reader.consume(nl_idx + 1);
            break;
        } else {
            let n = avail.len();
            if !exceeded {
                if buf.len() + n > max_bytes + 1 {
                    exceeded = true;
                    buf.clear();
                } else {
                    buf.extend_from_slice(avail);
                }
            }
            reader.consume(n);
        }
    }

    if exceeded {
        return Ok(BoundedLine::TooLong);
    }
    if buf.ends_with(b"\r") {
        buf.pop();
    }
    if buf.len() > max_bytes {
        return Ok(BoundedLine::TooLong);
    }
    match String::from_utf8(buf) {
        Ok(s) => Ok(BoundedLine::Line(s)),
        Err(_) => Ok(BoundedLine::InvalidUtf8),
    }
}

/// Parsed IPC request from the Android guest proxy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IpcRequest {
    pub op: String,
    pub address: Option<String>,
    pub transport: Option<String>,
    pub host_authorized: bool,
    pub android_permissions: Vec<String>,
}

/// Escape a string for safe JSON emission (RFC 8259 control characters included).
pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Format a sanitized JSON-line error response (`{"ok":false,"code":"...","error":"..."}`).
pub fn sanitized_error_json(code: &str, message: &str) -> String {
    format!(
        "{{\"ok\":false,\"code\":{},\"error\":{}}}",
        json_escape(code),
        json_escape(message)
    )
}

fn transport_str(t: BluetoothTransport) -> &'static str {
    match t {
        BluetoothTransport::Classic => "classic",
        BluetoothTransport::Ble => "ble",
        BluetoothTransport::DualMode => "dual_mode",
    }
}

fn state_str(s: ConnectionState) -> &'static str {
    match s {
        ConnectionState::Disconnected => "disconnected",
        ConnectionState::Connecting => "connecting",
        ConnectionState::Connected => "connected",
        ConnectionState::Disconnecting => "disconnecting",
    }
}

pub fn adapter_to_json(a: &BluetoothAdapter) -> String {
    format!(
        "{{\"id\":{},\"address\":{},\"powered\":{},\"discovering\":{},\"supports_ble\":{},\"supports_classic\":{}}}",
        json_escape(&a.id),
        json_escape(&a.address),
        a.powered,
        a.discovering,
        a.supports_ble,
        a.supports_classic
    )
}

pub fn device_to_json(d: &BluetoothDevice) -> String {
    let rssi = d
        .rssi
        .map(|v| v.to_string())
        .unwrap_or_else(|| "null".to_string());
    format!(
        "{{\"address\":{},\"name\":{},\"transport\":{},\"paired\":{},\"bonded\":{},\"trusted\":{},\"services_resolved\":{},\"state\":{},\"rssi\":{rssi}}}",
        json_escape(&d.address),
        json_escape(&d.name),
        json_escape(transport_str(d.transport)),
        d.paired,
        d.bonded,
        d.trusted,
        d.services_resolved,
        json_escape(state_str(d.state))
    )
}

pub fn gatt_to_json(services: &[GattService]) -> String {
    let rendered: Vec<String> = services
        .iter()
        .map(|s| {
            let chars: Vec<String> = s
                .characteristics
                .iter()
                .map(|c| {
                    let flags: Vec<String> = c.flags.iter().map(|f| json_escape(f)).collect();
                    let descs: Vec<String> = c
                        .descriptors
                        .iter()
                        .map(|d| {
                            format!(
                                "{{\"path\":{},\"uuid\":{}}}",
                                json_escape(&d.path),
                                json_escape(&d.uuid)
                            )
                        })
                        .collect();
                    format!(
                        "{{\"path\":{},\"uuid\":{},\"flags\":[{}],\"descriptors\":[{}]}}",
                        json_escape(&c.path),
                        json_escape(&c.uuid),
                        flags.join(","),
                        descs.join(",")
                    )
                })
                .collect();
            format!(
                "{{\"path\":{},\"uuid\":{},\"primary\":{},\"characteristics\":[{}]}}",
                json_escape(&s.path),
                json_escape(&s.uuid),
                s.primary,
                chars.join(",")
            )
        })
        .collect();
    format!("[{}]", rendered.join(","))
}

struct JsonCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonCursor<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn read_hex4(&mut self) -> Result<u32, BluetoothError> {
        if self.pos + 4 > self.bytes.len() {
            return Err(BluetoothError::InvalidState(
                "truncated \\uXXXX escape in JSON string".to_string(),
            ));
        }
        let s = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4]).map_err(|_| {
            BluetoothError::InvalidState("invalid \\uXXXX escape in JSON string".to_string())
        })?;
        let code = u32::from_str_radix(s, 16).map_err(|_| {
            BluetoothError::InvalidState("invalid \\uXXXX escape in JSON string".to_string())
        })?;
        self.pos += 4;
        Ok(code)
    }

    fn parse_string(&mut self) -> Result<String, BluetoothError> {
        self.ws();
        if self.peek() != Some(b'"') {
            return Err(BluetoothError::InvalidState(
                "expected JSON string".to_string(),
            ));
        }
        self.pos += 1;
        let mut out = Vec::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == b'"' {
                return String::from_utf8(out).map_err(|_| {
                    BluetoothError::InvalidState("invalid UTF-8 in JSON string".to_string())
                });
            }
            if b < 0x20 {
                return Err(BluetoothError::InvalidState(
                    "unescaped control character in JSON string".to_string(),
                ));
            }
            if b == b'\\' {
                if self.pos >= self.bytes.len() {
                    return Err(BluetoothError::InvalidState(
                        "unterminated JSON string escape".to_string(),
                    ));
                }
                let esc = self.bytes[self.pos];
                self.pos += 1;
                match esc {
                    b'"' => out.push(b'"'),
                    b'\\' => out.push(b'\\'),
                    b'/' => out.push(b'/'),
                    b'b' => out.push(0x08),
                    b'f' => out.push(0x0c),
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'u' => {
                        let code = self.read_hex4()?;
                        let ch = if (0xD800..=0xDBFF).contains(&code) {
                            if !self.bytes[self.pos..].starts_with(b"\\u") {
                                return Err(BluetoothError::InvalidState(
                                    "lone high surrogate in JSON string".to_string(),
                                ));
                            }
                            self.pos += 2;
                            let low = self.read_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err(BluetoothError::InvalidState(
                                    "invalid UTF-16 surrogate pair in JSON string".to_string(),
                                ));
                            }
                            let combined = 0x10000 + (((code - 0xD800) << 10) | (low - 0xDC00));
                            char::from_u32(combined).ok_or_else(|| {
                                BluetoothError::InvalidState(
                                    "invalid Unicode scalar in JSON string".to_string(),
                                )
                            })?
                        } else if (0xDC00..=0xDFFF).contains(&code) {
                            return Err(BluetoothError::InvalidState(
                                "lone low surrogate in JSON string".to_string(),
                            ));
                        } else {
                            char::from_u32(code).ok_or_else(|| {
                                BluetoothError::InvalidState(
                                    "invalid Unicode escape in JSON string".to_string(),
                                )
                            })?
                        };
                        let mut utf8 = [0u8; 4];
                        out.extend_from_slice(ch.encode_utf8(&mut utf8).as_bytes());
                    }
                    _ => {
                        return Err(BluetoothError::InvalidState(
                            "unsupported JSON escape".to_string(),
                        ));
                    }
                }
            } else {
                out.push(b);
            }
        }
        Err(BluetoothError::InvalidState(
            "unterminated JSON string".to_string(),
        ))
    }

    fn parse_bool(&mut self) -> Result<bool, BluetoothError> {
        self.ws();
        if self.bytes[self.pos..].starts_with(b"true") {
            self.pos += 4;
            Ok(true)
        } else if self.bytes[self.pos..].starts_with(b"false") {
            self.pos += 5;
            Ok(false)
        } else {
            Err(BluetoothError::InvalidState(
                "expected JSON boolean".to_string(),
            ))
        }
    }

    fn parse_string_array(&mut self) -> Result<Vec<String>, BluetoothError> {
        self.ws();
        if self.peek() != Some(b'[') {
            return Err(BluetoothError::InvalidState(
                "expected JSON array".to_string(),
            ));
        }
        self.pos += 1;
        self.ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(items);
        }
        loop {
            self.ws();
            if self.peek() == Some(b']') {
                return Err(BluetoothError::InvalidState(
                    "trailing comma in JSON array".to_string(),
                ));
            }
            items.push(self.parse_string()?);
            self.ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(items);
                }
                _ => {
                    return Err(BluetoothError::InvalidState(
                        "malformed JSON array".to_string(),
                    ));
                }
            }
        }
    }
}

/// Strictly parse a single JSON-line IPC request (rejects duplicate keys and trailing commas).
pub fn parse_ipc_request(line: &str) -> Result<IpcRequest, BluetoothError> {
    if line.len() > MAX_IPC_LINE_BYTES {
        return Err(BluetoothError::InvalidState(
            "IPC request exceeds 16 KiB limit".to_string(),
        ));
    }
    let mut c = JsonCursor::new(line);
    c.ws();
    if c.peek() != Some(b'{') {
        return Err(BluetoothError::InvalidState(
            "IPC request must be a JSON object".to_string(),
        ));
    }
    c.pos += 1;
    let mut op: Option<String> = None;
    let mut address: Option<String> = None;
    let mut transport: Option<String> = None;
    let mut host_authorized = false;
    let mut android_permissions = Vec::new();
    let mut seen_keys = BTreeSet::new();

    c.ws();
    if c.peek() == Some(b'}') {
        c.pos += 1;
    } else {
        loop {
            c.ws();
            if c.peek() == Some(b'}') {
                return Err(BluetoothError::InvalidState(
                    "trailing comma in JSON object".to_string(),
                ));
            }
            let key = c.parse_string()?;
            if !seen_keys.insert(key.clone()) {
                return Err(BluetoothError::InvalidState(
                    "duplicate JSON key in IPC request".to_string(),
                ));
            }
            c.ws();
            if c.peek() != Some(b':') {
                return Err(BluetoothError::InvalidState(
                    "expected ':' in JSON object".to_string(),
                ));
            }
            c.pos += 1;
            match key.as_str() {
                "op" => op = Some(c.parse_string()?),
                "address" => {
                    c.ws();
                    if c.bytes[c.pos..].starts_with(b"null") {
                        c.pos += 4;
                        address = None;
                    } else {
                        address = Some(c.parse_string()?);
                    }
                }
                "transport" => {
                    c.ws();
                    if c.bytes[c.pos..].starts_with(b"null") {
                        c.pos += 4;
                        transport = None;
                    } else {
                        transport = Some(c.parse_string()?);
                    }
                }
                "host_authorized" => host_authorized = c.parse_bool()?,
                "android_permissions" => android_permissions = c.parse_string_array()?,
                other => {
                    return Err(BluetoothError::InvalidState(format!(
                        "unknown IPC field: {other}"
                    )));
                }
            }
            c.ws();
            match c.peek() {
                Some(b',') => c.pos += 1,
                Some(b'}') => {
                    c.pos += 1;
                    break;
                }
                _ => {
                    return Err(BluetoothError::InvalidState(
                        "malformed JSON object".to_string(),
                    ));
                }
            }
        }
    }
    c.ws();
    if c.pos != c.bytes.len() {
        return Err(BluetoothError::InvalidState(
            "trailing bytes after JSON object".to_string(),
        ));
    }
    let op = op.ok_or_else(|| BluetoothError::InvalidState("missing 'op' field".to_string()))?;
    Ok(IpcRequest {
        op,
        address,
        transport,
        host_authorized,
        android_permissions,
    })
}

fn has_perm(perms: &[String], required: &str) -> bool {
    perms.iter().any(|p| p == required)
}

fn check_dual_auth(
    req: &IpcRequest,
    policy: HostPolicy,
    android_perm: &'static str,
) -> Result<(), BluetoothError> {
    if !policy.allow_host_access || !req.host_authorized {
        return Err(BluetoothError::PermissionDenied("HOST_POLICY_DENIED"));
    }
    if !has_perm(&req.android_permissions, android_perm) {
        return Err(BluetoothError::PermissionDenied(android_perm));
    }
    Ok(())
}

fn sanitize_ipc_error(err: &BluetoothError) -> (&'static str, String) {
    match err {
        BluetoothError::PermissionDenied(perm) => (
            "PERMISSION_DENIED",
            format!("bluetooth permission denied: {perm}"),
        ),
        BluetoothError::AdapterUnavailable => (
            "ADAPTER_UNAVAILABLE",
            "host BlueZ adapter unavailable".to_string(),
        ),
        BluetoothError::DeviceNotFound(addr) => {
            if let Ok(norm) = validate_mac_address(addr) {
                (
                    "DEVICE_NOT_FOUND",
                    format!("bluetooth device not found: {norm}"),
                )
            } else {
                ("DEVICE_NOT_FOUND", "bluetooth device not found".to_string())
            }
        }
        BluetoothError::InvalidState(msg) => {
            if msg.contains("must be paired before connecting") {
                (
                    "PAIRING_REQUIRED",
                    "device must be paired before connecting".to_string(),
                )
            } else if msg.contains("invalid Bluetooth MAC address") {
                (
                    "INVALID_ADDRESS",
                    "invalid Bluetooth MAC address".to_string(),
                )
            } else if msg.contains("invalid Bluetooth UUID") {
                ("INVALID_UUID", "invalid Bluetooth UUID".to_string())
            } else if msg.contains("exceeds") && msg.contains("limit") {
                (
                    "INVALID_REQUEST",
                    "IPC request exceeds maximum line size".to_string(),
                )
            } else if msg.contains("duplicate JSON key") {
                (
                    "INVALID_REQUEST",
                    "duplicate JSON key in IPC request".to_string(),
                )
            } else if msg.contains("trailing comma") {
                (
                    "INVALID_REQUEST",
                    "trailing comma in JSON IPC request".to_string(),
                )
            } else if msg.contains("unknown IPC field") {
                ("INVALID_REQUEST", "unknown IPC request field".to_string())
            } else if msg.contains("unsupported IPC op") {
                ("UNSUPPORTED_OP", "unsupported IPC operation".to_string())
            } else if msg.contains("unsupported discovery transport") {
                (
                    "INVALID_REQUEST",
                    "unsupported discovery transport".to_string(),
                )
            } else if msg.contains("missing 'op' field") {
                ("INVALID_REQUEST", "missing required 'op' field".to_string())
            } else if msg.contains("JSON") || msg.contains("IPC request") {
                ("INVALID_REQUEST", "malformed JSON IPC request".to_string())
            } else if msg.contains("wall-clock timeout") || msg.contains("Timeout") {
                (
                    "BACKEND_TIMEOUT",
                    "Bluetooth backend request timed out".to_string(),
                )
            } else if msg.contains("Authentication") || msg.contains("Rejected") {
                (
                    "PAIRING_FAILED",
                    "Bluetooth authentication or pairing failed".to_string(),
                )
            } else if msg.contains("InProgress") {
                (
                    "IN_PROGRESS",
                    "Bluetooth operation already in progress".to_string(),
                )
            } else {
                (
                    "BACKEND_ERROR",
                    "Bluetooth backend operation failed".to_string(),
                )
            }
        }
    }
}

/// Dispatch one IPC request with explicit host-side [`HostPolicy`] enforcement.
///
/// Raw error details are written to host `stderr` only; guest-facing JSON errors
/// are strictly sanitized into `{"ok":false,"code":"...","error":"..."}`.
pub fn handle_ipc_line_with_policy<B: BluetoothBackend>(
    bridge: &mut BluetoothBridge<B>,
    line: &str,
    policy: HostPolicy,
) -> String {
    let result = (|| -> Result<String, BluetoothError> {
        let req = parse_ipc_request(line)?;
        match req.op.as_str() {
            "adapter_status" => {
                check_dual_auth(&req, policy, "BLUETOOTH")?;
                let adapter = bridge.adapter_status(true)?;
                Ok(adapter_to_json(&adapter))
            }
            "list_devices" => {
                check_dual_auth(&req, policy, "BLUETOOTH_SCAN")?;
                if !has_perm(&req.android_permissions, "ACCESS_FINE_LOCATION") {
                    return Err(BluetoothError::PermissionDenied("ACCESS_FINE_LOCATION"));
                }
                let devices = bridge.list_devices(true)?;
                let body: Vec<String> = devices.iter().map(device_to_json).collect();
                Ok(format!("[{}]", body.join(",")))
            }
            "list_bonded" => {
                check_dual_auth(&req, policy, "BLUETOOTH_CONNECT")?;
                let devices = bridge.list_bonded_devices(true)?;
                let body: Vec<String> = devices.iter().map(device_to_json).collect();
                Ok(format!("[{}]", body.join(",")))
            }
            "discover" => {
                check_dual_auth(&req, policy, "BLUETOOTH_SCAN")?;
                if !has_perm(&req.android_permissions, "ACCESS_FINE_LOCATION") {
                    return Err(BluetoothError::PermissionDenied("ACCESS_FINE_LOCATION"));
                }
                let transport = match req.transport.as_deref() {
                    Some(t) => DiscoveryTransport::parse(t)?,
                    None => DiscoveryTransport::Auto,
                };
                let devices = bridge.discover_devices_with_transport(true, transport)?;
                let body: Vec<String> = devices.iter().map(device_to_json).collect();
                Ok(format!("[{}]", body.join(",")))
            }
            "pair" => {
                check_dual_auth(&req, policy, "BLUETOOTH_CONNECT")?;
                let addr = validate_mac_address(req.address.as_deref().unwrap_or(""))?;
                let dev = bridge.pair_device(true, &addr)?;
                Ok(device_to_json(&dev))
            }
            "connect" => {
                check_dual_auth(&req, policy, "BLUETOOTH_CONNECT")?;
                let addr = validate_mac_address(req.address.as_deref().unwrap_or(""))?;
                let dev = bridge.connect_device(true, &addr)?;
                Ok(device_to_json(&dev))
            }
            "disconnect" => {
                check_dual_auth(&req, policy, "BLUETOOTH_CONNECT")?;
                let addr = validate_mac_address(req.address.as_deref().unwrap_or(""))?;
                let dev = bridge.disconnect_device(true, &addr)?;
                Ok(device_to_json(&dev))
            }
            "cancel_pairing" => {
                check_dual_auth(&req, policy, "BLUETOOTH_CONNECT")?;
                let addr = validate_mac_address(req.address.as_deref().unwrap_or(""))?;
                bridge.cancel_pairing(true, &addr)?;
                Ok("{\"cancelled\":true}".to_string())
            }
            "remove_device" => {
                check_dual_auth(&req, policy, "BLUETOOTH_CONNECT")?;
                let addr = validate_mac_address(req.address.as_deref().unwrap_or(""))?;
                bridge.remove_device(true, &addr)?;
                Ok("{\"removed\":true}".to_string())
            }
            "list_gatt" => {
                check_dual_auth(&req, policy, "BLUETOOTH_CONNECT")?;
                let addr = validate_mac_address(req.address.as_deref().unwrap_or(""))?;
                let services = bridge.list_gatt(true, &addr)?;
                Ok(gatt_to_json(&services))
            }
            // Explicit unconditional denial of privileged host D-Bus operations.
            "raw_dbus_call"
            | "set_adapter_power"
            | "reset_adapter"
            | "set_device_trusted"
            | "set_device_blocked"
            | "set_adapter_discoverable"
            | "set_adapter_pairable"
            | "set_adapter_alias"
            | "register_agent" => Err(BluetoothError::PermissionDenied(
                "UNRESTRICTED_HOST_DBUS_FORBIDDEN",
            )),
            other => Err(BluetoothError::InvalidState(format!(
                "unsupported IPC op: {other}"
            ))),
        }
    })();

    match result {
        Ok(data_json) => format!("{{\"ok\":true,\"data\":{data_json}}}"),
        Err(err) => {
            eprintln!("mai-bluetooth-bridge IPC error: {err}");
            let (code, safe_msg) = sanitize_ipc_error(&err);
            sanitized_error_json(code, &safe_msg)
        }
    }
}

/// Dispatch one IPC request with default `HostPolicy { allow_host_access: true }`.
///
/// Retained for backwards compatibility and unit tests; production callers should
/// use [`handle_ipc_line_with_policy`] with a peer-authenticated [`HostPolicy`].
pub fn handle_ipc_line<B: BluetoothBackend>(bridge: &mut BluetoothBridge<B>, line: &str) -> String {
    handle_ipc_line_with_policy(
        bridge,
        line,
        HostPolicy {
            allow_host_access: true,
        },
    )
}

fn serve_ipc_loop<R, W, C, D>(
    reader: &mut R,
    writer: &mut W,
    mut can_continue: C,
    mut dispatch: D,
) -> std::io::Result<usize>
where
    R: BufRead,
    W: Write,
    C: FnMut(usize) -> bool,
    D: FnMut(&str) -> String,
{
    let mut handled = 0usize;
    while can_continue(handled) {
        match read_bounded_line(reader, MAX_IPC_LINE_BYTES)? {
            BoundedLine::Eof => break,
            BoundedLine::TooLong => {
                eprintln!(
                    "mai-bluetooth-bridge IPC error: incoming request exceeded {MAX_IPC_LINE_BYTES} bytes"
                );
                let resp = sanitized_error_json(
                    "INVALID_REQUEST",
                    "IPC request exceeds maximum line size",
                );
                if writeln!(writer, "{resp}").is_err() || writer.flush().is_err() {
                    break;
                }
            }
            BoundedLine::InvalidUtf8 => {
                eprintln!("mai-bluetooth-bridge IPC error: incoming request was not valid UTF-8");
                let resp =
                    sanitized_error_json("INVALID_REQUEST", "IPC request is not valid UTF-8");
                if writeln!(writer, "{resp}").is_err() || writer.flush().is_err() {
                    break;
                }
            }
            BoundedLine::Line(line) => {
                if line.trim().is_empty() {
                    continue;
                }
                let resp = dispatch(&line);
                if writeln!(writer, "{resp}").is_err() || writer.flush().is_err() {
                    break;
                }
                handled += 1;
            }
        }
    }
    Ok(handled)
}

/// Serve newline-delimited bounded IPC frames over an already-authenticated stream.
///
/// Returns the number of parsed requests processed before EOF or `max_requests` exhaustion.
pub fn serve_ipc_reader_writer<B, R, W>(
    bridge: &mut BluetoothBridge<B>,
    reader: &mut R,
    writer: &mut W,
    policy: HostPolicy,
    max_requests: Option<usize>,
) -> std::io::Result<usize>
where
    B: BluetoothBackend,
    R: BufRead,
    W: Write,
{
    serve_ipc_loop(
        reader,
        writer,
        |handled| max_requests.is_none_or(|limit| handled < limit),
        |line| handle_ipc_line_with_policy(bridge, line, policy),
    )
}

#[cfg(unix)]
mod unix_peer_auth {
    use super::*;

    /// Kernel-verified Unix domain socket peer identity (`SO_PEERCRED`).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct PeerCredentials {
        pub pid: i32,
        pub uid: u32,
        pub gid: u32,
    }

    /// Host authorization policy applied to incoming Unix socket peers.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct PeerPolicy {
        pub allowed_uid: u32,
        pub allowed_gid: Option<u32>,
    }

    /// Bounded server options for [`serve_unix_socket_listener`].
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct UnixServerLimits {
        pub io_timeout: Duration,
        pub max_connections: Option<usize>,
        pub max_requests: Option<usize>,
    }

    impl Default for UnixServerLimits {
        fn default() -> Self {
            Self {
                io_timeout: Duration::from_secs(10),
                max_connections: None,
                max_requests: None,
            }
        }
    }

    #[cfg(target_os = "linux")]
    mod sys {
        pub const SOL_SOCKET: i32 = 1;
        pub const SO_PEERCRED: i32 = 17;

        #[repr(C)]
        #[derive(Clone, Copy)]
        pub struct Ucred {
            pub pid: i32,
            pub uid: u32,
            pub gid: u32,
        }

        // SAFETY: Standard Linux C library symbols verified against this host's ABI.
        unsafe extern "C" {
            pub fn getsockopt(
                sockfd: i32,
                level: i32,
                optname: i32,
                optval: *mut core::ffi::c_void,
                optlen: *mut u32,
            ) -> i32;
            pub fn geteuid() -> u32;
            pub fn getegid() -> u32;
        }
    }

    /// Effective UID of the current process.
    pub fn current_euid() -> u32 {
        #[cfg(target_os = "linux")]
        {
            // SAFETY: `geteuid` is an infallible POSIX process identity getter.
            unsafe { sys::geteuid() }
        }
        #[cfg(not(target_os = "linux"))]
        {
            u32::MAX
        }
    }

    /// Effective GID of the current process.
    pub fn current_egid() -> u32 {
        #[cfg(target_os = "linux")]
        {
            // SAFETY: `getegid` is an infallible POSIX process identity getter.
            unsafe { sys::getegid() }
        }
        #[cfg(not(target_os = "linux"))]
        {
            u32::MAX
        }
    }

    /// Extract kernel-verified peer PID/UID/GID from a connected `UnixStream`.
    pub fn peer_credentials(stream: &UnixStream) -> std::io::Result<PeerCredentials> {
        #[cfg(target_os = "linux")]
        {
            let mut cred = sys::Ucred {
                pid: 0,
                uid: u32::MAX,
                gid: u32::MAX,
            };
            let expected_len = std::mem::size_of::<sys::Ucred>() as u32;
            let mut len = expected_len;
            // SAFETY: `cred` points to writable `sys::Ucred` storage matching `len`.
            let rc = unsafe {
                sys::getsockopt(
                    stream.as_raw_fd(),
                    sys::SOL_SOCKET,
                    sys::SO_PEERCRED,
                    (&mut cred as *mut sys::Ucred).cast(),
                    &mut len,
                )
            };
            if rc != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if len != expected_len {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("unexpected SO_PEERCRED length {len}, expected {expected_len}"),
                ));
            }
            Ok(PeerCredentials {
                pid: cred.pid,
                uid: cred.uid,
                gid: cred.gid,
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = stream;
            Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "SO_PEERCRED peer verification requires Linux",
            ))
        }
    }

    /// Validate kernel peer credentials against [`PeerPolicy`].
    pub fn authorize_peer(creds: PeerCredentials, policy: PeerPolicy) -> Result<(), &'static str> {
        if creds.uid != policy.allowed_uid {
            return Err("peer uid does not match allowed host uid");
        }
        if let Some(expected_gid) = policy.allowed_gid
            && creds.gid != expected_gid
        {
            return Err("peer gid does not match allowed host gid");
        }
        Ok(())
    }

    /// RAII guard that removes a bound Unix socket path when the server exits.
    pub struct UnixSocketGuard {
        path: PathBuf,
    }

    impl Drop for UnixSocketGuard {
        fn drop(&mut self) {
            if let Ok(meta) = std::fs::symlink_metadata(&self.path)
                && !meta.file_type().is_symlink()
                && meta.file_type().is_socket()
            {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }

    /// Bind a Unix domain listener safely without following symlinks or clobbering active sockets.
    pub fn bind_unix_socket_checked(
        path: &Path,
        allowed_gid: Option<u32>,
    ) -> std::io::Result<(UnixListener, UnixSocketGuard)> {
        if path.as_os_str().is_empty()
            || path
                .to_str()
                .is_some_and(|raw| raw.ends_with('/') || raw.starts_with('@'))
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid Unix socket filesystem path",
            ));
        }

        match std::fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!("refusing to use symlinked socket path {}", path.display()),
                ));
            }
            Ok(meta) if meta.file_type().is_socket() => {
                let euid = current_euid();
                if meta.uid() != euid {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!(
                            "existing socket {} is owned by UID {}, expected {}",
                            path.display(),
                            meta.uid(),
                            euid
                        ),
                    ));
                }
                match UnixStream::connect(path) {
                    Ok(_) => {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::AddrInUse,
                            format!(
                                "another bridge listener is already active at {}",
                                path.display()
                            ),
                        ));
                    }
                    Err(err)
                        if matches!(
                            err.kind(),
                            std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::NotFound
                        ) =>
                    {
                        std::fs::remove_file(path)?;
                    }
                    Err(err) => return Err(err),
                }
            }
            Ok(_) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    format!("refusing to replace non-socket path {}", path.display()),
                ));
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(err),
        }

        let listener = UnixListener::bind(path)?;
        let guard = UnixSocketGuard {
            path: path.to_path_buf(),
        };
        let mode = if allowed_gid.is_some() { 0o660 } else { 0o600 };
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
        Ok((listener, guard))
    }

    /// Serve bounded JSON-line IPC connections from `listener`, authenticating every
    /// accepted connection via `SO_PEERCRED` before reading any guest payload.
    pub fn serve_unix_socket_listener<B: BluetoothBackend + Send>(
        bridge: &mut BluetoothBridge<B>,
        listener: &UnixListener,
        peer_policy: PeerPolicy,
        host_policy: HostPolicy,
        limits: UnixServerLimits,
    ) -> std::io::Result<()> {
        let shared_bridge = std::sync::Mutex::new(bridge);
        let shared_req_count = std::sync::atomic::AtomicUsize::new(0);
        let bridge_ref = &shared_bridge;
        let req_count_ref = &shared_req_count;

        std::thread::scope(|scope| {
            let mut conns = 0usize;
            loop {
                if let Some(max_c) = limits.max_connections
                    && conns >= max_c
                {
                    break;
                }
                if let Some(max_r) = limits.max_requests
                    && req_count_ref.load(std::sync::atomic::Ordering::Acquire) >= max_r
                {
                    break;
                }

                let (mut stream, _) = listener.accept()?;
                conns += 1;
                let _ = stream.set_read_timeout(Some(limits.io_timeout));
                let _ = stream.set_write_timeout(Some(limits.io_timeout));

                let peer_allowed = match peer_credentials(&stream) {
                    Ok(creds) => match authorize_peer(creds, peer_policy) {
                        Ok(()) => true,
                        Err(reason) => {
                            eprintln!(
                                "mai-bluetooth-bridge rejected peer pid={} uid={} gid={}: {reason}",
                                creds.pid, creds.uid, creds.gid
                            );
                            false
                        }
                    },
                    Err(err) => {
                        eprintln!("mai-bluetooth-bridge SO_PEERCRED inspection failed: {err}");
                        false
                    }
                };

                if !peer_allowed {
                    let deny = sanitized_error_json(
                        "UNAUTHORIZED_PEER",
                        "peer credentials rejected by host socket policy",
                    );
                    let _ = writeln!(stream, "{deny}");
                    let _ = stream.flush();
                    continue;
                }

                let effective_policy = HostPolicy {
                    allow_host_access: host_policy.allow_host_access && peer_allowed,
                };
                scope.spawn(move || {
                    let Ok(cloned) = stream.try_clone() else {
                        return;
                    };
                    let mut reader = std::io::BufReader::new(cloned);
                    let _ = serve_ipc_loop(
                        &mut reader,
                        &mut stream,
                        |_| {
                            limits.max_requests.is_none_or(|limit| {
                                req_count_ref.load(std::sync::atomic::Ordering::Acquire) < limit
                            })
                        },
                        |line| {
                            let mut guard =
                                bridge_ref.lock().unwrap_or_else(|err| err.into_inner());
                            let resp =
                                handle_ipc_line_with_policy(&mut guard, line, effective_policy);
                            req_count_ref.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                            resp
                        },
                    );
                });
            }
            Ok(())
        })
    }
}

#[cfg(unix)]
pub use unix_peer_auth::{
    PeerCredentials, PeerPolicy, UnixServerLimits, UnixSocketGuard, authorize_peer,
    bind_unix_socket_checked, current_egid, current_euid, peer_credentials,
    serve_unix_socket_listener,
};
