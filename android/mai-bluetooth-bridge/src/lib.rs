//! MAI Bluetooth Bridge (Linux BlueZ host <-> Android container guest).
//!
//! Separates host BlueZ adapter ownership from Android guest access so that
//! Android applications cannot obtain unrestricted host D-Bus / BlueZ admin
//! privileges. Supports both Bluetooth Classic and BLE (including GATT
//! service/characteristic/descriptor enumeration) with a real
//! [`bluez_dbus::BluezDbusBackend`] and a mockable [`BluetoothBackend`] trait
//! for hardware-free verification.

pub mod android_ipc;
pub mod bluez_dbus;

use std::collections::BTreeMap;
use std::fmt;

/// Transport technology supported by a Bluetooth device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BluetoothTransport {
    Classic,
    Ble,
    DualMode,
}

/// Discovery transport filter passed to BlueZ `Adapter1.SetDiscoveryFilter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiscoveryTransport {
    #[default]
    Auto,
    BrEdr,
    Le,
}

impl DiscoveryTransport {
    /// BlueZ `SetDiscoveryFilter` `"Transport"` dictionary value.
    pub fn as_bluez_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::BrEdr => "bredr",
            Self::Le => "le",
        }
    }

    /// Parse a CLI or IPC transport value (`"auto"`, `"bredr"`, `"le"`).
    pub fn parse(s: &str) -> Result<Self, BluetoothError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "bredr" => Ok(Self::BrEdr),
            "le" => Ok(Self::Le),
            other => Err(BluetoothError::InvalidState(format!(
                "unsupported discovery transport: {other}"
            ))),
        }
    }
}

/// Connection lifecycle state synchronized between host BlueZ and Android.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Connected,
    Disconnecting,
}

/// Host BlueZ adapter state exposed read-only to the bridge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothAdapter {
    pub id: String,
    pub address: String,
    pub powered: bool,
    pub discovering: bool,
    pub supports_ble: bool,
    pub supports_classic: bool,
}

/// Discovered remote Bluetooth device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothDevice {
    pub address: String,
    pub name: String,
    pub transport: BluetoothTransport,
    pub paired: bool,
    pub bonded: bool,
    pub trusted: bool,
    pub services_resolved: bool,
    pub state: ConnectionState,
    pub rssi: Option<i16>,
}

/// Errors returned by the MAI Bluetooth Bridge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BluetoothError {
    /// Caller lacks required Bluetooth permission.
    PermissionDenied(&'static str),
    /// No powered host Bluetooth adapter is available.
    AdapterUnavailable,
    /// Target device address is invalid or unknown.
    DeviceNotFound(String),
    /// Invalid pairing or connection state transition.
    InvalidState(String),
}

impl fmt::Display for BluetoothError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PermissionDenied(msg) => write!(f, "bluetooth permission denied: {msg}"),
            Self::AdapterUnavailable => write!(f, "host BlueZ adapter unavailable"),
            Self::DeviceNotFound(addr) => write!(f, "bluetooth device not found: {addr}"),
            Self::InvalidState(msg) => write!(f, "invalid bluetooth state: {msg}"),
        }
    }
}

impl std::error::Error for BluetoothError {}

/// Discovered GATT descriptor metadata (`org.bluez.GattDescriptor1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GattDescriptor {
    pub path: String,
    pub uuid: String,
}

/// Discovered GATT characteristic metadata with attached descriptors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GattCharacteristic {
    pub path: String,
    pub uuid: String,
    pub flags: Vec<String>,
    pub descriptors: Vec<GattDescriptor>,
}

/// Discovered GATT service metadata with attached characteristics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GattService {
    pub path: String,
    pub uuid: String,
    pub primary: bool,
    pub characteristics: Vec<GattCharacteristic>,
}

/// Abstract backend implemented by a real BlueZ D-Bus adapter or test mock.
pub trait BluetoothBackend {
    fn adapter(&self) -> Result<BluetoothAdapter, BluetoothError>;
    fn list_devices(&self) -> Result<Vec<BluetoothDevice>, BluetoothError>;
    fn set_discovery_filter(
        &mut self,
        _transport: DiscoveryTransport,
    ) -> Result<(), BluetoothError> {
        Ok(())
    }
    fn start_discovery(&mut self) -> Result<(), BluetoothError>;
    fn stop_discovery(&mut self) -> Result<(), BluetoothError>;
    fn pair(&mut self, address: &str) -> Result<BluetoothDevice, BluetoothError>;
    fn connect(&mut self, address: &str) -> Result<BluetoothDevice, BluetoothError>;
    fn disconnect(&mut self, address: &str) -> Result<BluetoothDevice, BluetoothError>;
    fn cancel_pairing(&mut self, _address: &str) -> Result<(), BluetoothError> {
        Err(BluetoothError::InvalidState(
            "cancel_pairing not supported by backend".to_string(),
        ))
    }
    fn remove_device(&mut self, _address: &str) -> Result<(), BluetoothError> {
        Err(BluetoothError::InvalidState(
            "remove_device not supported by backend".to_string(),
        ))
    }
    fn list_gatt(&self, _address: &str) -> Result<Vec<GattService>, BluetoothError> {
        Ok(Vec::new())
    }
}

