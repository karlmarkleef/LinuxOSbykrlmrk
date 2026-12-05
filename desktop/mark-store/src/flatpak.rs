//! Flatpak backend for Mark Store - application management via flatpak.
//!
//! Provides search, install, remove, info, and list operations backed by
//! the real `flatpak` command. Uses a runner trait so unit tests can run
//! against fake flatpak output without touching the system.

use std::process::Command;

/// Interface for executing flatpak commands.
pub trait FlatpakRunner {
    /// Run a flatpak command and return its standard output.
    fn run(&self, args: &[&str]) -> Result<String, String>;
}

/// Default runner that executes the real flatpak binary.
pub struct RealRunner;

impl FlatpakRunner for RealRunner {
    fn run(&self, args: &[&str]) -> Result<String, String> {
        if args.is_empty() {
            return Err("empty flatpak command".to_owned());
        }
        let output = Command::new("flatpak")
            .args(args)
            .output()
            .map_err(|error| format!("failed to execute flatpak: {error}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            let detail = if stderr.is_empty() {
                format!("flatpak {}", args.join(" "))
            } else {
                stderr
            };
            return Err(detail);
        }
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }
}

/// Result of a flatpak application metadata lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatpakApp {
    pub name: String,
    pub application_id: String,
    pub version: Option<String>,
    pub description: Option<String>,
    pub installed: bool,
}

/// Flatpak backend used by Mark Store for browsing and managing Flatpak apps.
pub struct FlatpakBackend {
    runner: Box<dyn FlatpakRunner>,
}

impl FlatpakBackend {
    pub fn new() -> Self {
        Self {
            runner: Box::new(RealRunner),
        }
    }

    pub fn with_runner(runner: Box<dyn FlatpakRunner>) -> Self {
        Self { runner }
    }

    /// List available Flatpak applications from configured remotes.
    pub fn list_available(&self) -> Result<Vec<FlatpakApp>, String> {
        let output = self.runner.run(&["--appstream", "list"])?;
        Ok(parse_appstream(&output))
    }

    /// Search Flatpak remotes for applications matching a pattern.
    pub fn search(&self, pattern: &str) -> Result<Vec<FlatpakApp>, String> {
        let output = self.runner.run(&["search", pattern])?;
        Ok(parse_search(&output))
    }

    /// Fetch metadata for one Flatpak application.
    pub fn info(&self, app_id: &str) -> Result<FlatpakApp, String> {
        let output = self.runner.run(&["info", app_id])?;
        Ok(parse_info(&output, app_id))
    }

    /// Install a Flatpak application. Requires prior user confirmation.
    pub fn install(&self, app_id: &str) -> Result<String, String> {
        self.runner.run(&["install", "-y", "flathub", app_id])
    }

    /// Remove a Flatpak application. Requires prior user confirmation.
    pub fn remove(&self, app_id: &str) -> Result<String, String> {
        self.runner.run(&["uninstall", "-y", app_id])
    }

    /// List installed Flatpak applications.
    pub fn installed(&self) -> Result<Vec<FlatpakApp>, String> {
        let output = self.runner.run(&["list", "--app"])?;
        Ok(parse_installed(&output))
    }
}

/// Parse `flatpak --appstream list` output.
fn parse_appstream(output: &str) -> Vec<FlatpakApp> {
    let mut apps = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('\t').collect();
        if parts.len() >= 4 {
            apps.push(FlatpakApp {
                name: parts[0].to_owned(),
                application_id: parts[1].to_owned(),
                version: Some(parts[2].to_owned()),
                description: Some(parts[3].to_owned()),
                installed: false,
            });
        }
    }
    apps
}

/// Parse `flatpak search` output (two-column: application_id / description).
fn parse_search(output: &str) -> Vec<FlatpakApp> {
    let mut apps = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("Application ID") {
            continue;
        }
        let parts: Vec<&str> = trimmed.splitn(2, '\t').collect();
        if !parts.is_empty() && !parts[0].is_empty() {
            apps.push(FlatpakApp {
                name: parts[0].split('.').last().unwrap_or(parts[0]).to_owned(),
                application_id: parts[0].to_owned(),
                version: None,
                description: parts.get(1).map(|s| s.to_string()),
                installed: false,
            });
        }
    }
    apps
}

