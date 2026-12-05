//! Shared services for Mark Linux components.
//!
//! Provides settings persistence, logging, and safe command execution helpers
//! used by backend crates. No GTK4 dependency; pure std library.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Read a key=value settings file into a Vec of (key, value) pairs.
pub fn read_settings(path: &Path) -> io::Result<Vec<(String, String)>> {
    let text = fs::read_to_string(path)?;
    let mut pairs = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = trimmed.split_once('=') {
            pairs.push((key.trim().to_owned(), value.trim().to_owned()));
        }
    }
    Ok(pairs)
}

/// Write settings as key=value pairs atomically.
pub fn write_settings(path: &Path, pairs: &[(String, String)]) -> io::Result<()> {
    let mut text = String::new();
    for (key, value) in pairs {
        text.push_str(&format!("{key}={value}\n"));
    }
    mark_system_backend::atomic_write(path, text.as_bytes())
}

/// Get a single setting value by key.
pub fn get_setting(path: &Path, key: &str) -> io::Result<Option<String>> {
    let pairs = read_settings(path)?;
    Ok(pairs.into_iter().find(|(k, _)| k == key).map(|(_, v)| v))
}

/// Set a single setting value by key (creates or updates).
pub fn set_setting(path: &Path, key: &str, value: &str) -> io::Result<()> {
    let mut pairs = read_settings(path).unwrap_or_default();
    if let Some((_, existing)) = pairs.iter_mut().find(|(k, _)| k == key) {
        *existing = value.to_owned();
    } else {
        pairs.push((key.to_owned(), value.to_owned()));
    }
    write_settings(path, &pairs)
}

/// Log a message with a tag to stderr (or a log file if available).
pub fn log(tag: &str, message: &str) {
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    eprintln!("[{timestamp}] [{tag}] {message}");
}

/// Run a command safely and return exit code, stdout, stderr.
pub fn run_command(program: &str, args: &[&str]) -> io::Result<(i32, String, String)> {
    let output = Command::new(program).args(args).output()?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    Ok((output.status.code().unwrap_or(-1), stdout, stderr))
}

/// Run a command and return only stdout (trimmed).
pub fn run_command_stdout(program: &str, args: &[&str]) -> io::Result<String> {
    let (_, stdout, _) = run_command(program, args)?;
    Ok(stdout.trim().to_owned())
}

/// Ensure a directory exists.
pub fn ensure_dir(path: &Path) -> io::Result<()> {
    if !path.exists() {
        fs::create_dir_all(path)?;
    }
    Ok(())
}

/// Resolve the Mark Linux data directory (/var/lib/marklinux).
pub fn mark_data_dir() -> PathBuf {
    PathBuf::from("/var/lib/marklinux")
}

/// Resolve the Mark Linux config directory (~/.config/marklinux).
pub fn mark_config_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".config/marklinux"))
        .unwrap_or_else(|| PathBuf::from("/root/.config/marklinux"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::path::PathBuf;

    fn tmp_dir() -> PathBuf {
        env::temp_dir().join(format!("mark-shared-services-test-{}", std::process::id()))
    }

    #[test]
    fn read_write_settings_roundtrip() {
        let dir = tmp_dir().join("roundtrip");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.conf");
        write_settings(
            &path,
            &[
                ("primary-button".to_owned(), "right".to_owned()),
                ("pointer-speed".to_owned(), "1.5".to_owned()),
            ],
        )
        .unwrap();
        let pairs = read_settings(&path).unwrap();
        assert_eq!(pairs.len(), 2);
        assert_eq!(pairs[0], ("primary-button".to_owned(), "right".to_owned()));
        assert_eq!(pairs[1], ("pointer-speed".to_owned(), "1.5".to_owned()));
    }

    #[test]
    fn get_setting_returns_value() {
        let dir = tmp_dir().join("get-value");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.conf");
        write_settings(
            &path,
            &[("wallpaper".to_owned(), "/usr/share/bg.png".to_owned())],
        )
        .unwrap();
        let val = get_setting(&path, "wallpaper").unwrap();
        assert_eq!(val, Some("/usr/share/bg.png".to_owned()));
        assert_eq!(get_setting(&path, "nonexistent").unwrap(), None);
    }

    #[test]
    fn set_setting_updates_existing() {
        let dir = tmp_dir().join("update-existing");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.conf");
        write_settings(&path, &[("wallpaper".to_owned(), "a.png".to_owned())]).unwrap();
        set_setting(&path, "wallpaper", "b.png").unwrap();
        let val = get_setting(&path, "wallpaper").unwrap();
        assert_eq!(val, Some("b.png".to_owned()));
    }

    #[test]
    fn set_setting_creates_new() {
        let dir = tmp_dir().join("create-new");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.conf");
        set_setting(&path, "new-key", "new-value").unwrap();
        let val = get_setting(&path, "new-key").unwrap();
        assert_eq!(val, Some("new-value".to_owned()));
    }

    #[test]
    fn log_writes_to_stderr() {
        // Just ensure it doesn't panic
        log("test", "test message");
    }
}
