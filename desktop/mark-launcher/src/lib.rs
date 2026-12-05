//! Mark Launcher - application launcher backend for Mark Linux.
//!
//! Scans .desktop files from XDG application directories and provides
//! a searchable list of launchable applications. Pure std + glib.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

/// A desktop application entry parsed from a .desktop file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopEntry {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub exec: Option<String>,
    pub categories: Vec<String>,
    pub no_display: bool,
    /// Absolute path to the .desktop file, used for a real GIO launch.
    pub path: PathBuf,
}

/// Scanner for .desktop files across XDG data directories.
pub struct LauncherBackend {
    entries: Vec<DesktopEntry>,
}

impl LauncherBackend {
    /// Build a launcher backend by scanning XDG application directories.
    pub fn scan() -> Self {
        let mut entries = Vec::new();
        let dirs = Self::xdg_data_dirs();

        for dir in &dirs {
            let app_dir = dir.join("applications");
            if let Ok(dir_entries) = std::fs::read_dir(&app_dir) {
                for entry in dir_entries.flatten() {
                    let path = entry.path();
                    if path.extension().map_or(false, |ext| ext == "desktop") {
                        if let Some(desktop) = DesktopEntry::parse_file(&path) {
                            if !desktop.no_display {
                                entries.push(desktop);
                            }
                        }
                    }
                }
            }
        }

        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Self { entries }
    }

    fn xdg_data_dirs() -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Ok(val) = std::env::var("XDG_DATA_DIRS") {
            for part in val.split(':') {
                if !part.is_empty() {
                    dirs.push(PathBuf::from(part));
                }
            }
        }
        if dirs.is_empty() {
            dirs.push(PathBuf::from("/usr/share"));
            dirs.push(PathBuf::from("/usr/local/share"));
        }
        dirs
    }

    /// All scanned entries.
    pub fn entries(&self) -> &[DesktopEntry] {
        &self.entries
    }

    /// Search entries by name, description, or category (case-insensitive).
    pub fn search(&self, query: &str) -> Vec<&DesktopEntry> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return self.entries.iter().collect();
        }
        self.entries
            .iter()
            .filter(|e| {
                e.name.to_lowercase().contains(&q)
                    || e.description
                        .as_deref()
                        .map(|d| d.to_lowercase().contains(&q))
                        .unwrap_or(false)
                    || e.id.to_lowercase().contains(&q)
                    || e.categories.iter().any(|c| c.to_lowercase().contains(&q))
            })
            .collect()
    }

    /// Lookup an entry by its desktop file ID.
    pub fn find(&self, id: &str) -> Option<&DesktopEntry> {
        self.entries.iter().find(|e| e.id == id)
    }
}

impl DesktopEntry {
    /// Parse a .desktop file into a DesktopEntry.
    fn parse_file(path: &PathBuf) -> Option<DesktopEntry> {
        let text = std::fs::read_to_string(path).ok()?;
        let mut in_desktop_entry = false;
        let mut fields: HashMap<String, String> = HashMap::new();

        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if trimmed == "[Desktop Entry]" {
                in_desktop_entry = true;
                continue;
            }
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                in_desktop_entry = false;
                continue;
            }
            if !in_desktop_entry {
                continue;
            }
            if let Some((key, value)) = trimmed.split_once('=') {
                fields.insert(key.trim().to_owned(), value.trim().to_owned());
            }
        }

        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_owned();
        if fields
            .get("Hidden")
            .map(|value| value.trim() == "true")
            .unwrap_or(false)
        {
            return None;
        }
        if fields
            .get("NoDisplay")
            .map(|value| value.trim() == "true")
            .unwrap_or(false)
        {
            return None;
        }
        if let Some(kind) = fields.get("Type") {
            if kind.trim() != "Application" {
                return None;
            }
        }
        let name = fields.get("Name").cloned().unwrap_or_else(|| id.clone());
        let description = fields.get("Comment").cloned();
        let icon = fields.get("Icon").cloned();
        let exec = fields.get("Exec").cloned();
        let categories = fields
            .get("Categories")
            .map(|c| {
                c.split(';')
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let no_display = fields.get("NoDisplay").map_or(false, |v| v == "true");

        Some(DesktopEntry {
            id,
            name,
            description,
            icon,
            exec,
            categories,
            no_display,
            path: path.clone(),
        })
    }
}

/// Display category used by the launcher grid.
pub fn category_label(entry: &DesktopEntry) -> &'static str {
    const ORDER: &[(&str, &str)] = &[
        ("Network", "Internet"),
        ("AudioVideo", "Multimedia"),
        ("Development", "Development"),
        ("Graphics", "Graphics"),
        ("Office", "Office"),
        ("Game", "Games"),
        ("Education", "Education"),
        ("System", "System"),
        ("Settings", "Settings"),
        ("Utility", "Utilities"),
    ];
    for (raw, label) in ORDER {
        if entry.categories.iter().any(|category| category == raw) {
            return label;
        }
    }
    "Other"
}

