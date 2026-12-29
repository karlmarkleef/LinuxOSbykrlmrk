//! AUR (Arch User Repository) backend for MAI Package Manager

use std::path::PathBuf;
use std::time::SystemTime;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use reqwest;

fn validate_aur_package_name(pkg_name: &str) -> Result<(), anyhow::Error> {
    if pkg_name.is_empty()
        || pkg_name.len() > 128
        || pkg_name.starts_with('-')
        || pkg_name.starts_with('.')
        || pkg_name.contains("..")
        || !pkg_name.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'@' | b'.' | b'_' | b'+' | b'-')
        })
    {
        return Err(anyhow::anyhow!("invalid Arch package name: {pkg_name}"));
    }
    Ok(())
}

/// AUR (Arch User Repository) backend for package management
pub struct AurBackend {
    cache_dir: PathBuf,
    build_dir: PathBuf,
    // Retained for future makepkg/GPG/parallelism wiring without changing the backend struct layout.
    #[allow(dead_code)]
    makepkg_config: String,
    #[allow(dead_code)]
    gpg_key: Option<String>,
    #[allow(dead_code)]
    verify_signatures: bool,
    #[allow(dead_code)]
    parallel_jobs: usize,
}

impl AurBackend {
    pub fn new(cache_dir: PathBuf, build_dir: PathBuf) -> Self {
        Self {
            cache_dir,
            build_dir,
            makepkg_config: "/etc/makepkg.conf".to_string(),
            gpg_key: None,
            verify_signatures: true,
            parallel_jobs: num_cpus::get(),
        }
    }

    /// Initialize AUR backend
    pub async fn initialize(&mut self) -> Result<(), anyhow::Error> {
        // Check if required tools are available
        self.check_dependencies().await?;

        // Ensure cache and build directories exist
        tokio::fs::create_dir_all(&self.cache_dir).await?;
        tokio::fs::create_dir_all(&self.build_dir).await?;

        Ok(())
    }

    async fn check_dependencies(&self) -> Result<(), anyhow::Error> {
        let tools = ["git", "makepkg", "pacman", "gpg", "curl"];
        for tool in tools {
            let output = tokio::process::Command::new("which")
                .arg(tool)
                .output()
                .await?;

            if !output.status.success() {
                return Err(anyhow::anyhow!("Required tool '{}' not found", tool));
            }
        }
        Ok(())
    }

    /// Search AUR packages
    pub async fn search(&self, query: &str) -> Result<Vec<AurPackage>, anyhow::Error> {
        let url = format!(
            "https://aur.archlinux.org/rpc/?v=5&type=search&arg={}",
            urlencoding::encode(query)
        );

        let client = reqwest::Client::new();
        let response = client
            .get(&url)
            .header("User-Agent", "MarkLinux/0.1.0")
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(anyhow::anyhow!("AUR search failed: {}", response.status()));
        }

        let response: AurSearchResponse = response.json().await?;

