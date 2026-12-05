//! Real control center backend for quick status and quick actions.

use std::fs;
use std::path::Path;
use std::process::Command;

/// Interface for executing control backend commands.
pub trait ControlRunner {
    /// Run a command and return its standard output.
    fn run(&self, args: &[&str]) -> Result<String, String>;
}

/// Default runner that executes real system commands.
pub struct RealRunner;

impl ControlRunner for RealRunner {
    fn run(&self, args: &[&str]) -> Result<String, String> {
        if args.is_empty() {
            return Err("empty command".to_owned());
        }
        let output = Command::new(args[0])
            .args(&args[1..])
            .output()
            .map_err(|error| format!("failed to execute {}: {}", args[0], error))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            let detail = if stderr.is_empty() {
                format!("{} {} failed", args[0], args[1..].join(" "))
            } else {
                stderr
            };
            return Err(detail);
        }
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }
}

/// Quick network status reported by the control center.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NetworkStatus {
    pub wifi_enabled: bool,
}

/// Quick audio status reported by the control center.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AudioStatus {
    pub volume_percent: Option<u8>,
    pub muted: bool,
}

/// Quick display brightness status reported by the control center.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BrightnessStatus {
    pub percent: Option<u8>,
}

/// Battery information reported by the control center.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BatteryStatus {
    pub present: bool,
    pub percent: Option<u8>,
    pub charging: bool,
}

/// One Wi-Fi network reported by NetworkManager.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal: u8,
    pub security: String,
    pub active: bool,
}

/// One saved NetworkManager connection profile.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SavedConnection {
    pub name: String,
    pub kind: String,
}

/// One Bluetooth device known to BlueZ.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BluetoothDevice {
    pub address: String,
    pub name: String,
    pub connected: bool,
}

/// Usage of one mounted filesystem.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MountUsage {
    pub source: String,
    pub filesystem: String,
    pub total: u64,
    pub used: u64,
    pub available: u64,
    pub mount: String,
}

impl MountUsage {
    /// Used space as a whole percentage, if the size is known.
    pub fn used_percent(&self) -> Option<u8> {
        if self.total == 0 {
            return None;
        }
        let percent = self.used.saturating_mul(100) / self.total;
        u8::try_from(percent.min(100)).ok()
    }
}

/// One physical block device.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BlockDevice {
    pub name: String,
    pub size: u64,
    pub kind: String,
    pub model: String,
}

/// Read-only host and session information.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SystemInfo {
    pub hostname: String,
    pub os: String,
    pub kernel: String,
    pub desktop: String,
    pub uptime: String,
}

/// Control center backend backed by real system commands.
pub struct ControlBackend {
    runner: Box<dyn ControlRunner>,
}

impl ControlBackend {
    pub fn new() -> Self {
        Self {
            runner: Box::new(RealRunner),
        }
    }

    pub fn with_runner(runner: Box<dyn ControlRunner>) -> Self {
        Self { runner }
    }

    /// Query whether Wi-Fi is enabled through NetworkManager.
    pub fn wifi_enabled(&self) -> Result<bool, String> {
        let output = self.runner.run(&["nmcli", "radio", "wifi"])?;
        Ok(is_wifi_enabled(&output))
    }

    /// Enable or disable Wi-Fi through NetworkManager.
    pub fn set_wifi(&self, enabled: bool) -> Result<String, String> {
        let state = if enabled { "on" } else { "off" };
        self.runner.run(&["nmcli", "radio", "wifi", state])
    }

    /// Query whether Bluetooth is powered through bluetoothctl.
    pub fn bluetooth_enabled(&self) -> Result<bool, String> {
        let output = self.runner.run(&["bluetoothctl", "show"])?;
        Ok(bluetoothctl_powered(&output))
    }

    /// Enable or disable Bluetooth through bluetoothctl.
    pub fn set_bluetooth(&self, enabled: bool) -> Result<String, String> {
        let state = if enabled { "on" } else { "off" };
        self.runner.run(&["bluetoothctl", "power", state])
    }