/// Security-enforcing Bluetooth bridge mediating between host BlueZ and Android.
pub struct BluetoothBridge<B: BluetoothBackend> {
    backend: B,
}

impl<B: BluetoothBackend> BluetoothBridge<B> {
    pub fn new(backend: B) -> Self {
        Self { backend }
    }

    /// Borrow the underlying backend (primarily for diagnostics and tests).
    pub fn backend(&self) -> &B {
        &self.backend
    }

    /// Query host adapter status (requires `has_bluetooth_permission`).
    pub fn adapter_status(
        &self,
        has_bluetooth_permission: bool,
    ) -> Result<BluetoothAdapter, BluetoothError> {
        if !has_bluetooth_permission {
            return Err(BluetoothError::PermissionDenied("BLUETOOTH"));
        }
        self.backend.adapter()
    }

    /// Enumerate discovered Classic and BLE devices using the default (`Auto`) transport.
    pub fn discover_devices(
        &mut self,
        has_bluetooth_permission: bool,
    ) -> Result<Vec<BluetoothDevice>, BluetoothError> {
        self.discover_devices_with_transport(has_bluetooth_permission, DiscoveryTransport::Auto)
    }

    /// Enumerate discovered devices using a specific [`DiscoveryTransport`] filter.
    ///
    /// Guarantees `stop_discovery()` executes in cleanup whenever `start_discovery()`
    /// succeeded, even if `list_devices()` returns an error.
    pub fn discover_devices_with_transport(
        &mut self,
        has_bluetooth_permission: bool,
        transport: DiscoveryTransport,
    ) -> Result<Vec<BluetoothDevice>, BluetoothError> {
        if !has_bluetooth_permission {
            return Err(BluetoothError::PermissionDenied("BLUETOOTH_SCAN"));
        }
        let adapter = self.backend.adapter()?;
        if !adapter.powered {
            return Err(BluetoothError::AdapterUnavailable);
        }
        if transport != DiscoveryTransport::Auto {
            self.backend.set_discovery_filter(transport)?;
        }
        self.backend.start_discovery()?;
        let list_res = self.backend.list_devices();
        let stop_res = self.backend.stop_discovery();
        match (list_res, stop_res) {
            (Ok(devices), Ok(())) => Ok(devices),
            (Err(list_err), _) => Err(list_err),
            (Ok(_), Err(stop_err)) => Err(stop_err),
        }
    }

    /// Pair with a discovered device using host-mediated authorization.
    pub fn pair_device(
        &mut self,
        has_bluetooth_permission: bool,
        address: &str,
    ) -> Result<BluetoothDevice, BluetoothError> {
        if !has_bluetooth_permission {
            return Err(BluetoothError::PermissionDenied("BLUETOOTH_CONNECT"));
        }
        self.backend.pair(address)
    }

    /// Connect to a device (BLE may connect unpaired; Classic/DualMode requires pairing/bonding).
    pub fn connect_device(
        &mut self,
        has_bluetooth_permission: bool,
        address: &str,
    ) -> Result<BluetoothDevice, BluetoothError> {
        if !has_bluetooth_permission {
            return Err(BluetoothError::PermissionDenied("BLUETOOTH_CONNECT"));
        }
        self.backend.connect(address)
    }

    /// Disconnect an active device.
    pub fn disconnect_device(
        &mut self,
        has_bluetooth_permission: bool,
        address: &str,
    ) -> Result<BluetoothDevice, BluetoothError> {
        if !has_bluetooth_permission {
            return Err(BluetoothError::PermissionDenied("BLUETOOTH_CONNECT"));
        }
        self.backend.disconnect(address)
    }

    /// List already-known Classic and BLE devices without toggling discovery.
    pub fn list_devices(
        &self,
        has_bluetooth_permission: bool,
    ) -> Result<Vec<BluetoothDevice>, BluetoothError> {
        if !has_bluetooth_permission {
            return Err(BluetoothError::PermissionDenied("BLUETOOTH_SCAN"));
        }
        self.backend.list_devices()
    }

