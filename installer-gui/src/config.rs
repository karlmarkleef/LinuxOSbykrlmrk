//! Install configuration, disk discovery, and validation.
//!
//! All values here are sent to the real Python installation engine. Nothing in
//! this module writes to a disk; it only validates and describes intent.

use serde::Deserialize;
use std::path::Path;

/// Minimum whole-disk size accepted by the engine.
pub const MINIMUM_DISK_BYTES: u64 = 20 * 1024 * 1024 * 1024;

/// Supported keyboard layouts, matching the engine's allow-list.
pub const KEYBOARD_LAYOUTS: &[&str] = &[
    "us", "gb", "de", "fr", "es", "it", "pt", "br", "ru", "cn", "jp", "kr", "au", "ca",
];

/// Performance profiles supported by the engine.
pub const PERFORMANCE_PROFILES: &[&str] = &["Ultra Lite", "Balanced", "Cinematic", "Custom"];

/// Filesystems supported by the engine for a new root partition.
pub const FILESYSTEMS: &[&str] = &["ext4", "btrfs"];

const RESERVED_USERNAMES: &[&str] = &[
    "root",
    "daemon",
    "bin",
    "sys",
    "nobody",
    "sync",
    "games",
    "mail",
    "man",
    "lp",
    "proxy",
    "shutdown",
    "halt",
    "systemd-network",
    "systemd-resolve",
    "systemd-timesyncd",
    "systemd-journal-remote",
    "systemd-remount-maker",
];

/// A writable whole disk reported by lsblk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskInfo {
    pub path: String,
    pub size: u64,
    pub model: String,
}

impl DiskInfo {
    /// Human-readable size in GiB.
    pub fn human_size(&self) -> String {
        format!("{:.1} GiB", self.size as f64 / 1_073_741_824.0)
    }

    /// Label used in the disk list.
    pub fn label(&self) -> String {
        format!("{} · {} · {}", self.path, self.human_size(), self.model)
    }
}

/// Everything the engine needs to install Mark Linux.
pub struct InstallRequest {
    pub disk_path: String,
    pub disk_size_bytes: u64,
    pub username: String,
    pub full_name: String,
    pub password: String,
    pub timezone: String,
    pub keyboard_layout: String,
    pub performance_profile: String,
    pub filesystem: String,
    pub include_swap: bool,
    pub hostname: String,
}

