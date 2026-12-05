//! Wayland capture through `grim`, `slurp`, and `hyprctl`, with an
//! xdg-desktop-portal fallback for full-screen captures.

use serde::Deserialize;
use std::fmt;
use std::path::PathBuf;
use std::process::Command;

/// Capture modes offered by the UI and the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureMode {
    /// Every output, composited by grim.
    Fullscreen,
    /// An interactive slurp region.
    Region,
    /// The window that was focused before LEOS Screenshot opened.
    ActiveWindow,
    /// A window chosen from the Hyprland client list.
    SelectWindow,
    /// A single named monitor.
    Monitor,
    /// Every output; alias of full screen with an explicit label.
    AllMonitors,
}

impl CaptureMode {
    /// Human-readable label used in menus.
    pub fn label(self) -> &'static str {
        match self {
            Self::Fullscreen => "Full Screen",
            Self::Region => "Region",
            Self::ActiveWindow => "Active Window",
            Self::SelectWindow => "Select Window...",
            Self::Monitor => "Monitor",
            Self::AllMonitors => "All Monitors",
        }
    }

    /// Resolve a command-line capture mode.
    pub fn from_cli(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "fullscreen" | "full" | "screen" => Some(Self::Fullscreen),
            "region" | "area" => Some(Self::Region),
            "window" | "active-window" | "active" => Some(Self::ActiveWindow),
            "select-window" | "select" => Some(Self::SelectWindow),
            "monitor" => Some(Self::Monitor),
            "all" | "all-monitors" | "multi" => Some(Self::AllMonitors),
            _ => None,
        }
    }

    /// All modes in menu order.
    pub fn all() -> [Self; 6] {
        [
            Self::Fullscreen,
            Self::Region,
            Self::ActiveWindow,
            Self::SelectWindow,
            Self::Monitor,
            Self::AllMonitors,
        ]
    }
}

/// A Hyprland monitor as reported by `hyprctl monitors -j`.
#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    pub name: String,
    pub description: String,
    pub width: i32,
    pub height: i32,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub focused: bool,
}

impl Monitor {
    /// Label shown in the monitor selector.
    pub fn display_label(&self) -> String {
        format!("{} ({}x{})", self.name, self.width, self.height)
    }
}

/// A Hyprland client window as reported by `hyprctl clients -j`.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowInfo {
    pub address: String,
    pub title: String,
    pub class: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub workspace: String,
    pub monitor: i32,
}

impl WindowInfo {
    /// Label shown in the window chooser.
    pub fn display_label(&self) -> String {
        if self.title.is_empty() {
            self.class.clone()
        } else if self.class.is_empty() {
            self.title.clone()
        } else {
            format!("{} — {}", self.title, self.class)
        }
    }
}

/// A successful capture.
#[derive(Debug, Clone)]
pub struct CaptureResult {
    /// PNG bytes exactly as produced by the compositor.
    pub png: Vec<u8>,
    /// Decoded width in physical pixels.
    pub width: u32,
    /// Decoded height in physical pixels.
    pub height: u32,
    /// Human-readable description of what was captured.
    pub description: String,
}

/// Capture failures that the UI handles differently.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    /// The user dismissed slurp or the portal dialog.
    Cancelled,
    /// A required Wayland helper is not installed.
    MissingTool(&'static str),
    /// A helper ran but failed, or its output was unusable.
    Failed(String),
}

impl fmt::Display for CaptureError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => write!(formatter, "Capture cancelled"),
            Self::MissingTool(tool) => {
                write!(
                    formatter,
                    "Required Wayland capture tool is missing: {tool}"
                )
            }
            Self::Failed(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for CaptureError {}

/// Capture tools expected on the Live RootFS.
pub const REQUIRED_TOOLS: [&str; 3] = ["grim", "slurp", "hyprctl"];

/// Return the required tools that are not present in `PATH`.
pub fn missing_tools() -> Vec<&'static str> {
    REQUIRED_TOOLS
        .iter()
        .copied()
        .filter(|tool| !command_exists(tool))
        .collect()
}

/// Check whether an executable is present in `PATH`.
pub fn command_exists(tool: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|directory| {
                let candidate = directory.join(tool);
                candidate.is_file()
            })
        })
        .unwrap_or(false)
}