    /// List bonded or paired devices (requires `BLUETOOTH_CONNECT`, no scan/location needed).
    pub fn list_bonded_devices(
        &self,
        has_bluetooth_permission: bool,
    ) -> Result<Vec<BluetoothDevice>, BluetoothError> {
        if !has_bluetooth_permission {
            return Err(BluetoothError::PermissionDenied("BLUETOOTH_CONNECT"));
        }
        Ok(self
            .backend
            .list_devices()?
            .into_iter()
            .filter(|d| d.bonded || d.paired)
            .collect())
    }

    /// Cancel an active pairing request.
    pub fn cancel_pairing(
        &mut self,
        has_bluetooth_permission: bool,
        address: &str,
    ) -> Result<(), BluetoothError> {
        if !has_bluetooth_permission {
            return Err(BluetoothError::PermissionDenied("BLUETOOTH_CONNECT"));
        }
        self.backend.cancel_pairing(address)
    }

    /// Remove a cached or paired device from the adapter.
    pub fn remove_device(
        &mut self,
        has_bluetooth_permission: bool,
        address: &str,
    ) -> Result<(), BluetoothError> {
        if !has_bluetooth_permission {
            return Err(BluetoothError::PermissionDenied("BLUETOOTH_CONNECT"));
        }
        self.backend.remove_device(address)
    }

    /// Enumerate GATT services, characteristics, and descriptors for a BLE/dual-mode device.
    pub fn list_gatt(
        &self,
        has_bluetooth_permission: bool,
        address: &str,
    ) -> Result<Vec<GattService>, BluetoothError> {
        if !has_bluetooth_permission {
            return Err(BluetoothError::PermissionDenied("BLUETOOTH_CONNECT"));
        }
        self.backend.list_gatt(address)
    }
}

/// In-memory mock BlueZ backend for deterministic hardware-free testing.
#[derive(Debug, Default)]
pub struct MockBluezBackend {
    pub adapter: Option<BluetoothAdapter>,
    pub devices: BTreeMap<String, BluetoothDevice>,
    pub discovery_filter: DiscoveryTransport,
}

impl BluetoothBackend for MockBluezBackend {
    fn adapter(&self) -> Result<BluetoothAdapter, BluetoothError> {
        self.adapter
            .clone()
            .ok_or(BluetoothError::AdapterUnavailable)
    }

    fn list_devices(&self) -> Result<Vec<BluetoothDevice>, BluetoothError> {
        Ok(self.devices.values().cloned().collect())
    }

    fn set_discovery_filter(
        &mut self,
        transport: DiscoveryTransport,
    ) -> Result<(), BluetoothError> {
        self.discovery_filter = transport;
        Ok(())
    }

    fn start_discovery(&mut self) -> Result<(), BluetoothError> {
        let adapter = self
            .adapter
            .as_mut()
            .ok_or(BluetoothError::AdapterUnavailable)?;
        adapter.discovering = true;
        Ok(())
    }

    fn stop_discovery(&mut self) -> Result<(), BluetoothError> {
        let adapter = self
            .adapter
            .as_mut()
            .ok_or(BluetoothError::AdapterUnavailable)?;
        adapter.discovering = false;
        Ok(())
    }

    fn pair(&mut self, address: &str) -> Result<BluetoothDevice, BluetoothError> {
        let dev = self
            .devices
            .get_mut(address)
            .ok_or_else(|| BluetoothError::DeviceNotFound(address.to_string()))?;
        dev.paired = true;
        dev.bonded = true;
        Ok(dev.clone())
    }

    fn connect(&mut self, address: &str) -> Result<BluetoothDevice, BluetoothError> {
        let dev = self
            .devices
            .get_mut(address)
            .ok_or_else(|| BluetoothError::DeviceNotFound(address.to_string()))?;
        if dev.transport != BluetoothTransport::Ble && !(dev.paired || dev.bonded) {
            return Err(BluetoothError::InvalidState(format!(
                "device {address} must be paired before connecting"
            )));
        }
        dev.state = ConnectionState::Connected;
        Ok(dev.clone())
    }