impl InstallRequest {
    /// Validate every field before any privilege escalation or disk access.
    pub fn validate(&self) -> Result<(), String> {
        if !is_safe_disk_path(&self.disk_path) {
            return Err("Choose a whole disk device such as /dev/sda or /dev/nvme0n1.".to_owned());
        }
        if self.disk_size_bytes < MINIMUM_DISK_BYTES {
            return Err(format!(
                "The target disk is smaller than the {} GiB minimum.",
                MINIMUM_DISK_BYTES / 1024 / 1024 / 1024
            ));
        }
        if !valid_username(&self.username) {
            return Err(
                "Use a lowercase account name starting with a letter or underscore.".to_owned(),
            );
        }
        if RESERVED_USERNAMES.contains(&self.username.as_str()) {
            return Err("That account name is reserved by the system.".to_owned());
        }
        if self.full_name.trim().is_empty() {
            return Err("Enter the name that will be shown for this account.".to_owned());
        }
        if self.password.is_empty() {
            return Err("The account password must not be empty.".to_owned());
        }
        if !valid_timezone(&self.timezone) {
            return Err("Choose a valid time zone from this live environment.".to_owned());
        }
        if !KEYBOARD_LAYOUTS.contains(&self.keyboard_layout.as_str()) {
            return Err("Choose a supported keyboard layout.".to_owned());
        }
        if !PERFORMANCE_PROFILES.contains(&self.performance_profile.as_str()) {
            return Err("Choose a supported performance profile.".to_owned());
        }
        if !FILESYSTEMS.contains(&self.filesystem.as_str()) {
            return Err("Choose ext4 or btrfs for the root filesystem.".to_owned());
        }
        if !valid_hostname(&self.hostname) {
            return Err(
                "Use a lowercase hostname of letters, digits, and dashes, up to 31 characters."
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// Arguments passed to the engine. The password is deliberately absent and
    /// is supplied through stdin by the backend.
    pub fn engine_arguments(&self, confirm_file: &Path) -> Vec<String> {
        let mut arguments = vec![
            "--yes".to_owned(),
            "--confirm-file".to_owned(),
            confirm_file.display().to_string(),
            "--disk".to_owned(),
            self.disk_path.clone(),
            "--disk-size-bytes".to_owned(),
            self.disk_size_bytes.to_string(),
            "--user".to_owned(),
            self.username.clone(),
            "--full-name".to_owned(),
            self.full_name.clone(),
            "--timezone".to_owned(),
            self.timezone.clone(),
            "--keyboard-layout".to_owned(),
            self.keyboard_layout.clone(),
            "--performance-profile".to_owned(),
            self.performance_profile.clone(),
            "--filesystem".to_owned(),
            self.filesystem.clone(),
            "--hostname".to_owned(),
            self.hostname.clone(),
            "--password-stdin".to_owned(),
        ];
        if !self.include_swap {
            arguments.push("--no-swap".to_owned());
        }
        arguments
    }
}

/// Whole-disk path accepted by the engine.
pub fn is_safe_disk_path(path: &str) -> bool {
    let Some(stem) = path.strip_prefix("/dev/") else {
        return false;
    };
    if stem.is_empty() || stem.contains('/') || stem.contains("..") {
        return false;
    }
    if let Some(rest) = stem.strip_prefix("nvme") {
        return match rest.split_once('n') {
            Some((controller, namespace)) => {
                !controller.is_empty()
                    && !namespace.is_empty()
                    && controller
                        .chars()
                        .all(|character| character.is_ascii_digit())
                    && namespace
                        .chars()
                        .all(|character| character.is_ascii_digit())
            }
            None => false,
        };
    }
    if let Some(rest) = stem.strip_prefix("mmcblk") {
        return !rest.is_empty() && rest.chars().all(|character| character.is_ascii_digit());
    }
    for prefix in ["xvd", "sd", "vd"] {
        if let Some(rest) = stem.strip_prefix(prefix) {
            return !rest.is_empty()
                && rest.chars().all(|character| character.is_ascii_lowercase());
        }
    }
    false
}

/// Account-name rules used by the engine and the review page.
pub fn valid_username(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first == '_') {
        return false;
    }
    if value.len() > 32 {
        return false;
    }
    chars.all(|character| {
        character.is_ascii_lowercase()
            || character.is_ascii_digit()
            || character == '_'
            || character == '-'
    })
}

/// Account name that is both well-formed and not reserved.
pub fn username_allowed(value: &str) -> bool {
    valid_username(value) && !RESERVED_USERNAMES.contains(&value)
}

/// Hostname rules used by the engine.
pub fn valid_hostname(value: &str) -> bool {
    if value.is_empty() || value.len() > 31 {
        return false;
    }
    let mut chars = value.chars();
    let first = chars.next().unwrap_or(' ');
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return false;
    }
    chars.all(|character| {
        character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
    })
}

/// Time zone shape check; the live environment additionally confirms the file
/// exists under /usr/share/zoneinfo when the engine validates the request.
pub fn valid_timezone(value: &str) -> bool {
    if value.is_empty() || value.len() > 128 || value.contains("..") {
        return false;
    }
    let mut chars = value.chars();
    let first = chars.next().unwrap_or(' ');
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    chars.all(|character| {
        character.is_ascii_alphanumeric()
            || character == '/'
            || character == '_'
            || character == '-'
            || character == '+'
            || character == '.'
    })
}

#[derive(Debug, Deserialize)]
struct LsblkDocument {
    #[serde(default)]
    blockdevices: Vec<LsblkDevice>,
}

#[derive(Debug, Deserialize)]
struct LsblkDevice {
    path: Option<String>,
    size: Option<serde_json::Value>,
    model: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    ro: Option<serde_json::Value>,
}

fn json_u64(value: &serde_json::Value) -> Option<u64> {
    match value {
        serde_json::Value::Number(number) => number.as_u64(),
        serde_json::Value::String(text) => text.parse::<u64>().ok(),
        _ => None,
    }
}

fn json_read_only(value: Option<&serde_json::Value>) -> bool {
    match value {
        Some(serde_json::Value::Bool(value)) => *value,
        Some(serde_json::Value::Number(number)) => number.as_u64().unwrap_or(0) != 0,
        Some(serde_json::Value::String(text)) => text == "1" || text.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

/// Parse and filter `lsblk --json --bytes --nodeps` output.
pub fn parse_lsblk_disks(document: &str) -> Vec<DiskInfo> {
    let Ok(parsed) = serde_json::from_str::<LsblkDocument>(document) else {
        return Vec::new();
    };
    let mut disks: Vec<DiskInfo> = parsed
        .blockdevices
        .into_iter()
        .filter(|device| device.kind.as_deref() == Some("disk"))
        .filter(|device| !json_read_only(device.ro.as_ref()))
        .filter_map(|device| {
            let path = device.path?;
            if !is_safe_disk_path(&path) {
                return None;
            }
            let size = json_u64(device.size.as_ref()?)?;
            if size < MINIMUM_DISK_BYTES {
                return None;
            }
            let model = device
                .model
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "Unknown model".to_owned());
            Some(DiskInfo {
                path,
                size,
                model: model.trim().to_owned(),
            })
        })
        .collect();
    disks.sort_by(|a, b| a.path.cmp(&b.path));
    disks
}

/// Whole disk that hosts the running live medium, so the installer never
/// offers to erase the USB stick it is running from.
pub fn live_medium_disk() -> Option<String> {
    let mount = std::process::Command::new("findmnt")
        .args(["-n", "-o", "SOURCE", "/run/archiso/bootmnt"])
        .output()
        .ok()?;
    if !mount.status.success() {
        return None;
    }
    let source = String::from_utf8_lossy(&mount.stdout).trim().to_owned();
    if source.is_empty() {
        return None;
    }
    let parent = std::process::Command::new("lsblk")
        .args(["-n", "-o", "PKNAME", &source])
        .output()
        .ok()?;
    if !parent.status.success() {
        return None;
    }
    let name = String::from_utf8_lossy(&parent.stdout).trim().to_owned();
    if name.is_empty() {
        None
    } else {
        Some(format!("/dev/{name}"))
    }
}

/// Parse `NN% message` progress lines from the installation engine.
pub fn parse_progress_line(line: &str) -> (Option<u8>, String) {
    let trimmed = line.trim();
    if let Some(percent) = trimmed.strip_suffix('%') {
        if let Ok(value) = percent.trim().parse::<u8>() {
            return (Some(value.min(100)), String::new());
        }
    }
    if let Some((prefix, message)) = trimmed.split_once('%') {
        if !prefix.contains(' ') {
            if let Ok(value) = prefix.trim().parse::<u8>() {
                return (Some(value.min(100)), message.trim().to_owned());
            }
        }
    }
    if let Ok(value) = trimmed.parse::<u8>() {
        return (Some(value.min(100)), String::new());
    }
    (None, trimmed.to_owned())
}

/// Read available time zones from zone.tab, falling back to a small usable set.
pub fn time_zones() -> Vec<String> {
    let mut zones = Vec::new();
    if let Ok(text) = std::fs::read_to_string("/usr/share/zoneinfo/zone.tab") {
        for line in text.lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            if let Some(zone) = fields.get(2) {
                let zone = zone.trim();
                if valid_timezone(zone) {
                    zones.push(zone.to_owned());
                }
            }
        }
    }
    if zones.is_empty() {
        zones = [
            "UTC",
            "America/New_York",
            "America/Chicago",
            "America/Los_Angeles",
            "Europe/London",
            "Europe/Berlin",
            "Asia/Tokyo",
        ]
        .iter()
        .map(|zone| (*zone).to_owned())
        .collect();
    }
    if !zones.iter().any(|zone| zone == "UTC") {
        zones.insert(0, "UTC".to_owned());
    }
    zones.sort();
    zones.dedup();
    zones
}

/// Recommendation printed by the real `mark-hardware` tool, or Balanced.
pub fn recommended_profile() -> String {
    let output = std::process::Command::new("mark-hardware")
        .arg("--profile-name")
        .output();
    if let Ok(output) = output {
        if output.status.success() {
            let name = String::from_utf8_lossy(&output.stdout).trim().to_owned();
            if PERFORMANCE_PROFILES.contains(&name.as_str()) {
                return name;
            }
        }
    }
    "Balanced".to_owned()
}

/// First line of CPU identity, read from procfs.
pub fn cpu_summary() -> String {
    let Ok(text) = std::fs::read_to_string("/proc/cpuinfo") else {
        return "CPU information unavailable".to_owned();
    };
    text.lines()
        .find_map(|line| {
            line.strip_prefix("model name")
                .and_then(|rest| rest.split_once(':'))
                .map(|(_, value)| value.trim().to_owned())
        })
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "CPU information unavailable".to_owned())
}