/// Default recent-applications state file.
pub fn recent_path() -> PathBuf {
    if let Some(state) = std::env::var_os("XDG_STATE_HOME") {
        return PathBuf::from(state).join("leos/launcher-recent");
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join(".local/state/leos/launcher-recent")
}

/// Load recently launched desktop-file IDs.
pub fn load_recent(path: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// Move `id` to the front of a recent list, bounded to `limit`.
pub fn push_recent(recent: &mut Vec<String>, id: &str, limit: usize) {
    recent.retain(|item| item != id);
    recent.insert(0, id.to_owned());
    recent.truncate(limit);
}

/// Persist recently launched desktop-file IDs.
pub fn save_recent(path: &Path, recent: &[String]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut text = String::from("# LEOS launcher recent applications\n");
    for id in recent {
        text.push_str(id);
        text.push('\n');
    }
    std::fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fastrand;
    use std::fs;
    use std::io::Write;

    fn tmp_dir() -> PathBuf {
        std::env::temp_dir().join(format!(
            "mark-launcher-test-{}-{}",
            std::process::id(),
            fastrand::u64(..)
        ))
    }

    #[test]
    fn parses_desktop_entry() {
        let dir = tmp_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("testapp.desktop");
        let mut file = fs::File::create(&path).unwrap();
        writeln!(
            file,
            "[Desktop Entry]\nName=Test App\nComment=A test application\nIcon=test-icon\nExec=test-app %u\nCategories=Office;Utility;\nNoDisplay=false\n"
        )
        .unwrap();
        drop(file);
        let entry = DesktopEntry::parse_file(&path).unwrap();
        assert_eq!(entry.id, "testapp");
        assert_eq!(entry.name, "Test App");
        assert_eq!(entry.description.as_deref(), Some("A test application"));
        assert_eq!(entry.icon.as_deref(), Some("test-icon"));
        assert_eq!(entry.exec.as_deref(), Some("test-app %u"));
        assert_eq!(entry.categories, vec!["Office", "Utility"]);
        assert!(!entry.no_display);
    }

    #[test]
    fn no_display_entries_are_filtered() {
        let dir = tmp_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hidden.desktop");
        let mut file = fs::File::create(&path).unwrap();
        writeln!(
            file,
            "[Desktop Entry]\nName=Hidden App\nExec=hidden-app\nNoDisplay=true\n"
        )
        .unwrap();
        drop(file);
        let entry = DesktopEntry::parse_file(&path);
        assert!(
            entry.is_none(),
            "NoDisplay=true entries should be filtered out"
        );
    }

    #[test]
    fn search_matches_name_and_description() {
        let entries = vec![
            DesktopEntry {
                id: "firefox".to_owned(),
                name: "Firefox".to_owned(),
                description: Some("Web browser".to_owned()),
                icon: None,
                exec: Some("firefox".to_owned()),
                categories: vec!["Network".to_owned()],
                no_display: false,
                path: PathBuf::new(),
            },
            DesktopEntry {
                id: "gimp".to_owned(),
                name: "GIMP".to_owned(),
                description: Some("Image editor".to_owned()),
                icon: None,
                exec: Some("gimp".to_owned()),
                categories: vec!["Graphics".to_owned()],
                no_display: false,
                path: PathBuf::new(),
            },
        ];
        let backend = LauncherBackend { entries };
        let results: Vec<String> = backend
            .search("browser")
            .iter()
            .map(|e| e.name.clone())
            .collect();
        assert_eq!(results, vec!["Firefox"]);
        let results: Vec<String> = backend
            .search("image")
            .iter()
            .map(|e| e.name.clone())
            .collect();
        assert_eq!(results, vec!["GIMP"]);
    }

    #[test]
    fn category_labels_follow_freedesktop_main_categories() {
        let entry = DesktopEntry {
            id: "demo".to_owned(),
            name: "Demo".to_owned(),
            description: None,
            icon: None,
            exec: None,
            categories: vec!["Utility".to_owned(), "Network".to_owned()],
            no_display: false,
            path: PathBuf::new(),
        };
        assert_eq!(category_label(&entry), "Internet");
        let other = DesktopEntry {
            categories: Vec::new(),
            ..entry
        };
        assert_eq!(category_label(&other), "Other");
    }

    #[test]
    fn recent_list_moves_entries_to_front_and_bounds_size() {
        let mut recent = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        push_recent(&mut recent, "b", 3);
        assert_eq!(recent, vec!["b", "a", "c"]);
        push_recent(&mut recent, "d", 3);
        assert_eq!(recent, vec!["d", "b", "a"]);
    }

    #[test]
    fn recent_list_roundtrips_through_disk() {
        let dir = tmp_dir().join("recent");
        let path = dir.join("launcher-recent");
        let recent = vec!["a.desktop".to_owned(), "b.desktop".to_owned()];
        save_recent(&path, &recent).unwrap();
        assert_eq!(load_recent(&path), recent);
    }

    #[test]
    fn hidden_and_non_application_entries_are_rejected() {
        let dir = tmp_dir();
        fs::create_dir_all(&dir).unwrap();
        let hidden = dir.join("hidden.desktop");
        fs::write(
            &hidden,
            "[Desktop Entry]\nType=Application\nName=Hidden\nHidden=true\n",
        )
        .unwrap();
        assert!(DesktopEntry::parse_file(&hidden).is_none());
        let link = dir.join("link.desktop");
        fs::write(
            &link,
            "[Desktop Entry]\nType=Link\nName=Link\nURL=https://example.com\n",
        )
        .unwrap();
        assert!(DesktopEntry::parse_file(&link).is_none());
    }
}