    /// Read current audio volume and mute state through PipeWire/PulseAudio.
    pub fn audio_status(&self) -> Result<AudioStatus, String> {
        let volume = self
            .runner
            .run(&["pactl", "get-sink-volume", "@DEFAULT_SINK"]);
        let muted = self.runner.run(&["pactl", "get-mute", "@DEFAULT_SINK"]);
        Ok(AudioStatus {
            volume_percent: volume.ok().and_then(|output| parse_percentage(&output)),
            muted: muted.map(|output| parse_bool(&output)).unwrap_or(false),
        })
    }

    /// Set the audio sink volume through PipeWire/PulseAudio.
    pub fn set_volume(&self, percent: u8) -> Result<String, String> {
        self.runner.run(&[
            "pactl",
            "set-sink-volume",
            "@DEFAULT_SINK",
            &percent.to_string(),
        ])
    }

    /// Read current brightness through brightnessctl.
    pub fn brightness_status(&self) -> Result<BrightnessStatus, String> {
        let output = self.runner.run(&["brightnessctl", "info"])?;
        Ok(BrightnessStatus {
            percent: parse_current_brightness(&output),
        })
    }

    /// Set brightness through brightnessctl.
    pub fn set_brightness(&self, percent: u8) -> Result<String, String> {
        self.runner
            .run(&["brightnessctl", "set", &percent.to_string()])
    }

    /// Read battery status from the kernel power supply hierarchy.
    pub fn battery_status(&self) -> BatteryStatus {
        battery_status()
    }

    /// List nearby Wi-Fi networks through NetworkManager.
    pub fn wifi_networks(&self) -> Result<Vec<WifiNetwork>, String> {
        let output = self.runner.run(&[
            "nmcli",
            "-t",
            "-f",
            "IN-USE,SSID,SIGNAL,SECURITY",
            "device",
            "wifi",
            "list",
        ])?;
        Ok(parse_wifi_list(&output))
    }

    /// Ask NetworkManager to rescan for Wi-Fi networks.
    pub fn rescan_wifi(&self) -> Result<(), String> {
        self.runner
            .run(&["nmcli", "device", "wifi", "rescan"])
            .map(|_| ())
    }

    /// List saved NetworkManager connection profiles.
    pub fn saved_connections(&self) -> Result<Vec<SavedConnection>, String> {
        let output = self
            .runner
            .run(&["nmcli", "-t", "-f", "NAME,TYPE", "connection", "show"])?;
        Ok(parse_saved_connections(&output))
    }

    /// Activate an existing saved connection profile.
    pub fn activate_connection(&self, name: &str) -> Result<String, String> {
        self.runner.run(&["nmcli", "connection", "up", "id", name])
    }

    /// List Bluetooth devices and their connection state.
    pub fn bluetooth_devices(&self) -> Result<Vec<BluetoothDevice>, String> {
        let all = self.runner.run(&["bluetoothctl", "devices"])?;
        let connected = self
            .runner
            .run(&["bluetoothctl", "devices", "Connected"])
            .unwrap_or_default();
        Ok(parse_bluetooth_devices(&all, &connected))
    }

    /// Connect or disconnect a known Bluetooth device.
    pub fn set_bluetooth_device(&self, address: &str, connect: bool) -> Result<String, String> {
        let verb = if connect { "connect" } else { "disconnect" };
        self.runner.run(&["bluetoothctl", verb, address])
    }

    /// Mute or unmute the default audio sink.
    pub fn set_mute(&self, muted: bool) -> Result<String, String> {
        self.runner.run(&[
            "pactl",
            "set-sink-mute",
            "@DEFAULT_SINK",
            if muted { "1" } else { "0" },
        ])
    }

    /// Name of the default audio sink.
    pub fn audio_sink(&self) -> Result<String, String> {
        let output = self.runner.run(&["pactl", "info"])?;
        Ok(output
            .lines()
            .find_map(|line| line.strip_prefix("Default Sink:"))
            .map(|value| value.trim().to_owned())
            .unwrap_or_else(|| "Default output".to_owned()))
    }