/// Installed memory in GiB, read from procfs.
pub fn memory_summary() -> String {
    let Ok(text) = std::fs::read_to_string("/proc/meminfo") else {
        return "Memory information unavailable".to_owned();
    };
    let kib = text.lines().find_map(|line| {
        line.strip_prefix("MemTotal:")
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|value| value.parse::<u64>().ok())
    });
    match kib {
        Some(kib) => format!("{:.1} GiB", kib as f64 / 1_048_576.0),
        None => "Memory information unavailable".to_owned(),
    }
}

/// Exact erase confirmation typed by the user.
pub fn erase_confirmed(value: &str) -> bool {
    value == "ERASE"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> InstallRequest {
        InstallRequest {
            disk_path: "/dev/sda".to_owned(),
            disk_size_bytes: 64 * 1024 * 1024 * 1024,
            username: "mark".to_owned(),
            full_name: "Mark User".to_owned(),
            password: "correct horse battery staple".to_owned(),
            timezone: "Europe/Berlin".to_owned(),
            keyboard_layout: "de".to_owned(),
            performance_profile: "Balanced".to_owned(),
            filesystem: "ext4".to_owned(),
            include_swap: true,
            hostname: "marklinux".to_owned(),
        }
    }

    #[test]
    fn parses_and_filters_lsblk_disks() {
        let document = r#"{
            "blockdevices": [
                {"path":"/dev/nvme0n1","size":1000204886016,"model":"Samsung SSD","type":"disk","ro":false},
                {"path":"/dev/sda","size":8589934592,"model":"Small USB","type":"disk","ro":false},
                {"path":"/dev/sdb","size":32000000000,"model":"Read only","type":"disk","ro":true},
                {"path":"/dev/sdc","size":64000000000,"model":null,"type":"disk","ro":0},
                {"path":"/dev/sda1","size":64000000000,"model":"Partition","type":"part","ro":false}
            ]
        }"#;
        let disks = parse_lsblk_disks(document);
        assert_eq!(disks.len(), 2);
        assert_eq!(disks[0].path, "/dev/nvme0n1");
        assert_eq!(disks[1].model, "Unknown model");
    }

    #[test]
    fn rejects_unsafe_disk_paths() {
        assert!(is_safe_disk_path("/dev/sda"));
        assert!(is_safe_disk_path("/dev/nvme0n1"));
        assert!(!is_safe_disk_path("/dev/sda1"));
        assert!(!is_safe_disk_path("/dev/../sda"));
        assert!(!is_safe_disk_path("/tmp/sda"));
        assert!(!is_safe_disk_path("sda"));
    }

    #[test]
    fn parses_engine_progress_lines() {
        assert_eq!(
            parse_progress_line("42% Copying the live system"),
            (Some(42), "Copying the live system".to_owned())
        );
        assert_eq!(parse_progress_line("100%"), (Some(100), String::new()));
        assert_eq!(
            parse_progress_line("not progress"),
            (None, "not progress".to_owned())
        );
        assert_eq!(
            parse_progress_line("250% too far"),
            (Some(100), "too far".to_owned())
        );
    }

    #[test]
    fn validates_a_complete_request() {
        assert!(request().validate().is_ok());
    }

    #[test]
    fn rejects_invalid_accounts_and_targets() {
        let mut invalid = request();
        invalid.username = "Mark".to_owned();
        assert!(invalid.validate().is_err());

        let mut invalid = request();
        invalid.username = "root".to_owned();
        assert!(invalid.validate().is_err());

        let mut invalid = request();
        invalid.hostname = "-bad".to_owned();
        assert!(invalid.validate().is_err());

        let mut invalid = request();
        invalid.password.clear();
        assert!(invalid.validate().is_err());

        let mut invalid = request();
        invalid.disk_size_bytes = MINIMUM_DISK_BYTES - 1;
        assert!(invalid.validate().is_err());

        let mut invalid = request();
        invalid.filesystem = "xfs".to_owned();
        assert!(invalid.validate().is_err());

        let mut invalid = request();
        invalid.timezone = "../etc/passwd".to_owned();
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn engine_arguments_never_include_the_password() {
        let base = request();
        let arguments = base.engine_arguments(Path::new("/tmp/confirm"));
        assert!(!arguments.iter().any(|value| value == &base.password));
        assert!(arguments.iter().any(|value| value == "--password-stdin"));
        assert!(arguments.iter().any(|value| value == "--yes"));
        assert!(!arguments.iter().any(|value| value == "--no-swap"));

        let mut without_swap = request();
        without_swap.include_swap = false;
        let arguments = without_swap.engine_arguments(Path::new("/tmp/confirm"));
        assert!(arguments.iter().any(|value| value == "--no-swap"));
    }

    #[test]
    fn accepts_only_the_exact_erase_word() {
        assert!(erase_confirmed("ERASE"));
        assert!(!erase_confirmed("erase"));
        assert!(!erase_confirmed(" ERASE"));
        assert!(!erase_confirmed("ERASE "));
        assert!(!erase_confirmed(""));
    }

    #[test]
    fn parses_time_zone_table() {
        let text =
            "# tz data\nDE\t+5230+01322\tEurope/Berlin\nUS\t+404251-0740023\tAmerica/New_York\n";
        let zones: Vec<String> = text
            .lines()
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
            .filter_map(|line| line.split('\t').nth(2).map(str::to_owned))
            .collect();
        assert_eq!(zones, vec!["Europe/Berlin", "America/New_York"]);
        assert!(valid_timezone(&zones[0]));
        assert!(valid_timezone("UTC"));
        assert!(!valid_timezone(""));
    }

    #[test]
    fn host_and_user_rules_match_the_engine() {
        assert!(valid_username("mark"));
        assert!(valid_username("_mark-2"));
        assert!(!valid_username("2mark"));
        assert!(!valid_username("Mark"));
        assert!(!valid_username("mark user"));
        assert!(valid_hostname("marklinux"));
        assert!(valid_hostname("mark-2"));
        assert!(!valid_hostname("Mark"));
        assert!(!valid_hostname(""));
    }
}