        Ok(response.results.into_iter().map(|r| r.into()).collect())
    }

    /// Get package info from AUR
    pub async fn get_package_info(&self, pkg_name: &str) -> Result<AurPackageInfo, anyhow::Error> {
        let url = format!(
            "https://aur.archlinux.org/rpc/?v=5&type=info&arg={}",
            urlencoding::encode(pkg_name)
        );

        let client = reqwest::Client::new();
        let response = client
            .get(&url)
            .header("User-Agent", "MarkLinux/0.1.0")
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(anyhow::anyhow!(
                "AUR info request failed: {}",
                response.status()
            ));
        }

        let response: AurInfoResponse = response.json().await?;

        if response.results.is_empty() {
            return Err(anyhow::anyhow!("Package not found: {}", pkg_name));
        }

        Ok(response.results[0].clone().into())
    }

    /// Build and install package from AUR
    pub async fn install(
        &self,
        pkg_name: &str,
        progress_tx: tokio::sync::mpsc::Sender<super::InstallProgress>,
    ) -> Result<super::PackageInfo, anyhow::Error> {
        validate_aur_package_name(pkg_name)?;
        let mut progress = super::InstallProgress {
            package_id: pkg_name.to_string(),
            status: super::InstallStatus::Downloading,
            progress_percent: 0.0,
            bytes_downloaded: 0,
            total_bytes: 0,
            current_file: "cloning".to_string(),
            speed_bps: 0,
            eta_seconds: None,
            error: None,
        };

        let _ = progress_tx.send(progress.clone()).await;

        // Clone the AUR package
        let pkg_dir = self.build_dir.join(pkg_name);
        if pkg_dir.exists() {
            tokio::fs::remove_dir_all(&pkg_dir).await?;
        }

        progress.status = super::InstallStatus::Downloading;
        progress.current_file = "cloning".to_string();
        let _ = progress_tx.send(progress.clone()).await;

        // Clone the AUR repository
        let repo_url = format!("https://aur.archlinux.org/{}.git", pkg_name);
        let output = tokio::process::Command::new("git")
            .args(["clone", "--depth", "1", "--", &repo_url, pkg_name])
            .current_dir(&self.build_dir)
            .output()
            .await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow::anyhow!("Git clone failed: {}", stderr));
        }

        progress.progress_percent = 25.0;
        progress.current_file = "building".to_string();
        progress.status = super::InstallStatus::Installing;
        let _ = progress_tx.send(progress.clone()).await;

        // Build package with makepkg
        let output = tokio::process::Command::new("makepkg")
            .args(["-si", "--noconfirm", "--needed"])
            .current_dir(&pkg_dir)
            .output()
            .await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow::anyhow!("makepkg failed: {}", stderr));
        }

        // Find built package
        let mut entries = tokio::fs::read_dir(&pkg_dir).await?;
        let mut pkg_file = None;
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".pkg.tar.zst"))
            {
                pkg_file = Some(path);
                break;
            }
        }

        let pkg_file = pkg_file.ok_or_else(|| anyhow::anyhow!("No package file found"))?;

        // Install with pacman
        let output = tokio::process::Command::new("sudo")
            .args(["pacman", "-U", "--noconfirm", "--"])
            .arg(&pkg_file)
            .output()
            .await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow::anyhow!("pacman install failed: {}", stderr));
        }

        progress.progress_percent = 100.0;
        progress.status = super::InstallStatus::Installed;
        progress.current_file = "complete".to_string();
        let _ = progress_tx.send(progress.clone()).await;

        // Get installed package info
        self.get_package_info_full(pkg_name).await
    }

    /// Remove package
    pub async fn remove(&self, pkg_name: &str) -> Result<(), anyhow::Error> {
        validate_aur_package_name(pkg_name)?;
        let output = tokio::process::Command::new("sudo")
            .args(["pacman", "-Rns", "--noconfirm", "--", pkg_name])
            .output()
            .await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow::anyhow!("pacman remove failed: {}", stderr));
        }

        // Clean build directory
        let pkg_dir = self.build_dir.join(pkg_name);
        if pkg_dir.exists() {
            tokio::fs::remove_dir_all(&pkg_dir).await?;
        }

        Ok(())
    }

    /// Update package
    pub async fn update(&self, pkg_name: &str) -> Result<super::PackageInfo, anyhow::Error> {
        // Rebuild and reinstall
        self.remove(pkg_name).await?;
        self.install(pkg_name, tokio::sync::mpsc::channel(1).0)
            .await
    }

    /// Get package info from AUR (returns super::PackageInfo)
    pub async fn get_package_info_full(
        &self,
        pkg_name: &str,
    ) -> Result<super::PackageInfo, anyhow::Error> {
        let pkg = self.get_package_info(pkg_name).await?;

        // Get installed version
        let installed = self.is_installed(pkg_name).await?;

        Ok(super::PackageInfo {
            id: pkg.name.clone(),
            name: pkg.name.clone(),
            version: pkg.version.clone(),
            version_code: None,
            description: pkg.description.clone(),
            summary: pkg.description.clone(),
            icon_url: None,
            developer: pkg.maintainer.clone(),
            developer_url: Some(format!("https://aur.archlinux.org/packages/{}", pkg.name)),
            license: pkg.license.join(", "),
            size_bytes: Self::pkg_size(&pkg).await.unwrap_or(0),
            installed_size: 0,
            installed_date: if installed {
                Some(SystemTime::now())
            } else {
                None
            },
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
            installed,
            source: super::PackageSource::AUR,
            update_date: None,
            signature: None,
            signatures: vec![],
            installed_path: None,
            apk_path: None,
        })
    }

    async fn is_installed(&self, pkg_name: &str) -> Result<bool, anyhow::Error> {
        validate_aur_package_name(pkg_name)?;
        let output = tokio::process::Command::new("pacman")
            .args(["-Q", "--", pkg_name])
            .output()
            .await?;

        Ok(output.status.success())
    }

    async fn pkg_size(_pkg: &AurPackageInfo) -> Result<u64, anyhow::Error> {
        // Estimate package size
        Ok(0)
    }
}