    fn disconnect(&mut self, address: &str) -> Result<BluetoothDevice, BluetoothError> {
        let dev = self
            .devices
            .get_mut(address)
            .ok_or_else(|| BluetoothError::DeviceNotFound(address.to_string()))?;
        dev.state = ConnectionState::Disconnected;
        Ok(dev.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn sample_mock() -> MockBluezBackend {
        let mut backend = MockBluezBackend {
            adapter: Some(BluetoothAdapter {
                id: "hci0".to_string(),
                address: "AA:BB:CC:DD:EE:FF".to_string(),
                powered: true,
                discovering: false,
                supports_ble: true,
                supports_classic: true,
            }),
            devices: BTreeMap::new(),
            discovery_filter: DiscoveryTransport::Auto,
        };
        backend.devices.insert(
            "11:22:33:44:55:66".to_string(),
            BluetoothDevice {
                address: "11:22:33:44:55:66".to_string(),
                name: "Test Headphones".to_string(),
                transport: BluetoothTransport::Classic,
                paired: false,
                bonded: false,
                trusted: false,
                services_resolved: false,
                state: ConnectionState::Disconnected,
                rssi: Some(-55),
            },
        );
        backend.devices.insert(
            "22:33:44:55:66:77".to_string(),
            BluetoothDevice {
                address: "22:33:44:55:66:77".to_string(),
                name: "BLE Sensor".to_string(),
                transport: BluetoothTransport::Ble,
                paired: false,
                bonded: false,
                trusted: false,
                services_resolved: true,
                state: ConnectionState::Disconnected,
                rssi: Some(-70),
            },
        );
        backend
    }

    struct FailingListBackend {
        inner: MockBluezBackend,
        stop_called: bool,
    }

    impl BluetoothBackend for FailingListBackend {
        fn adapter(&self) -> Result<BluetoothAdapter, BluetoothError> {
            self.inner.adapter()
        }
        fn list_devices(&self) -> Result<Vec<BluetoothDevice>, BluetoothError> {
            Err(BluetoothError::InvalidState(
                "simulated GetManagedObjects failure".to_string(),
            ))
        }
        fn set_discovery_filter(
            &mut self,
            transport: DiscoveryTransport,
        ) -> Result<(), BluetoothError> {
            self.inner.set_discovery_filter(transport)
        }
        fn start_discovery(&mut self) -> Result<(), BluetoothError> {
            self.inner.start_discovery()
        }
        fn stop_discovery(&mut self) -> Result<(), BluetoothError> {
            self.stop_called = true;
            self.inner.stop_discovery()
        }
        fn pair(&mut self, address: &str) -> Result<BluetoothDevice, BluetoothError> {
            self.inner.pair(address)
        }
        fn connect(&mut self, address: &str) -> Result<BluetoothDevice, BluetoothError> {
            self.inner.connect(address)
        }
        fn disconnect(&mut self, address: &str) -> Result<BluetoothDevice, BluetoothError> {
            self.inner.disconnect(address)
        }
    }

    #[test]
    fn enforces_bluetooth_permission_boundaries() {
        let mut bridge = BluetoothBridge::new(sample_mock());
        assert!(matches!(
            bridge.adapter_status(false),
            Err(BluetoothError::PermissionDenied("BLUETOOTH"))
        ));
        assert!(matches!(
            bridge.discover_devices(false),
            Err(BluetoothError::PermissionDenied("BLUETOOTH_SCAN"))
        ));
        assert!(matches!(
            bridge.pair_device(false, "11:22:33:44:55:66"),
            Err(BluetoothError::PermissionDenied("BLUETOOTH_CONNECT"))
        ));
        assert!(matches!(
            bridge.list_bonded_devices(false),
            Err(BluetoothError::PermissionDenied("BLUETOOTH_CONNECT"))
        ));
    }

    #[test]
    fn discovers_classic_and_ble_and_stops_discovery() {
        let mut bridge = BluetoothBridge::new(sample_mock());
        let devices = bridge
            .discover_devices_with_transport(true, DiscoveryTransport::Le)
            .expect("discover");
        assert_eq!(devices.len(), 2);
        assert!(
            devices
                .iter()
                .any(|d| d.transport == BluetoothTransport::Classic)
        );
        assert!(
            devices
                .iter()
                .any(|d| d.transport == BluetoothTransport::Ble)
        );
        assert!(!bridge.adapter_status(true).expect("adapter").discovering);
        assert_eq!(bridge.backend().discovery_filter, DiscoveryTransport::Le);
    }

    #[test]
    fn stop_discovery_always_runs_when_list_devices_fails() {
        let failing = FailingListBackend {
            inner: sample_mock(),
            stop_called: false,
        };
        let mut bridge = BluetoothBridge::new(failing);
        let err = bridge
            .discover_devices(true)
            .expect_err("list_devices must fail");
        assert!(matches!(err, BluetoothError::InvalidState(_)));
        assert!(
            bridge.backend().stop_called,
            "stop_discovery must execute in cleanup"
        );
        assert!(!bridge.adapter_status(true).expect("adapter").discovering);
    }

    #[test]
    fn classic_requires_pairing_while_ble_allows_unpaired_connect() {
        let mut bridge = BluetoothBridge::new(sample_mock());
        // Classic unpaired is rejected
        assert!(matches!(
            bridge.connect_device(true, "11:22:33:44:55:66"),
            Err(BluetoothError::InvalidState(_))
        ));
        // BLE unpaired is allowed
        let ble_conn = bridge
            .connect_device(true, "22:33:44:55:66:77")
            .expect("unpaired BLE connect");
        assert_eq!(ble_conn.state, ConnectionState::Connected);
        assert!(!ble_conn.paired);

        // Classic connects after pairing
        let paired = bridge.pair_device(true, "11:22:33:44:55:66").expect("pair");
        assert!(paired.paired);
        assert!(paired.bonded);
        let connected = bridge
            .connect_device(true, "11:22:33:44:55:66")
            .expect("connect");
        assert_eq!(connected.state, ConnectionState::Connected);
        let disconnected = bridge
            .disconnect_device(true, "11:22:33:44:55:66")
            .expect("disconnect");
        assert_eq!(disconnected.state, ConnectionState::Disconnected);

        // Bonded devices returns only the paired/bonded Classic device
        let bonded = bridge.list_bonded_devices(true).expect("list_bonded");
        assert_eq!(bonded.len(), 1);
        assert_eq!(bonded[0].address, "11:22:33:44:55:66");
    }

    #[test]
    fn fails_closed_when_adapter_absent() {
        let mut bridge = BluetoothBridge::new(MockBluezBackend::default());
        assert!(matches!(
            bridge.discover_devices(true),
            Err(BluetoothError::AdapterUnavailable)
        ));
    }

    #[test]
    fn parses_bluez_588_gvariant_traps_and_gatt_descriptors() {
        let sample = concat!(
            "({objectpath '/org/bluez': {'org.bluez.AgentManager1': {}}, ",
            "'/org/bluez/hci0': {'org.bluez.Adapter1': {'Address': <'AA:BB:CC:DD:EE:FF'>, ",
            "'Powered': <boolean true>, 'Discovering': <false>, 'Class': <uint32 0x7c010c>, ",
            "'Roles': <['central', 'peripheral']>, 'ExperimentalFeatures': <@as []>, ",
            "'EmptyDict': <@a{sv} {}>, 'EmptyTuple': <()>, 'SigField': <signature 'a{sv}'>, ",
            "'HandleField': <handle 0>, 'MaybeField': <just string 'ok'>, ",
            "'BoolMap': <{boolean true: <'yes'>, boolean false: <'no'>}>}, ",
            "'org.bluez.GattManager1': {}, 'org.bluez.LEAdvertisingManager1': {}}, ",
            "'/org/bluez/hci0/dev_11_22_33_44_55_66': {'org.bluez.Device1': {",
            "'Address': <'11:22:33:44:55:66'>, 'Alias': <'Karl’s AirPods Pro'>, ",
            "'Name': <'Karl\\u2019s AirPods Pro'>, 'Class': <uint32 0x240404>, ",
            "'Paired': <true>, 'Bonded': <true>, 'Trusted': <true>, 'Connected': <false>, ",
            "'ServicesResolved': <false>, 'RSSI': <int16 -52>, ",
            "'ManufacturerData': <{uint16 76: <[byte 0x10, 0x05, 0x01]>}>, ",
            "'UUIDs': <['0000110b-0000-1000-8000-00805f9b34fb']>}}, ",
            "'/org/bluez/hci0/dev_22_33_44_55_66_77': {'org.bluez.Device1': {",
            "'Address': <'22:33:44:55:66:77'>, 'Name': <'HR\\u2019s Sensor \\U0001F493'>, ",
            "'AddressType': <'public'>, 'Appearance': <uint16 832>, ",
            "'Paired': <false>, 'Bonded': <false>, 'Trusted': <false>, 'Connected': <true>, ",
            "'ServicesResolved': <true>, 'RSSI': <int16 -67>, ",
            "'AdvertisingData': <{byte 0x16: <b'\\001 }>' >, byte 0xff: <b\"a\\b\\f\\v\\a }>\">}>, ",
            "'UUIDs': <['0000180d-0000-1000-8000-00805f9b34fb']>}}, ",
            "'/org/bluez/hci0/dev_22_33_44_55_66_77/service0001': {'org.bluez.GattService1': {",
            "'UUID': <'0000180d-0000-1000-8000-00805f9b34fb'>, 'Primary': <true>, ",
            "'Device': <objectpath '/org/bluez/hci0/dev_22_33_44_55_66_77'>}}, ",
            "'/org/bluez/hci0/dev_22_33_44_55_66_77/service0001/char0002': {'org.bluez.GattCharacteristic1': {",
            "'UUID': <'00002a37-0000-1000-8000-00805f9b34fb'>, ",
            "'Service': <objectpath '/org/bluez/hci0/dev_22_33_44_55_66_77/service0001'>, ",
            "'Flags': <['notify']>}}, ",
            "'/org/bluez/hci0/dev_22_33_44_55_66_77/service0001/char0002/desc0003': {'org.bluez.GattDescriptor1': {",
            "'UUID': <'00002902-0000-1000-8000-00805f9b34fb'>, ",
            "'Characteristic': <objectpath '/org/bluez/hci0/dev_22_33_44_55_66_77/service0001/char0002'>}}},)"
        );
        let snap = bluez_dbus::parse_managed_objects(sample).expect("parse BlueZ 5.88 gvariant");
        assert!(snap.agent_manager_available);
        let hci0 = &snap.adapters["/org/bluez/hci0"];
        assert!(hci0.powered);
        assert!(hci0.supports_ble);
        assert!(hci0.supports_classic);
        assert_eq!(snap.devices.len(), 2);

        let (_, classic) = &snap.devices["/org/bluez/hci0/dev_11_22_33_44_55_66"];
        assert_eq!(classic.name, "Karl’s AirPods Pro");
        assert_eq!(classic.transport, BluetoothTransport::Classic);
        assert!(classic.paired);
        assert!(classic.bonded);
        assert!(classic.trusted);
        assert!(!classic.services_resolved);
        assert_eq!(classic.rssi, Some(-52));

        let (_, ble) = &snap.devices["/org/bluez/hci0/dev_22_33_44_55_66_77"];
        assert_eq!(ble.name, "HR’s Sensor 💓");
        assert_eq!(ble.transport, BluetoothTransport::Ble);
        assert_eq!(ble.state, ConnectionState::Connected);
        assert!(ble.services_resolved);

        assert_eq!(snap.gatt_services.len(), 1);
        assert_eq!(snap.gatt_services[0].1.characteristics.len(), 1);
        let chr = &snap.gatt_services[0].1.characteristics[0];
        assert_eq!(chr.flags, vec!["notify"]);
        assert_eq!(chr.descriptors.len(), 1);
        assert_eq!(
            chr.descriptors[0].uuid,
            "00002902-0000-1000-8000-00805f9b34fb"
        );
    }

    #[test]
    fn gvariant_rejects_unclosed_variant_and_tuple() {
        assert!(
            bluez_dbus::parse_managed_objects("({'/org/bluez': {'a': <'unclosed'}},)").is_err()
        );
        assert!(bluez_dbus::parse_managed_objects("({'/org/bluez': {}}").is_err());
        // Empty tuple alone is valid GVariant, rejected as non-dict root by parse_managed_objects
        assert!(bluez_dbus::parse_managed_objects("()").is_err());
    }

    #[test]
    fn adapter_supports_ble_does_not_assume_empty_roles_means_ble() {
        let classic_only = "({'/org/bluez/hci0': {'org.bluez.Adapter1': {'Address': <'AA:BB:CC:DD:EE:FF'>, 'Powered': <true>, 'Discovering': <false>, 'Class': <uint32 0x000104>, 'Roles': <@as []>}}},)";
        let snap = bluez_dbus::parse_managed_objects(classic_only).expect("parse classic-only");
        let hci0 = &snap.adapters["/org/bluez/hci0"];
        assert!(!hci0.supports_ble);
        assert!(hci0.supports_classic);

        let ble_via_adv = "({'/org/bluez/hci0': {'org.bluez.Adapter1': {'Address': <'AA:BB:CC:DD:EE:FF'>, 'Powered': <true>, 'Discovering': <false>, 'Class': <uint32 0>}, 'org.bluez.LEAdvertisingManager1': {}}},)";
        let snap2 = bluez_dbus::parse_managed_objects(ble_via_adv).expect("parse ble-only");
        let hci0_ble = &snap2.adapters["/org/bluez/hci0"];
        assert!(hci0_ble.supports_ble);
        assert!(!hci0_ble.supports_classic);
    }

    #[test]
    fn validates_mac_object_path_and_uuid_strictly() {
        assert_eq!(
            bluez_dbus::validate_mac_address("aa:bb:cc:dd:ee:ff").unwrap(),
            "AA:BB:CC:DD:EE:FF"
        );
        assert!(bluez_dbus::validate_mac_address("AA:BB:CC:DD:EE;id").is_err());
        assert!(bluez_dbus::validate_object_path("/org/bluez").is_ok());
        assert!(bluez_dbus::validate_object_path("/org/bluez/hci0/dev_AA_BB").is_ok());
        assert!(bluez_dbus::validate_object_path("/org/bluez_evil/hci0").is_err());
        assert!(bluez_dbus::validate_object_path("/org/bluez/hci0/").is_err());
        assert!(bluez_dbus::validate_object_path("/org/freedesktop/../bluez").is_err());
        assert!(bluez_dbus::validate_uuid("180d").is_ok());
        assert!(bluez_dbus::validate_uuid("0000180D").is_ok());
        assert!(bluez_dbus::validate_uuid("0000180d-0000-1000-8000-00805f9b34fb").is_ok());
        assert!(bluez_dbus::validate_uuid("----").is_err());
        assert!(bluez_dbus::validate_uuid("12345").is_err());
        assert!(bluez_dbus::validate_uuid("bad;uuid").is_err());
    }

    #[test]
    fn ipc_enforces_dual_auth_host_policy_sanitization_and_strict_json() {
        let mut bridge = BluetoothBridge::new(sample_mock());
        let no_host = r#"{"op":"adapter_status","host_authorized":false,"android_permissions":["BLUETOOTH"]}"#;
        let resp_no_host = android_ipc::handle_ipc_line(&mut bridge, no_host);
        assert!(resp_no_host.contains("HOST_POLICY_DENIED"));
        assert!(resp_no_host.contains(r#""code":"PERMISSION_DENIED""#));

        // Host policy denies even if guest claims host_authorized:true
        let guest_claim =
            r#"{"op":"adapter_status","host_authorized":true,"android_permissions":["BLUETOOTH"]}"#;
        let denied = android_ipc::handle_ipc_line_with_policy(
            &mut bridge,
            guest_claim,
            android_ipc::HostPolicy {
                allow_host_access: false,
            },
        );
        assert!(denied.contains("HOST_POLICY_DENIED"));

        let no_loc =
            r#"{"op":"discover","host_authorized":true,"android_permissions":["BLUETOOTH_SCAN"]}"#;
        assert!(android_ipc::handle_ipc_line(&mut bridge, no_loc).contains("ACCESS_FINE_LOCATION"));

        // Expanded forbidden ops
        for forbidden in [
            "raw_dbus_call",
            "set_adapter_power",
            "reset_adapter",
            "set_device_trusted",
            "set_device_blocked",
            "set_adapter_discoverable",
            "set_adapter_pairable",
            "set_adapter_alias",
            "register_agent",
        ] {
            let req = format!(
                r#"{{"op":"{forbidden}","host_authorized":true,"android_permissions":["BLUETOOTH","BLUETOOTH_SCAN","BLUETOOTH_CONNECT","ACCESS_FINE_LOCATION"]}}"#
            );
            assert!(
                android_ipc::handle_ipc_line(&mut bridge, &req)
                    .contains("UNRESTRICTED_HOST_DBUS_FORBIDDEN"),
                "op {forbidden} must be denied"
            );
        }

        // Duplicate JSON keys rejected
        let dup_key = r#"{"op":"adapter_status","host_authorized":false,"host_authorized":true,"android_permissions":["BLUETOOTH"]}"#;
        let dup_resp = android_ipc::handle_ipc_line(&mut bridge, dup_key);
        assert!(dup_resp.contains(r#""ok":false"#));
        assert!(dup_resp.contains("duplicate JSON key"));

        // Trailing commas rejected in objects and arrays
        let trail_obj = r#"{"op":"adapter_status","host_authorized":true,"android_permissions":["BLUETOOTH"],}"#;
        assert!(android_ipc::handle_ipc_line(&mut bridge, trail_obj).contains(r#""ok":false"#));
        let trail_arr = r#"{"op":"adapter_status","host_authorized":true,"android_permissions":["BLUETOOTH",]}"#;
        assert!(android_ipc::handle_ipc_line(&mut bridge, trail_arr).contains(r#""ok":false"#));

        // UTF-8 and \uXXXX / \b / \f JSON string decoding works without mojibake
        let parsed = android_ipc::parse_ipc_request(
            "{\"op\":\"adapter_status\",\"address\":\"Karl’s\\u2019\\b\\f\",\"host_authorized\":true,\"android_permissions\":[\"BLUETOOTH\"]}",
        )
        .expect("parse utf8 json");
        assert_eq!(parsed.address.as_deref(), Some("Karl’s’\u{0008}\u{000c}"));

        // Discover with transport filter & enriched device fields
        let ok = r#"{"op":"discover","transport":"le","host_authorized":true,"android_permissions":["BLUETOOTH_SCAN","ACCESS_FINE_LOCATION"]}"#;
        let resp = android_ipc::handle_ipc_line(&mut bridge, ok);
        assert!(
            resp.starts_with(r#"{"ok":true,"#),
            "unexpected resp: {resp}"
        );
        assert!(resp.contains("Test Headphones"));
        assert!(resp.contains("BLE Sensor"));
        assert!(resp.contains(r#""bonded":false"#));
        assert!(resp.contains(r#""trusted":false"#));
        assert!(resp.contains(r#""services_resolved":true"#));
        assert_eq!(bridge.backend().discovery_filter, DiscoveryTransport::Le);

        // list_bonded requires BLUETOOTH_CONNECT (no location needed)
        let _ = bridge.pair_device(true, "11:22:33:44:55:66").expect("pair");
        let bonded_req = r#"{"op":"list_bonded","host_authorized":true,"android_permissions":["BLUETOOTH_CONNECT"]}"#;
        let bonded_resp = android_ipc::handle_ipc_line(&mut bridge, bonded_req);
        assert!(bonded_resp.starts_with(r#"{"ok":true,"#));
        assert!(bonded_resp.contains("11:22:33:44:55:66"));
        assert!(!bonded_resp.contains("22:33:44:55:66:77"));
    }

    #[test]
    fn bounded_line_reader_discards_oversized_lines_without_desync() {
        let mut payload = vec![b'A'; 100];
        payload.push(b'\n');
        payload.extend_from_slice(b"{\"op\":\"adapter_status\"}\n");
        let mut cur = Cursor::new(payload);
        assert_eq!(
            android_ipc::read_bounded_line(&mut cur, 32).unwrap(),
            android_ipc::BoundedLine::TooLong
        );
        assert_eq!(
            android_ipc::read_bounded_line(&mut cur, 32).unwrap(),
            android_ipc::BoundedLine::Line("{\"op\":\"adapter_status\"}".to_string())
        );
        assert_eq!(
            android_ipc::read_bounded_line(&mut cur, 32).unwrap(),
            android_ipc::BoundedLine::Eof
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn unix_socket_peercred_auth_and_symlink_guards() {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::net::UnixStream;

        // 1. Live kernel SO_PEERCRED on UnixStream::pair matches current process identity.
        let (a, _b) = UnixStream::pair().expect("UnixStream::pair");
        let creds = android_ipc::peer_credentials(&a).expect("SO_PEERCRED");
        let euid = android_ipc::current_euid();
        let egid = android_ipc::current_egid();
        assert_eq!(creds.uid, euid);
        assert_eq!(creds.gid, egid);
        assert_eq!(creds.pid, std::process::id() as i32);
        assert!(
            android_ipc::authorize_peer(
                creds,
                android_ipc::PeerPolicy {
                    allowed_uid: euid,
                    allowed_gid: Some(egid),
                },
            )
            .is_ok()
        );
        assert!(
            android_ipc::authorize_peer(
                creds,
                android_ipc::PeerPolicy {
                    allowed_uid: euid.wrapping_add(1),
                    allowed_gid: None,
                },
            )
            .is_err()
        );

        // 2. Filesystem Unix socket symlink refusal, 0600 mode, and SO_PEERCRED rejection roundtrip.
        let base = std::env::temp_dir().join(format!("mai-bt-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("create temp test dir");
        struct DirCleanup(std::path::PathBuf);
        impl Drop for DirCleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = DirCleanup(base.clone());

        let decoy = base.join("decoy");
        std::fs::write(&decoy, b"keep").unwrap();
        let symlink_sock = base.join("sym.sock");
        std::os::unix::fs::symlink(&decoy, &symlink_sock).unwrap();
        let err = android_ipc::bind_unix_socket_checked(&symlink_sock, None)
            .err()
            .expect("symlinked socket must fail closed");
        assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied);
        assert_eq!(std::fs::read(&decoy).unwrap(), b"keep");

        let real_sock = base.join("bt.sock");
        let (listener, _guard) =
            android_ipc::bind_unix_socket_checked(&real_sock, None).expect("bind real socket");
        let mode = std::fs::metadata(&real_sock).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        let sock_for_client = real_sock.clone();
        let client_thread = std::thread::spawn(move || {
            let mut stream = UnixStream::connect(&sock_for_client).expect("connect to listener");
            writeln!(
                stream,
                "{{\"op\":\"adapter_status\",\"host_authorized\":true,\"android_permissions\":[\"BLUETOOTH\"]}}"
            )
            .unwrap();
            stream.flush().unwrap();
            let mut line = String::new();
            BufReader::new(stream).read_line(&mut line).unwrap();
            line
        });

        let mut bridge = BluetoothBridge::new(sample_mock());
        android_ipc::serve_unix_socket_listener(
            &mut bridge,
            &listener,
            android_ipc::PeerPolicy {
                allowed_uid: euid.wrapping_add(999),
                allowed_gid: None,
            },
            android_ipc::HostPolicy {
                allow_host_access: true,
            },
            android_ipc::UnixServerLimits {
                max_connections: Some(1),
                max_requests: None,
                ..Default::default()
            },
        )
        .expect("serve unauthorized peer");

        let denied = client_thread.join().unwrap();
        assert!(denied.contains("UNAUTHORIZED_PEER"), "got: {denied}");
    }
}
