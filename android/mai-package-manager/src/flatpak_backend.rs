//! Flatpak backend for MAI Package Manager

use std::path::PathBuf;
use std::time::SystemTime;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use tracing::info;

/// Flatpak backend for package management
pub struct FlatpakBackend {
    // Retained for future Flatpak cache/system-scope wiring without altering `FlatpakBackend::new`.
    #[allow(dead_code)]
    cache_dir: PathBuf,
    user_install: bool,
    #[allow(dead_code)]
    system_install: bool,
    remote_name: String,
    repo_url: String,
}

impl FlatpakBackend {
    pub fn new(cache_dir: PathBuf) -> Self {
        Self {
            cache_dir,
            user_install: true,
            system_install: false,
            remote_name: "flathub".to_string(),
            repo_url: "https://flathub.org/repo/flathub.flatpakrepo".to_string(),
        }
    }

    /// Initialize Flatpak
    pub async fn initialize(&mut self) -> Result<(), anyhow::Error> {
        // Check if flatpak is installed
        let output = tokio::process::Command::new("flatpak")
            .arg("--version")
            .output()
            .await?;

        if !output.status.success() {
            return Err(anyhow::anyhow!("Flatpak not installed"));
        }

        // Ensure flathub remote is added
        self.ensure_remote().await?;

        Ok(())
    }

    async fn ensure_remote(&self) -> Result<(), anyhow::Error> {
        let output = tokio::process::Command::new("flatpak")
            .args(["remotes", "--show"])
            .output()
            .await?;

        let output_str = String::from_utf8_lossy(&output.stdout);
        if !output_str.contains(&self.remote_name) {
            info!("Adding Flathub remote");
            let output = tokio::process::Command::new("flatpak")
                .args([
                    "remote-add",
                    "--if-not-exists",
                    &self.remote_name,
                    &self.repo_url,
                ])
                .output()
                .await?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(anyhow::anyhow!("Failed to add Flathub remote: {}", stderr));
            }
        }