    /// Mounted filesystem usage from `df`.
    pub fn mount_usage(&self) -> Result<Vec<MountUsage>, String> {
        let output =
            self.runner
                .run(&["df", "-B1", "--output=source,fstype,size,used,avail,target"])?;
        Ok(parse_df(&output))
    }

    /// Physical block devices from `lsblk`.
    pub fn block_devices(&self) -> Result<Vec<BlockDevice>, String> {
        let output = self
            .runner
            .run(&["lsblk", "-b", "-d", "-P", "-o", "NAME,SIZE,TYPE,MODEL"])?;
        Ok(parse_lsblk_pairs(&output))
    }

    /// Current power profile from power-profiles-daemon, if present.
    pub fn power_profile(&self) -> Result<String, String> {
        let output = self.runner.run(&["powerprofilesctl", "get"])?;
        Ok(output.trim().to_owned())
    }

    /// Set the power profile through power-profiles-daemon.
    pub fn set_power_profile(&self, profile: &str) -> Result<String, String> {
        self.runner.run(&["powerprofilesctl", "set", profile])
    }
}

/// Read host, kernel, desktop, and uptime information.
pub fn system_info() -> SystemInfo {
    let os = fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                line.strip_prefix("PRETTY_NAME=")
                    .map(|value| value.trim_matches('"').to_owned())
            })
        })
        .unwrap_or_else(|| "Mark Linux".to_owned());
    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|text| text.trim().to_owned())
        .unwrap_or_else(|_| "unknown".to_owned());
    let hostname = fs::read_to_string("/etc/hostname")
        .map(|text| text.trim().to_owned())
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var("HOSTNAME").ok())
        .unwrap_or_else(|| "marklinux".to_owned());
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
                "Hyprland".to_owned()
            } else {
                "Unknown session".to_owned()
            }
        });
    let uptime = fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|text| {
            text.split_whitespace()
                .next()
                .and_then(|value| value.parse::<f64>().ok())
        })
        .map(format_uptime)
        .unwrap_or_else(|| "unknown".to_owned());
    SystemInfo {
        hostname,
        os,
        kernel,
        desktop,
        uptime,
    }
}

fn is_wifi_enabled(output: &str) -> bool {
    output.trim().to_ascii_lowercase() == "enabled"
}

/// Read battery percentage and charging state from the kernel power supply paths.
pub fn battery_status() -> BatteryStatus {
    let capacity = fs::read_to_string(Path::new("/sys/class/power_supply/BAT0/capacity"))
        .ok()
        .and_then(|text| parse_percentage(&text));
    let charging = fs::read_to_string(Path::new("/sys/class/power_supply/BAT0/status"))
        .map(|text| parse_bool(&text))
        .unwrap_or(false);
    BatteryStatus {
        present: capacity.is_some(),
        percent: capacity,
        charging,
    }
}

fn parse_bool(text: &str) -> bool {
    text.trim().to_ascii_lowercase() == "yes"
}

/// Parse a percentage value such as `45%` or `45.00%` into a whole number.
pub fn parse_percentage(text: &str) -> Option<u8> {
    let numeric = text.trim().trim_end_matches('%');
    let value = numeric.parse::<f64>().ok()?;
    u8::try_from(value.round() as u32).ok()
}

/// Extract the current brightness percentage from `brightnessctl info` output.
pub fn parse_current_brightness(output: &str) -> Option<u8> {
    for line in output.lines() {
        if let Some((key, value)) = line.split_once(':') {
            if key.trim().to_ascii_lowercase() == "current brightness" {
                return value
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .and_then(|v| u8::try_from(v.round() as u32).ok());
            }
        }
    }
    None
}

/// Parse the `Powered:` line of `bluetoothctl show` output.
pub fn bluetoothctl_powered(output: &str) -> bool {
    output.lines().any(|line| {
        let trimmed = line.trim().to_ascii_lowercase();
        trimmed.starts_with("powered:") && trimmed.contains("yes")
    })
}