fn run_tool(
    tool: &'static str,
    arguments: &[String],
) -> Result<std::process::Output, CaptureError> {
    Command::new(tool)
        .args(arguments)
        .output()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                CaptureError::MissingTool(tool)
            } else {
                CaptureError::Failed(format!("Failed to run {tool}: {error}"))
            }
        })
}

fn run_checked(tool: &'static str, arguments: &[String]) -> Result<Vec<u8>, CaptureError> {
    let output = run_tool(tool, arguments)?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(CaptureError::Failed(format!(
            "{tool} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )))
    }
}

/// List Hyprland monitors.
pub fn list_monitors() -> Result<Vec<Monitor>, CaptureError> {
    let stdout = run_checked("hyprctl", &["monitors".to_string(), "-j".to_string()])?;
    let text = String::from_utf8_lossy(&stdout);
    parse_monitors(&text)
}

/// List Hyprland client windows.
pub fn list_windows() -> Result<Vec<WindowInfo>, CaptureError> {
    let stdout = run_checked("hyprctl", &["clients".to_string(), "-j".to_string()])?;
    let text = String::from_utf8_lossy(&stdout);
    parse_windows(&text)
}

/// Return the currently focused Hyprland window.
pub fn active_window() -> Result<Option<WindowInfo>, CaptureError> {
    let stdout = run_checked("hyprctl", &["activewindow".to_string(), "-j".to_string()])?;
    let text = String::from_utf8_lossy(&stdout);
    parse_active_window(&text)
}

/// Capture the requested target. The caller is responsible for hiding its own
/// window before calling this function.
pub fn capture(
    mode: CaptureMode,
    monitor: Option<&str>,
    window: Option<&WindowInfo>,
    cursor: bool,
) -> Result<CaptureResult, CaptureError> {
    let mut arguments: Vec<String> = vec!["-t".to_string(), "png".to_string()];
    if cursor {
        arguments.push("-c".to_string());
    }

    let description = match mode {
        CaptureMode::Region => {
            let geometry = slurp_geometry()?;
            arguments.push("-g".to_string());
            arguments.push(geometry);
            "Region".to_string()
        }
        CaptureMode::ActiveWindow => {
            let selected = active_window()?.ok_or_else(|| {
                CaptureError::Failed("No active window is available to capture".to_string())
            })?;
            arguments.push("-g".to_string());
            arguments.push(window_geometry(&selected));
            format!("Window: {}", selected.display_label())
        }
        CaptureMode::SelectWindow => {
            let selected = window.ok_or_else(|| {
                CaptureError::Failed("No window was selected for capture".to_string())
            })?;
            arguments.push("-g".to_string());
            arguments.push(window_geometry(selected));
            format!("Window: {}", selected.display_label())
        }
        CaptureMode::Monitor => {
            let name = monitor.ok_or_else(|| {
                CaptureError::Failed("No monitor was selected for capture".to_string())
            })?;
            arguments.push("-o".to_string());
            arguments.push(name.to_string());
            format!("Monitor: {name}")
        }
        CaptureMode::Fullscreen => "Full screen".to_string(),
        CaptureMode::AllMonitors => "All monitors".to_string(),
    };

    let temporary = temporary_png_path();
    arguments.push(temporary.to_string_lossy().into_owned());

    let capture_attempt = run_tool("grim", &arguments).and_then(|output| {
        if output.status.success() {
            Ok(())
        } else {
            Err(CaptureError::Failed(format!(
                "grim failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )))
        }
    });

    match capture_attempt {
        Ok(()) => {
            let png = std::fs::read(&temporary).map_err(|error| {
                CaptureError::Failed(format!("Failed to read captured image: {error}"))
            });
            let _ = std::fs::remove_file(&temporary);
            let png = png?;
            let (width, height) = png_dimensions(&png)?;
            Ok(CaptureResult {
                png,
                width,
                height,
                description,
            })
        }
        Err(error) => {
            let _ = std::fs::remove_file(&temporary);
            if matches!(mode, CaptureMode::Fullscreen | CaptureMode::AllMonitors) {
                portal_capture(description).map_err(|portal_error| {
                    CaptureError::Failed(format!(
                        "{error}; desktop portal fallback also failed: {portal_error}"
                    ))
                })
            } else {
                Err(error)
            }
        }
    }
}

fn slurp_geometry() -> Result<String, CaptureError> {
    let output = run_tool("slurp", &["-f".to_string(), "%x,%y %wx%h".to_string()])?;
    if !output.status.success() {
        return Err(CaptureError::Cancelled);
    }
    let geometry = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if geometry.is_empty() {
        return Err(CaptureError::Cancelled);
    }
    Ok(geometry)
}

fn window_geometry(window: &WindowInfo) -> String {
    format!(
        "{},{} {}x{}",
        window.x, window.y, window.width, window.height
    )
}

fn temporary_png_path() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "leos-screenshot-{}-{}.png",
        std::process::id(),
        nanos
    ))
}

fn png_dimensions(png: &[u8]) -> Result<(u32, u32), CaptureError> {
    image::load_from_memory(png)
        .map(|image| (image.width(), image.height()))
        .map_err(|error| CaptureError::Failed(format!("Captured image is not decodable: {error}")))
}

/// Full-screen fallback through the xdg-desktop-portal Screenshot interface.
fn portal_capture(description: String) -> Result<CaptureResult, CaptureError> {
    use ashpd::desktop::screenshot::{AvailableTargets, Screenshot};

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| {
            CaptureError::Failed(format!("Failed to start portal runtime: {error}"))
        })?;

    let png = runtime.block_on(async {
        let request = Screenshot::request()
            .interactive(false)
            .modal(true)
            .target(Some(AvailableTargets::SCREEN))
            .send()
            .await
            .map_err(|error| {
                CaptureError::Failed(format!("Desktop portal screenshot request failed: {error}"))
            })?;
        let response = request.response().map_err(|error| {
            CaptureError::Failed(format!("Desktop portal screenshot was rejected: {error}"))
        })?;
        let uri = response.uri().as_str();
        let path = uri.strip_prefix("file://").unwrap_or(uri);
        let decoded = percent_decode(path);
        std::fs::read(&decoded).map_err(|error| {
            CaptureError::Failed(format!(
                "Desktop portal image {} could not be read: {error}",
                decoded.display()
            ))
        })
    })?;

    let (width, height) = png_dimensions(&png)?;
    Ok(CaptureResult {
        png,
        width,
        height,
        description,
    })
}

fn percent_decode(input: &str) -> PathBuf {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) =
                (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
            {
                output.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        output.push(bytes[index]);
        index += 1;
    }
    PathBuf::from(String::from_utf8_lossy(&output).into_owned())
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn json_array(text: &str) -> Option<&str> {
    let start = text.find('[')?;
    let end = text.rfind(']')?;
    (end > start).then(|| &text[start..=end])
}

fn json_object(text: &str) -> Option<&str> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    (end > start).then(|| &text[start..=end])
}

#[derive(Deserialize)]
struct RawMonitor {
    name: String,
    #[serde(default)]
    description: String,
    width: i32,
    height: i32,
    #[serde(default)]
    x: i32,
    #[serde(default)]
    y: i32,
    #[serde(default = "default_scale")]
    scale: f64,
    #[serde(default)]
    focused: bool,
}

fn default_scale() -> f64 {
    1.0
}

#[derive(Deserialize)]
struct RawClient {
    #[serde(default)]
    address: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    class: String,
    #[serde(default)]
    at: [i32; 2],
    #[serde(default)]
    size: [i32; 2],
    #[serde(default)]
    monitor: i32,
    #[serde(default)]
    workspace: RawWorkspace,
}

#[derive(Default, Deserialize)]
struct RawWorkspace {
    #[serde(default)]
    name: String,
}

fn parse_monitors(text: &str) -> Result<Vec<Monitor>, CaptureError> {
    let json = json_array(text).ok_or_else(|| {
        CaptureError::Failed("hyprctl monitors returned no JSON array".to_string())
    })?;
    let raw: Vec<RawMonitor> = serde_json::from_str(json)
        .map_err(|error| CaptureError::Failed(format!("Failed to parse monitors: {error}")))?;
    Ok(raw
        .into_iter()
        .map(|monitor| Monitor {
            name: monitor.name,
            description: monitor.description,
            width: monitor.width,
            height: monitor.height,
            x: monitor.x,
            y: monitor.y,
            scale: monitor.scale,
            focused: monitor.focused,
        })
        .collect())
}

fn parse_windows(text: &str) -> Result<Vec<WindowInfo>, CaptureError> {
    let json = json_array(text).ok_or_else(|| {
        CaptureError::Failed("hyprctl clients returned no JSON array".to_string())
    })?;
    let raw: Vec<RawClient> = serde_json::from_str(json)
        .map_err(|error| CaptureError::Failed(format!("Failed to parse clients: {error}")))?;
    let mut windows: Vec<WindowInfo> = raw
        .into_iter()
        .filter(|client| client.size[0] > 0 && client.size[1] > 0)
        .map(|client| WindowInfo {
            address: client.address,
            title: client.title,
            class: client.class,
            x: client.at[0],
            y: client.at[1],
            width: client.size[0],
            height: client.size[1],
            workspace: client.workspace.name,
            monitor: client.monitor,
        })
        .collect();
    windows.sort_by(|left, right| {
        left.monitor
            .cmp(&right.monitor)
            .then_with(|| left.workspace.cmp(&right.workspace))
            .then_with(|| left.title.cmp(&right.title))
    });
    Ok(windows)
}

fn parse_active_window(text: &str) -> Result<Option<WindowInfo>, CaptureError> {
    let json = json_object(text).ok_or_else(|| {
        CaptureError::Failed("hyprctl activewindow returned no JSON object".to_string())
    })?;
    let raw: RawClient = serde_json::from_str(json)
        .map_err(|error| CaptureError::Failed(format!("Failed to parse active window: {error}")))?;
    if raw.address.is_empty() || raw.size[0] <= 0 || raw.size[1] <= 0 {
        return Ok(None);
    }
    Ok(Some(WindowInfo {
        address: raw.address,
        title: raw.title,
        class: raw.class,
        x: raw.at[0],
        y: raw.at[1],
        width: raw.size[0],
        height: raw.size[1],
        workspace: raw.workspace.name,
        monitor: raw.monitor,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_mode_cli_aliases() {
        assert_eq!(CaptureMode::from_cli("region"), Some(CaptureMode::Region));
        assert_eq!(CaptureMode::from_cli("FULL"), Some(CaptureMode::Fullscreen));
        assert_eq!(
            CaptureMode::from_cli("select-window"),
            Some(CaptureMode::SelectWindow)
        );
        assert_eq!(CaptureMode::from_cli("nope"), None);
    }

    #[test]
    fn parses_monitor_json_with_warning_prefix() {
        let text = r#"warning: something
[{"name":"eDP-1","description":"Built-in","width":1920,"height":1080,"x":0,"y":0,"scale":1.25,"focused":true},
 {"name":"DP-1","width":2560,"height":1440,"x":1920,"y":0,"scale":1.0,"focused":false}]"#;
        let monitors = parse_monitors(text).expect("parse");
        assert_eq!(monitors.len(), 2);
        assert_eq!(monitors[0].name, "eDP-1");
        assert_eq!(monitors[0].scale, 1.25);
        assert!(monitors[0].focused);
        assert_eq!(monitors[1].x, 1920);
        assert_eq!(monitors[1].display_label(), "DP-1 (2560x1440)");
    }

    #[test]
    fn parses_window_json() {
        let text = r#"[
          {"address":"0x1","title":"Terminal","class":"kitty","at":[10,20],"size":[800,600],
           "monitor":0,"workspace":{"id":1,"name":"1"}},
          {"address":"0x2","title":"Hidden","class":"x","at":[0,0],"size":[0,0],
           "monitor":0,"workspace":{"id":1,"name":"1"}}
        ]"#;
        let windows = parse_windows(text).expect("parse");
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].title, "Terminal");
        assert_eq!(windows[0].x, 10);
        assert_eq!(windows[0].width, 800);
        assert_eq!(windows[0].workspace, "1");
        assert_eq!(windows[0].display_label(), "Terminal — kitty");
    }

    #[test]
    fn parses_empty_active_window() {
        assert_eq!(parse_active_window("{}").expect("parse"), None);
    }

    #[test]
    fn geometry_handles_negative_offsets() {
        let window = WindowInfo {
            address: "0x1".to_string(),
            title: "Left".to_string(),
            class: "app".to_string(),
            x: -1920,
            y: 40,
            width: 1280,
            height: 720,
            workspace: "2".to_string(),
            monitor: 1,
        };
        assert_eq!(window_geometry(&window), "-1920,40 1280x720");
    }

    #[test]
    fn percent_decoding_handles_spaces() {
        assert_eq!(
            percent_decode("/run/user/1000/Screenshot%20One.png"),
            PathBuf::from("/run/user/1000/Screenshot One.png")
        );
        assert_eq!(percent_decode("100%"), PathBuf::from("100%"));
    }
}