        Ok(())
    }

    /// Search for packages
    pub async fn search(&self, query: &str) -> Result<Vec<FlatpakPackage>, anyhow::Error> {
        let output = tokio::process::Command::new("flatpak")
            .args(["search", "--columns=name,description,application,runtime,version,branch,origin,installation,arch", query])
            .output()
            .await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow::anyhow!("Flatpak search failed: {}", stderr));
        }

        let output_str = String::from_utf8_lossy(&output.stdout);
        let mut packages = Vec::new();

        for line in output_str.lines() {
            if line.trim().is_empty() {
                continue;
            }

            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() >= 8 {
                packages.push(FlatpakPackage {
                    name: parts[0].to_string(),
                    description: parts[1].to_string(),
                    application_id: parts[2].to_string(),
                    runtime: parts[3].to_string(),
                    version: parts[4].to_string(),
                    branch: parts[5].to_string(),
                    origin: parts[6].to_string(),
                    installation: parts[7].to_string(),
                    arch: parts.get(8).unwrap_or(&"").to_string(),
                });
            }
        }

        Ok(packages)
    }

    /// Install a Flatpak application
    pub async fn install(
        &self,
        app_id: &str,
        progress_tx: tokio::sync::mpsc::Sender<super::InstallProgress>,
    ) -> Result<super::PackageInfo, anyhow::Error> {
        let progress = super::InstallProgress {
            package_id: app_id.to_string(),
            status: super::InstallStatus::Downloading,
            progress_percent: 0.0,
            bytes_downloaded: 0,
            total_bytes: 0,
            current_file: "downloading".to_string(),
            speed_bps: 0,
            eta_seconds: None,
            error: None,
        };

        let _ = progress_tx.send(progress.clone()).await;

        // Build flatpak install command
        let mut cmd = tokio::process::Command::new("flatpak");
        cmd.args(["install", "--assumeyes", "--noninteractive"]);

        if self.user_install {
            cmd.arg("--user");
        } else {
            cmd.arg("--system");
        }

        cmd.args([&self.remote_name, app_id])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        // Start installation
        let mut child = cmd.spawn()?;

        // Monitor progress
        let mut progress = super::InstallProgress {
            package_id: app_id.to_string(),
            status: super::InstallStatus::Downloading,
            progress_percent: 0.0,
            bytes_downloaded: 0,
            total_bytes: 0,
            current_file: "downloading".to_string(),
            speed_bps: 0,
            eta_seconds: None,
            error: None,
        };

        let _ = progress_tx.send(progress.clone()).await;

        // Stream stdout once for progress updates.
        if let Some(stdout) = child.stdout.take() {
            use tokio::io::{AsyncBufReadExt, BufReader};
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(progress_update) = self.parse_progress(&line).await {
                    progress.progress_percent = progress_update;
                    let _ = progress_tx.send(progress.clone()).await;
                }
            }
        }

        let output = child.wait_with_output().await?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow::anyhow!("Flatpak install failed: {}", stderr.trim()));
        }

        progress.status = super::InstallStatus::Installed;
        progress.progress_percent = 100.0;
        let _ = progress_tx.send(progress).await;

        // Get installed package info
        self.get_package_info(app_id).await
    }

    async fn parse_progress(&self, line: &str) -> Option<f32> {
        // Parse flatpak progress output
        // Example: "Downloading: 45.2 MB / 120.5 MB (37%)"
        if line.contains("%") {
            // Extract percentage
            if let Some(start) = line.find('(')
                && let Some(end) = line[start..].find('%')
            {
                let num_str = &line[start + 1..start + end];
                if let Ok(percent) = num_str.parse::<f32>() {
                    return Some(percent);
                }
            }
        }
        None
    }

    async fn get_package_info(&self, app_id: &str) -> Result<super::PackageInfo, anyhow::Error> {
        let output = tokio::process::Command::new("flatpak")
            .args(["info", "--", app_id])
            .output()
            .await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow::anyhow!(
                "flatpak info failed for {app_id}: {}",
                stderr.trim()
            ));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut info = super::PackageInfo {
            id: app_id.to_string(),
            name: app_id.to_string(),
            installed: true,
            source: super::PackageSource::Flatpak,
            ..super::PackageInfo::default()
        };
        for line in stdout.lines() {
            if let Some((key, value)) = line.split_once(':') {
                let value = value.trim();
                match key.trim() {
                    "ID" if !value.is_empty() => info.id = value.to_string(),
                    "Version" if !value.is_empty() => info.version = value.to_string(),
                    "License" if !value.is_empty() => info.license = value.to_string(),
                    _ => {}
                }
            }
        }
        Ok(info)
    }

    /// Remove a Flatpak application
    pub async fn remove(&self, app_id: &str) -> Result<(), anyhow::Error> {
        let output = tokio::process::Command::new("flatpak")
            .args(["uninstall", "--assumeyes", "--noninteractive", app_id])
            .output()
            .await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow::anyhow!("Flatpak uninstall failed: {}", stderr));
        }

        Ok(())
    }

    /// Update Flatpak applications
    pub async fn update(
        &self,
        app_id: Option<&str>,
    ) -> Result<Vec<super::PackageInfo>, anyhow::Error> {
        let mut cmd = tokio::process::Command::new("flatpak");
        cmd.args(["update", "--assumeyes", "--noninteractive"]);

        if self.user_install {
            cmd.arg("--user");
        } else {
            cmd.arg("--system");
        }

        if let Some(id) = app_id {
            cmd.arg(id);
        }

        let output = cmd.output().await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow::anyhow!("Flatpak update failed: {}", stderr));
        }

        // Parse updated packages
        Ok(Vec::new())
    }

    /// List installed Flatpak applications
    pub async fn list_installed(&self) -> Result<Vec<super::PackageInfo>, anyhow::Error> {
        let output = tokio::process::Command::new("flatpak")
            .args([
                "list",
                "--app",
                "--columns=name,application,version,branch,origin,installation",
            ])
            .output()
            .await?;

        let output_str = String::from_utf8_lossy(&output.stdout);
        let mut packages = Vec::new();

        for line in output_str.lines().skip(1) {
            // Skip header
            if line.trim().is_empty() {
                continue;
            }
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() >= 6 {
                packages.push(super::PackageInfo {
                    id: parts[1].to_string(),
                    name: parts[0].to_string(),
                    version: parts[2].to_string(),
                    version_code: None,
                    description: String::new(),
                    summary: String::new(),
                    icon_url: None,
                    developer: String::new(),
                    developer_url: None,
                    license: String::new(),
                    size_bytes: 0,
                    installed_size: 0,
                    installed_date: Some(SystemTime::now()),
                    update_available: false,
                    latest_version: None,
                    architecture: super::Architecture::X86_64,
                    min_sdk_version: None,
                    target_sdk_version: None,
                    permissions: None,
                    android_metadata: None,
                    features: Vec::new(),
                    screenshots: Vec::new(),
                    rating: None,
                    review_count: 0,
                    installed: true,
                    source: super::PackageSource::Flatpak,
                    update_date: None,
                    signature: None,
                    signatures: vec![],
                    installed_path: None,
                    apk_path: None,
                });
            }
        }

        Ok(packages)
    }
}

/// Flatpak package info
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlatpakPackage {
    pub name: String,
    pub description: String,
    pub application_id: String,
    pub runtime: String,
    pub version: String,
    pub branch: String,
    pub origin: String,
    pub installation: String,
    pub arch: String,
}