/// Split a `nmcli -t` line on colons, honouring backslash escapes.
fn split_escaped_colon(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut escaped = false;
    for character in line.chars() {
        if escaped {
            current.push(character);
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == ':' {
            fields.push(std::mem::take(&mut current));
        } else {
            current.push(character);
        }
    }
    fields.push(current);
    fields
}

/// Parse `nmcli -t -f IN-USE,SSID,SIGNAL,SECURITY device wifi list`.
pub fn parse_wifi_list(output: &str) -> Vec<WifiNetwork> {
    let mut networks = Vec::new();
    for line in output.lines() {
        let fields = split_escaped_colon(line);
        if fields.len() < 4 {
            continue;
        }
        let ssid = fields[1].trim();
        if ssid.is_empty() {
            continue;
        }
        networks.push(WifiNetwork {
            ssid: ssid.to_owned(),
            signal: fields[2].trim().parse::<u8>().unwrap_or(0).min(100),
            security: fields[3].trim().to_owned(),
            active: fields[0].trim() == "*",
        });
    }
    networks.sort_by(|a, b| b.active.cmp(&a.active).then(b.signal.cmp(&a.signal)));
    networks
}

/// Parse saved connection profiles from `nmcli -t -f NAME,TYPE connection show`.
pub fn parse_saved_connections(output: &str) -> Vec<SavedConnection> {
    let mut connections = Vec::new();
    for line in output.lines() {
        let fields = split_escaped_colon(line);
        if fields.len() < 2 {
            continue;
        }
        let name = fields[0].trim();
        let kind = fields[1].trim();
        if name.is_empty() {
            continue;
        }
        if kind.contains("wireless") || kind.contains("ethernet") {
            connections.push(SavedConnection {
                name: name.to_owned(),
                kind: kind.to_owned(),
            });
        }
    }
    connections
}

fn parse_bluetooth_line(line: &str) -> Option<(String, String)> {
    let mut parts = line.trim().splitn(3, ' ');
    if parts.next()? != "Device" {
        return None;
    }
    let address = parts.next()?.trim();
    let name = parts.next().unwrap_or(address).trim();
    if address.is_empty() {
        return None;
    }
    Some((address.to_owned(), name.to_owned()))
}

/// Parse `bluetoothctl devices` plus `bluetoothctl devices Connected`.
pub fn parse_bluetooth_devices(all: &str, connected: &str) -> Vec<BluetoothDevice> {
    let connected_addresses: Vec<String> = connected
        .lines()
        .filter_map(parse_bluetooth_line)
        .map(|(address, _)| address)
        .collect();
    all.lines()
        .filter_map(parse_bluetooth_line)
        .map(|(address, name)| BluetoothDevice {
            connected: connected_addresses
                .iter()
                .any(|known| known.eq_ignore_ascii_case(&address)),
            address,
            name,
        })
        .collect()
}

fn pseudo_filesystem(filesystem: &str) -> bool {
    matches!(
        filesystem,
        "tmpfs"
            | "devtmpfs"
            | "proc"
            | "sysfs"
            | "devpts"
            | "cgroup"
            | "cgroup2"
            | "securityfs"
            | "pstore"
            | "efivarfs"
            | "autofs"
            | "mqueue"
            | "hugetlbfs"
            | "debugfs"
            | "tracefs"
            | "configfs"
            | "fusectl"
            | "binfmt_misc"
            | "squashfs"
    )
}

fn hidden_mount(mount: &str) -> bool {
    mount.starts_with("/run")
        || mount.starts_with("/sys")
        || mount.starts_with("/proc")
        || mount.starts_with("/dev")
        || mount.starts_with("/tmp")
        || mount == "/var/tmp"
}

/// Parse `df -B1 --output=source,fstype,size,used,avail,target`.
pub fn parse_df(output: &str) -> Vec<MountUsage> {
    let mut mounts = Vec::new();
    for line in output.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 6 {
            continue;
        }
        let filesystem = fields[1];
        let mount = fields[5];
        if pseudo_filesystem(filesystem) || hidden_mount(mount) {
            continue;
        }
        let (Ok(total), Ok(used), Ok(available)) = (
            fields[2].parse::<u64>(),
            fields[3].parse::<u64>(),
            fields[4].parse::<u64>(),
        ) else {
            continue;
        };
        mounts.push(MountUsage {
            source: fields[0].to_owned(),
            filesystem: filesystem.to_owned(),
            total,
            used,
            available,
            mount: mount.to_owned(),
        });
    }
    mounts.sort_by(|a, b| a.mount.cmp(&b.mount));
    mounts
}

