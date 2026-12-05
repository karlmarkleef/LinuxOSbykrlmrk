//! Shared system backend helpers for Mark Linux components.
//!
//! Provides safe, read-only access to Linux sysfs/procfs and safe command
//! execution. No GTK4 dependency; pure std library so this crate compiles and
//! tests in any Rust toolchain environment.

use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;

/// Read a single line from a sysfs/procfs file, trimmed.
pub fn read_sysfs_line(path: &Path) -> io::Result<String> {
    let text = fs::read_to_string(path)?;
    Ok(text.lines().next().unwrap_or("").trim().to_owned())
}

/// Read all non-empty, non-comment lines from a sysfs/procfs file.
pub fn read_sysfs_lines(path: &Path) -> io::Result<Vec<String>> {
    let text = fs::read_to_string(path)?;
    Ok(text
        .lines()
        .map(|l| l.trim().to_owned())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect())
}

/// Parse a u64 from a sysfs file (e.g. /sys/class/power_supply/BAT0/capacity).
pub fn read_sysfs_u64(path: &Path) -> io::Result<u64> {
    let text = read_sysfs_line(path)?;
    text.parse::<u64>().map_err(|e| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid u64 in {path:?}: {e}"),
        )
    })
}

/// Parse a bool from a sysfs file (e.g. "1" or "true" = true).
pub fn read_sysfs_bool(path: &Path) -> io::Result<bool> {
    let text = read_sysfs_line(path)?;
    Ok(text.eq_ignore_ascii_case("1")
        || text.eq_ignore_ascii_case("true")
        || text.eq_ignore_ascii_case("yes")
        || text.eq_ignore_ascii_case("on"))
}

/// Check whether a path exists.
pub fn path_exists(path: &Path) -> bool {
    path.exists()
}

/// Run a command safely and capture stdout/stderr.
pub fn run_command(program: &str, args: &[&str]) -> io::Result<(i32, String, String)> {
    let output = Command::new(program).args(args).output()?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    Ok((output.status.code().unwrap_or(-1), stdout, stderr))
}

/// Ensure a directory exists, creating it with mode 0755 if needed.
pub fn ensure_dir(path: &Path) -> io::Result<()> {
    if !path.exists() {
        fs::create_dir_all(path)?;
    }
    Ok(())
}

/// Atomic write: write to temp file in same directory, then rename.
pub fn atomic_write(path: &Path, content: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or(Path::new("."));
    let temp = parent.join(format!(
        ".{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    fs::write(&temp, content)?;
    fs::rename(&temp, path)?;
    Ok(())
}

/// List directory entries (file names only).
pub fn list_dir(path: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        if let Some(name) = entry.file_name().to_str() {
            names.push(name.to_owned());
        }
    }
    names.sort();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::fs::File;
    use std::io::Write;
    use std::path::PathBuf;

    fn tmp_dir() -> PathBuf {
        env::temp_dir().join(format!("mark-sys-backend-test-{}", std::process::id()))
    }

    #[test]
    fn read_sysfs_line_returns_first_line() {
        let dir = tmp_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state");
        File::create(&path)
            .unwrap()
            .write_all(b"mem disk\n")
            .unwrap();
        let line = read_sysfs_line(&path).unwrap();
        assert_eq!(line, "mem disk");
    }

    #[test]
    fn read_sysfs_lines_filters_comments() {
        let dir = tmp_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config");
        File::create(&path)
            .unwrap()
            .write_all(b"# comment\nvalue1\n\nvalue2\n")
            .unwrap();
        let lines = read_sysfs_lines(&path).unwrap();
        assert_eq!(lines, vec!["value1", "value2"]);
    }

    #[test]
    fn read_sysfs_bool_accepts_true_values() {
        let dir = tmp_dir();
        fs::create_dir_all(&dir).unwrap();
        for (text, expected) in [
            ("1", true),
            ("true", true),
            ("yes", true),
            ("on", true),
            ("0", false),
            ("false", false),
            ("no", false),
            ("off", false),
        ] {
            let path = dir.join(format!("bool-{text}"));
            File::create(&path)
                .unwrap()
                .write_all(text.as_bytes())
                .unwrap();
            assert_eq!(read_sysfs_bool(&path).unwrap(), expected, "text={text}");
        }
    }

    #[test]
    fn atomic_write_renames_over_target() {
        let dir = tmp_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("target.txt");
        atomic_write(&path, b"first").unwrap();
        atomic_write(&path, b"second").unwrap();
        let content = fs::read_to_string(&path).unwrap();
        assert_eq!(content, "second");
    }

    #[test]
    fn list_dir_returns_sorted_names() {
        let dir = tmp_dir().join("listdir-test");
        fs::create_dir_all(&dir).unwrap();
        for name in ["c.txt", "a.txt", "b.txt"] {
            File::create(dir.join(name)).unwrap();
        }
        let names = list_dir(&dir).unwrap();
        assert_eq!(names, vec!["a.txt", "b.txt", "c.txt"]);
    }
}