/// Parse `flatpak info` output (key: value lines).
fn parse_info(output: &str, app_id: &str) -> FlatpakApp {
    let mut name = None;
    let mut version = None;
    let mut description = None;
    for line in output.lines() {
        if let Some((key, value)) = line.split_once(':') {
            let key = key.trim();
            let value = value.trim();
            match key {
                "Name" => name = Some(value.to_owned()),
                "Version" => version = Some(value.to_owned()),
                "Description" => description = Some(value.to_owned()),
                _ => {}
            }
        }
    }
    FlatpakApp {
        name: name.unwrap_or_else(|| app_id.to_owned()),
        application_id: app_id.to_owned(),
        version,
        description,
        installed: false,
    }
}

/// Parse `flatpak list --app` output (tab-separated: name / application_id / version / origin).
fn parse_installed(output: &str) -> Vec<FlatpakApp> {
    let mut apps = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('\t').collect();
        if parts.len() >= 2 {
            apps.push(FlatpakApp {
                name: parts[0].to_owned(),
                application_id: parts[1].to_owned(),
                version: parts.get(2).map(|s| s.to_string()),
                description: None,
                installed: true,
            });
        }
    }
    apps
}

#[cfg(test)]
mod tests {
    use super::{
        FlatpakBackend, FlatpakRunner, parse_appstream, parse_info, parse_installed, parse_search,
    };

    struct FakeRunner {
        output: String,
        fail: bool,
    }

    impl FlatpakRunner for FakeRunner {
        fn run(&self, _args: &[&str]) -> Result<String, String> {
            if self.fail {
                return Err("flatpak error".to_owned());
            }
            Ok(self.output.clone())
        }
    }

    #[test]
    fn parses_appstream_output() {
        let apps = parse_appstream(
            "Firefox\torg.mozilla.firefox\t120.0\tWeb browser\n\
             GIMP\torg.gimp.GIMP\t2.10.38\tImage editor\n",
        );
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].name, "Firefox");
        assert_eq!(apps[0].application_id, "org.mozilla.firefox");
        assert_eq!(apps[0].version, Some("120.0".to_owned()));
        assert_eq!(apps[1].name, "GIMP");
        assert!(apps[0].installed == false);
    }

    #[test]
    fn parses_search_output() {
        let apps = parse_search(
            "Application ID\tDescription\n\
             org.mozilla.firefox\tWeb browser\n\
             org.gimp.GIMP\tImage editor\n",
        );
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].application_id, "org.mozilla.firefox");
        assert_eq!(apps[0].name, "firefox");
    }

    #[test]
    fn parses_info_output() {
        let app = parse_info(
            "Name: Firefox\n\
             Version: 120.0\n\
             Description: Web browser\n\
             Application ID: org.mozilla.firefox\n",
            "org.mozilla.firefox",
        );
        assert_eq!(app.name, "Firefox");
        assert_eq!(app.version, Some("120.0".to_owned()));
        assert_eq!(app.description, Some("Web browser".to_owned()));
        assert_eq!(app.application_id, "org.mozilla.firefox");
    }

    #[test]
    fn parses_installed_output() {
        let apps = parse_installed(
            "Firefox\torg.mozilla.firefox\t120.0\tflathub\n\
             GIMP\torg.gimp.GIMP\t2.10.38\tflathub\n",
        );
        assert_eq!(apps.len(), 2);
        assert!(apps[0].installed);
        assert_eq!(apps[0].application_id, "org.mozilla.firefox");
    }

    #[test]
    fn search_uses_runner_output() {
        let backend = FlatpakBackend::with_runner(Box::new(FakeRunner {
            output: "org.mozilla.firefox\tWeb browser\n".to_owned(),
            fail: false,
        }));
        let results = backend.search("fire").unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].application_id, "org.mozilla.firefox");
    }

    #[test]
    fn install_propagates_runner_failures() {
        let backend = FlatpakBackend::with_runner(Box::new(FakeRunner {
            output: String::new(),
            fail: true,
        }));
        assert!(backend.install("org.mozilla.firefox").is_err());
        assert!(backend.remove("org.mozilla.firefox").is_err());
    }
}