fn lsblk_fields(line: &str) -> Vec<(String, String)> {
    let mut fields = Vec::new();
    let mut rest = line.trim();
    while let Some(equals) = rest.find("=\"") {
        let key = rest[..equals].trim().to_owned();
        let value_start = equals + 2;
        let Some(end) = rest[value_start..].find('"') else {
            break;
        };
        let value = rest[value_start..value_start + end].to_owned();
        fields.push((key, value));
        rest = rest[value_start + end + 1..].trim_start();
    }
    fields
}

/// Parse `lsblk -P` key/value output for physical disks.
pub fn parse_lsblk_pairs(output: &str) -> Vec<BlockDevice> {
    let mut devices = Vec::new();
    for line in output.lines() {
        let fields = lsblk_fields(line);
        let value = |name: &str| {
            fields
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
                .unwrap_or_default()
        };
        let name = value("NAME");
        if name.is_empty() {
            continue;
        }
        devices.push(BlockDevice {
            name: format!("/dev/{name}"),
            size: value("SIZE").parse::<u64>().unwrap_or(0),
            kind: value("TYPE"),
            model: value("MODEL"),
        });
    }
    devices
}

/// Format an uptime in seconds as a compact human-readable string.
pub fn format_uptime(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    let days = total / 86_400;
    let hours = (total % 86_400) / 3_600;
    let minutes = (total % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h {minutes}m")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BatteryStatus, ControlBackend, ControlRunner, battery_status, bluetoothctl_powered,
        format_uptime, parse_bluetooth_devices, parse_bool, parse_current_brightness, parse_df,
        parse_lsblk_pairs, parse_percentage, parse_saved_connections, parse_wifi_list, system_info,
    };
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    struct FakeRunner {
        output: String,
        fail: bool,
        last_args: Arc<Mutex<Vec<String>>>,
    }

    impl ControlRunner for FakeRunner {
        fn run(&self, args: &[&str]) -> Result<String, String> {
            *self.last_args.lock().unwrap() = args.iter().map(|arg| arg.to_string()).collect();
            if self.fail {
                return Err("control runner failed".to_owned());
            }
            Ok(self.output.clone())
        }
    }

    fn fake_runner(output: &str) -> FakeRunner {
        FakeRunner {
            output: output.to_owned(),
            fail: false,
            last_args: Arc::new(Mutex::new(Vec::new())),
        }
    }

    #[test]
    fn parses_percentage_values() {
        assert_eq!(parse_percentage("45%"), Some(45));
        assert_eq!(parse_percentage("45.00%"), Some(45));
        assert_eq!(parse_percentage("n/a"), None);
    }

    #[test]
    fn parses_bool_values() {
        assert!(parse_bool("yes"));
        assert!(!parse_bool("no"));
    }

    #[test]
    fn parses_bluetoothctl_power_state() {
        assert!(bluetoothctl_powered("  Powered: yes\n"));
        assert!(!bluetoothctl_powered("  Powered: no\n"));
    }

    #[test]
    fn parses_current_brightness() {
        assert_eq!(
            parse_current_brightness("  Current brightness: 77\n"),
            Some(77)
        );
        assert_eq!(
            parse_current_brightness("  Current brightness: 0\n"),
            Some(0)
        );
        assert_eq!(parse_current_brightness("  Error: no device"), None);
    }

    #[test]
    fn reads_battery_status_from_kernel_paths() {
        let status: BatteryStatus = battery_status();
        assert!(!status.present);
    }

    #[test]
    fn control_backend_queries_wifi_enabled() {
        let backend = ControlBackend::with_runner(Box::new(fake_runner("enabled\n")));
        assert_eq!(backend.wifi_enabled().unwrap(), true);
    }

    #[test]
    fn control_backend_sets_wifi_with_nmcli_args() {
        let fake = FakeRunner {
            output: String::new(),
            fail: false,
            last_args: Arc::new(Mutex::new(Vec::new())),
        };
        let backend = ControlBackend::with_runner(Box::new(fake.clone()));
        backend.set_wifi(false).unwrap();
        assert_eq!(
            *fake.last_args.lock().unwrap(),
            vec![
                "nmcli".to_string(),
                "radio".to_string(),
                "wifi".to_string(),
                "off".to_string(),
            ]
        );
    }

    #[test]
    fn control_backend_propagates_runner_failures() {
        let backend = ControlBackend::with_runner(Box::new(FakeRunner {
            output: String::new(),
            fail: true,
            last_args: Arc::new(Mutex::new(Vec::new())),
        }));
        assert!(backend.wifi_enabled().is_err());
    }

    #[test]
    fn parses_wifi_list_with_escaped_ssids() {
        let output = "*:Mark\\:Net:82:WPA2\n :Cafe:44:\n :Neighbour:31:WPA3\n";
        let networks = parse_wifi_list(output);
        assert_eq!(networks.len(), 3);
        assert_eq!(networks[0].ssid, "Mark:Net");
        assert!(networks[0].active);
        assert_eq!(networks[0].signal, 82);
        assert_eq!(networks[1].security, "");
        assert_eq!(networks[2].ssid, "Neighbour");
        assert!(!networks[2].active);
    }

    #[test]
    fn parses_saved_connection_profiles() {
        let output =
            "Wired connection 1:802-3-ethernet\nHome Wi\\:Fi:802-11-wireless\nlo:loopback\n";
        let connections = parse_saved_connections(output);
        assert_eq!(connections.len(), 2);
        assert_eq!(connections[1].name, "Home Wi:Fi");
    }

    #[test]
    fn parses_bluetooth_devices_and_connection_state() {
        let all = "Device AA:BB:CC:DD:EE:01 Keyboard\nDevice AA:BB:CC:DD:EE:02 Headphones\n";
        let connected = "Device AA:BB:CC:DD:EE:02 Headphones\n";
        let devices = parse_bluetooth_devices(all, connected);
        assert_eq!(devices.len(), 2);
        assert!(!devices[0].connected);
        assert!(devices[1].connected);
        assert_eq!(devices[1].name, "Headphones");
    }

    #[test]
    fn parses_df_and_filters_pseudo_mounts() {
        let output = "Filesystem Type 1B-blocks Used Available Mounted on\n\
                      /dev/nvme0n1p2 ext4 1000000000 250000000 700000000 /\n\
                      /dev/nvme0n1p1 vfat 500000000 1000000 499000000 /boot\n\
                      tmpfs tmpfs 8000000 1000 7999000 /run\n\
                      proc proc 0 0 0 /proc\n";
        let mounts = parse_df(output);
        assert_eq!(mounts.len(), 2);
        assert_eq!(mounts[0].mount, "/");
        assert_eq!(mounts[0].used_percent(), Some(25));
        assert_eq!(mounts[1].filesystem, "vfat");
    }

    #[test]
    fn parses_lsblk_pairs_with_spaces_in_model() {
        let output = "NAME=\"nvme0n1\" SIZE=\"1000204886016\" TYPE=\"disk\" MODEL=\"Samsung SSD 990 PRO 1TB\"\n\
                      NAME=\"sda\" SIZE=\"256060514304\" TYPE=\"disk\" MODEL=\"\"\n";
        let devices = parse_lsblk_pairs(output);
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].name, "/dev/nvme0n1");
        assert_eq!(devices[0].size, 1_000_204_886_016);
        assert_eq!(devices[0].model, "Samsung SSD 990 PRO 1TB");
    }

    #[test]
    fn formats_uptime() {
        assert_eq!(format_uptime(59.0), "0m");
        assert_eq!(format_uptime(3_600.0), "1h 0m");
        assert_eq!(format_uptime(90_061.0), "1d 1h 1m");
    }

    #[test]
    fn system_info_reports_real_host_values() {
        let info = system_info();
        assert!(!info.kernel.is_empty());
        assert!(!info.hostname.is_empty());
        assert!(!info.desktop.is_empty());
    }
}
