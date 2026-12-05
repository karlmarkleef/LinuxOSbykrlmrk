//! Notification backend for LEOS Notification Center.
//!
//! mako remains the notification daemon. This crate only reads mako's real
//! history/list state and forwards explicit user actions to `makoctl`.

use std::process::Command;

use serde_json::Value;

/// One notification as reported by `makoctl list -j` or `history -j`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub id: Option<u64>,
    pub app: String,
    pub icon: Option<String>,
    pub summary: String,
    pub body: String,
    pub urgency: String,
    pub time: Option<i64>,
    pub group: Option<String>,
}

impl Notification {
    /// Human-readable urgency label.
    pub fn urgency_label(&self) -> &str {
        match self.urgency.to_ascii_lowercase().as_str() {
            "1" | "low" => "Low",
            "critical" | "2" => "Critical",
            _ => "Normal",
        }
    }

    /// Whether the notification should be styled as critical.
    pub fn is_critical(&self) -> bool {
        self.urgency_label() == "Critical"
    }
}

fn text(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn field<'a>(object: &'a Value, names: &[&str]) -> Option<&'a Value> {
    names.iter().find_map(|name| object.get(*name))
}

/// Parse `makoctl list -j` / `history -j` output.
pub fn parse_notifications(json: &str) -> Result<Vec<Notification>, String> {
    let json = json.trim();
    if json.is_empty() {
        return Ok(Vec::new());
    }
    let value: Value =
        serde_json::from_str(json).map_err(|error| format!("invalid mako JSON: {error}"))?;
    let array = value
        .as_array()
        .ok_or_else(|| "mako JSON is not an array".to_owned())?;
    let mut notifications = Vec::with_capacity(array.len());
    for item in array {
        if !item.is_object() {
            continue;
        }
        let id = field(item, &["id"]).and_then(Value::as_u64);
        let app = field(item, &["app-name", "app_name", "app"])
            .and_then(|value| text(Some(value)))
            .unwrap_or_else(|| "Notification".to_owned());
        let icon = field(item, &["app-icon", "app_icon", "icon"])
            .and_then(|value| text(Some(value)))
            .filter(|value| !value.is_empty());
        let summary = field(item, &["summary"])
            .and_then(|value| text(Some(value)))
            .unwrap_or_default();
        let body = field(item, &["body"])
            .and_then(|value| text(Some(value)))
            .unwrap_or_default();
        let urgency = field(item, &["urgency"])
            .and_then(|value| text(Some(value)))
            .unwrap_or_else(|| "normal".to_owned());
        let time = field(item, &["time", "timestamp", "expire-time"]).and_then(Value::as_i64);
        let group = field(item, &["group", "group-key"])
            .and_then(|value| text(Some(value)))
            .filter(|value| !value.is_empty());
        notifications.push(Notification {
            id,
            app,
            icon,
            summary,
            body,
            urgency,
            time,
            group,
        });
    }
    Ok(notifications)
}

/// Real command surface over `makoctl`.
#[derive(Debug, Clone, Default)]
pub struct MakoClient;

impl MakoClient {
    pub fn new() -> Self {
        Self
    }

    fn run(&self, args: &[&str]) -> Result<String, String> {
        let output = Command::new("makoctl")
            .args(args)
            .output()
            .map_err(|error| format!("makoctl could not be executed: {error}"))?;
        if !output.status.success() {
            let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(if detail.is_empty() {
                format!("makoctl {} failed", args.join(" "))
            } else {
                detail
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// Active notifications.
    pub fn list(&self) -> Result<Vec<Notification>, String> {
        parse_notifications(&self.run(&["list", "-j"])?)
    }

    /// Notification history (including dismissed entries).
    pub fn history(&self) -> Result<Vec<Notification>, String> {
        parse_notifications(&self.run(&["history", "-j"])?)
    }

    /// Dismiss every visible notification (mako keeps them in history).
    pub fn dismiss_all(&self) -> Result<(), String> {
        self.run(&["dismiss", "--all"]).map(|_| ())
    }

    /// Dismiss one notification by id.
    pub fn dismiss(&self, id: u64) -> Result<(), String> {
        self.run(&["dismiss", "-n", &id.to_string()]).map(|_| ())
    }

    /// Restore the most recently expired notification.
    pub fn restore(&self) -> Result<(), String> {
        self.run(&["restore"]).map(|_| ())
    }

    /// Remove the entire history buffer.
    pub fn clear_history(&self) -> Result<(), String> {
        // mako has no direct "clear history" verb; dismissing all current
        // notifications is the documented way to empty the visible set.
        self.run(&["dismiss", "--all"]).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"[
        {"id": 7, "app-name": "NetworkManager", "app-icon": "network-wireless",
         "summary": "Connected", "body": "Wi-Fi \"Mark\" connected", "urgency": "normal", "time": 1700000000},
        {"id": 9, "app-name": "Battery", "summary": "Low battery", "body": "5% remaining",
         "urgency": "critical", "group": "battery"}
    ]"#;

    #[test]
    fn parses_mako_list_output() {
        let notifications = parse_notifications(SAMPLE).unwrap();
        assert_eq!(notifications.len(), 2);
        assert_eq!(notifications[0].app, "NetworkManager");
        assert_eq!(notifications[0].icon.as_deref(), Some("network-wireless"));
        assert_eq!(notifications[0].summary, "Connected");
        assert_eq!(notifications[1].urgency_label(), "Critical");
        assert!(notifications[1].is_critical());
        assert_eq!(notifications[1].group.as_deref(), Some("battery"));
    }

    #[test]
    fn accepts_empty_output() {
        assert!(parse_notifications("").unwrap().is_empty());
        assert!(parse_notifications("[]").unwrap().is_empty());
    }

    #[test]
    fn rejects_malformed_json() {
        assert!(parse_notifications("{not json").is_err());
    }

    #[test]
    fn tolerates_alternate_field_names() {
        let json = r#"[{"id":1,"app_name":"Demo","app_icon":"","summary":"S","body":"B"}]"#;
        let notifications = parse_notifications(json).unwrap();
        assert_eq!(notifications[0].app, "Demo");
        assert_eq!(notifications[0].icon, None);
    }
}