/// AUR package from search
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AurPackage {
    pub name: String,
    pub version: String,
    pub description: String,
    pub url: String,
    pub num_votes: u32,
    pub popularity: f64,
    pub out_of_date: Option<u64>,
    pub maintainer: String,
    pub first_submitted: u64,
    pub last_modified: u64,
    pub license: Vec<String>,
    pub dependencies: Vec<String>,
    pub make_dependencies: Vec<String>,
    pub check_dependencies: Vec<String>,
    pub provides: Vec<String>,
    pub conflicts: Vec<String>,
    pub replaces: Vec<String>,
}

impl From<AurSearchResult> for AurPackage {
    fn from(r: AurSearchResult) -> Self {
        let name = r.name.clone();
        Self {
            name: name.clone(),
            version: r.version,
            description: r.description,
            url: format!("https://aur.archlinux.org/packages/{}", name),
            num_votes: r.num_votes,
            popularity: r.popularity,
            out_of_date: r.out_of_date,
            maintainer: r.maintainer,
            first_submitted: r.first_submitted,
            last_modified: r.last_modified,
            license: r.license,
            dependencies: r.depends,
            make_dependencies: r.make_depends,
            check_dependencies: r.check_depends,
            provides: r.provides,
            conflicts: r.conflicts,
            replaces: r.replaces,
        }
    }
}

/// AUR search response
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct AurSearchResponse {
    results: Vec<AurSearchResult>,
    version: u32,
    type_: String,
    result_count: u32,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct AurSearchResult {
    name: String,
    version: String,
    description: String,
    url: String,
    num_votes: u32,
    popularity: f64,
    out_of_date: Option<u64>,
    maintainer: String,
    first_submitted: u64,
    last_modified: u64,
    license: Vec<String>,
    depends: Vec<String>,
    make_depends: Vec<String>,
    check_depends: Vec<String>,
    provides: Vec<String>,
    conflicts: Vec<String>,
    replaces: Vec<String>,
}

/// AUR package info response
#[derive(Debug, Deserialize, Clone)]
#[allow(dead_code)]
struct AurInfoResponse {
    results: Vec<AurInfoResult>,
    version: u32,
    type_: String,
    result_count: u32,
}

/// AUR package info result
#[derive(Debug, Deserialize, Clone)]
#[allow(dead_code)]
struct AurInfoResult {
    name: String,
    version: String,
    description: String,
    url: String,
    num_votes: u32,
    popularity: f64,
    out_of_date: Option<u64>,
    maintainer: String,
    first_submitted: u64,
    last_modified: u64,
    license: Vec<String>,
    depends: Vec<String>,
    make_depends: Vec<String>,
    check_depends: Vec<String>,
    provides: Vec<String>,
    conflicts: Vec<String>,
    replaces: Vec<String>,
}

impl From<AurInfoResult> for AurPackageInfo {
    fn from(r: AurInfoResult) -> Self {
        let name = r.name.clone();
        Self {
            name: name.clone(),
            version: r.version,
            description: r.description,
            url: format!("https://aur.archlinux.org/packages/{}", name),
            num_votes: r.num_votes,
            popularity: r.popularity,
            out_of_date: r.out_of_date,
            maintainer: r.maintainer,
            first_submitted: r.first_submitted,
            last_modified: r.last_modified,
            license: r.license,
            dependencies: r.depends,
            make_dependencies: r.make_depends,
            check_dependencies: r.check_depends,
            provides: r.provides,
            conflicts: r.conflicts,
            replaces: r.replaces,
        }
    }
}

/// AUR package info
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AurPackageInfo {
    pub name: String,
    pub version: String,
    pub description: String,
    pub url: String,
    pub num_votes: u32,
    pub popularity: f64,
    pub out_of_date: Option<u64>,
    pub maintainer: String,
    pub first_submitted: u64,
    pub last_modified: u64,
    pub license: Vec<String>,
    pub dependencies: Vec<String>,
    pub make_dependencies: Vec<String>,
    pub check_dependencies: Vec<String>,
    pub provides: Vec<String>,
    pub conflicts: Vec<String>,
    pub replaces: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aur_package_name_validation_rejects_traversal_and_flags() {
        assert!(validate_aur_package_name("waydroid").is_ok());
        assert!(validate_aur_package_name("lib32-mesa-git").is_ok());
        assert!(validate_aur_package_name("g++").is_ok());
        for bad in ["", "../escape", "a/b", "-flag", ".hidden", "BadCase"] {
            assert!(
                validate_aur_package_name(bad).is_err(),
                "{bad:?} must be rejected"
            );
        }
    }
}
