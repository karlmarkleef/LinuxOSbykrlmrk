//! APK installer for MAI Package Manager
//!
//! Real APK installation and removal for Android applications running inside
//! a Waydroid/LXC container. Uses `pm install`/`pm uninstall` via `lxc-attach`
//! and the `mark-apk-inspector` library for APK validation.
//!
//! No simulated installations: every operation performs a real Android package
//! manager command inside the container and captures the actual result.
//!
//! ## Split APK Support (Design Only — Not Implemented)
//!
//! Split APKs (APK splits for different densities, architectures, languages, etc.)
//! are not yet supported. The current `install_apk()` installs a single monolithic
//! APK file via `pm install -r`. To support split APKs, the implementation would
//! need to:
//! 1. Detect split APKs (base + config splits) via `mark-apk-inspector`.
//! 2. Use `pm install-multiple` (Android 7.0+) or create a split install session.
//! 3. Copy all split APKs into the container before installation.
//! 4. Track split associations so uninstall removes all splits.
//!
//! This is documented as a limitation, not implemented, to avoid reporting
//! split APK support that does not exist.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tracing::{info, warn};

use super::{
    ApkValidationResult, Architecture, PackageInfo, PackageManagerError, PackageManagerResult,
    PackageSource,
};

/// APK installer for MAI Package Manager
///
/// Low-level install and update entry points are intentionally `pub(crate)`:
/// external crates cannot bypass [`crate::transaction::PackageTransactionManager`],
/// which is the policy gate that enforces signature verification and journaling.
/// The compile-fail examples below lock that boundary in place.
///
/// ```compile_fail
/// use mai_package_manager::apk_installer::ApkInstaller;
///
/// # async fn try_bypass(installer: ApkInstaller) {
/// installer
///     .install_apk(std::path::Path::new("/tmp/app.apk"))
///     .await;
/// # }
/// ```
///
/// ```compile_fail
/// use mai_package_manager::apk_installer::ApkInstaller;
///
/// # async fn try_bypass(installer: ApkInstaller) {
/// installer
///     .update_package(std::path::Path::new("/tmp/app.apk"))
///     .await;
/// # }
/// ```
///
/// ```compile_fail
/// use mai_package_manager::apk_installer::ApkInstaller;
///
/// # async fn try_bypass_uninstall(installer: ApkInstaller) {
/// installer.remove_package("com.example.app").await;
/// # }
/// ```
pub struct ApkInstaller {
    // Retained for the container staging/cache paths that are not implemented
    // yet. They are intentionally unread rather than silently dropped from the
    // constructor API.
    #[allow(dead_code)]
    cache_dir: PathBuf,
    #[allow(dead_code)]
    install_dir: PathBuf,
    #[allow(dead_code)]
    temp_dir: PathBuf,
    container_name: Option<String>,
}

impl ApkInstaller {
    /// Create a new APK installer.
    pub fn new(cache_dir: PathBuf, install_dir: PathBuf, temp_dir: PathBuf) -> Self {
        Self {
            cache_dir,
            install_dir,
            temp_dir,
            container_name: None,
        }
    }

    /// Set the LXC/Waydroid container name (required for `pm install`/`pm uninstall`).
    pub fn with_container_name(mut self, name: impl Into<String>) -> Self {
        self.container_name = Some(name.into());
        self
    }

    /// Returns `true` if a container name is configured.
    pub fn has_container(&self) -> bool {
        self.container_name.is_some()
    }

    /// Borrow the configured container name or fail closed.
    ///
    /// Every install path checks this before reading the APK so a
    /// misconfigured installer reports `PermissionDenied` rather than
    /// surfacing an unrelated filesystem error first.
    fn require_container(&self) -> PackageManagerResult<&str> {
        self.container_name.as_deref().ok_or_else(|| {
            PackageManagerError::PermissionDenied(
                "no container configured for APK installation".to_string(),
            )
        })
    }

    /// Install an APK file into the Android container.
    ///
    /// Validates the APK using `mark-apk-inspector`, copies it into the
    /// container, and invokes `pm install` via `lxc-attach`. Returns the
    /// installed [`PackageInfo`] with metadata extracted from the APK.
    #[allow(dead_code)]
    pub(crate) async fn install_apk(&self, apk_path: &Path) -> PackageManagerResult<PackageInfo> {
        self.install_apk_after_permission_review(apk_path, &[])
            .await
    }

    /// Install an APK file into the Android container, optionally pinning the
    /// Android Package Manager ABI (`pm install -r --abi <abi>`).
    #[allow(dead_code)]
    pub(crate) async fn install_apk_with_abi(
        &self,
        apk_path: &Path,
        preferred_abi: Option<&str>,
        approved_permissions: &[String],
    ) -> PackageManagerResult<PackageInfo> {
        self.require_container()?;
        let apk_data = read_apk_file(apk_path).await?;
        self.install_apk_data_with_abi(apk_path, apk_data, approved_permissions, preferred_abi)
            .await
    }

    /// Install only after the caller has reviewed and explicitly approved the
    /// manifest's complete requested-permission set. This API records approval
    /// intent; it does not grant Android runtime permissions.
    #[allow(dead_code)]
    pub(crate) async fn install_apk_after_permission_review(
        &self,
        apk_path: &Path,
        approved_permissions: &[String],
    ) -> PackageManagerResult<PackageInfo> {
        self.require_container()?;
        let apk_data = read_apk_file(apk_path).await?;
        self.install_apk_data(apk_path, apk_data, approved_permissions)
            .await
    }

    /// Install an APK after verifying that the file still has the SHA-256
    /// digest that was inspected by the caller.
    ///
    /// This closes the inspection-to-installation window: the installer reads
    /// the file once, verifies the digest against the inspected value, and
    /// installs exactly those bytes.
    pub(crate) async fn install_apk_after_permission_review_checked(
        &self,
        apk_path: &Path,
        approved_permissions: &[String],
        expected_sha256: &str,
    ) -> PackageManagerResult<PackageInfo> {
        self.require_container()?;
        let apk_data = read_apk_file(apk_path).await?;
        let actual = format!("{:x}", Sha256::digest(&apk_data));
        if !actual.eq_ignore_ascii_case(expected_sha256) {
            return Err(PackageManagerError::ChecksumMismatch {
                package: apk_path.display().to_string(),
                expected: expected_sha256.to_owned(),
                actual,
            });
        }
        self.install_apk_data(apk_path, apk_data, approved_permissions)
            .await
    }

    async fn install_apk_data(
        &self,
        apk_path: &Path,
        apk_data: Vec<u8>,
        approved_permissions: &[String],
    ) -> PackageManagerResult<PackageInfo> {
        self.install_apk_data_with_abi(apk_path, apk_data, approved_permissions, None)
            .await
    }

    async fn install_apk_data_with_abi(
        &self,
        apk_path: &Path,
        apk_data: Vec<u8>,
        approved_permissions: &[String],
        preferred_abi: Option<&str>,
    ) -> PackageManagerResult<PackageInfo> {
        // Check container availability before touching the filesystem.
        let container_name = self.require_container()?;

        // Validate APK using the library (no external CLI dependency).
        let apk_info = mark_apk_inspector::apk::inspect_apk(&apk_data)
            .map_err(|e| PackageManagerError::InvalidPackage(e.to_string()))?;

        if !permission_review_matches(&apk_info.requested_permissions, approved_permissions) {
            return Err(PackageManagerError::PermissionDenied(
                "APK requested permissions require an explicit complete permission review"
                    .to_string(),
            ));
        }
        if let Some(min_sdk) = apk_info.min_sdk_version {
            let sdk_output = tokio::time::timeout(
                Duration::from_secs(10),
                self.run_in_container(container_name, &["getprop", "ro.build.version.sdk"]),
            )
            .await
            .map_err(|_| {
                PackageManagerError::InstallationFailed(
                    "timed out querying Android runtime SDK level".to_string(),
                )
            })?
            .map_err(|error| {
                PackageManagerError::InstallationFailed(format!(
                    "could not query Android runtime SDK level: {error}"
                ))
            })?;
            if !sdk_output.status.success() {
                return Err(PackageManagerError::InstallationFailed(format!(
                    "Android runtime SDK query failed: {}",
                    String::from_utf8_lossy(&sdk_output.stderr)
                )));
            }
            let runtime_sdk = parse_runtime_sdk(&sdk_output.stdout).ok_or_else(|| {
                PackageManagerError::InstallationFailed(
                    "Android runtime returned an unknown SDK level".to_string(),
                )
            })?;
            if min_sdk > runtime_sdk {
                return Err(PackageManagerError::InvalidPackage(format!(
                    "APK requires Android API {min_sdk}, but runtime supports API {runtime_sdk}"
                )));
            }
        }
        if !apk_info.supported_abis.is_empty() || preferred_abi.is_some() {
            let abi_output = tokio::time::timeout(
                Duration::from_secs(10),
                self.run_in_container(container_name, &["getprop", "ro.product.cpu.abilist"]),
            )
            .await
            .map_err(|_| {
                PackageManagerError::UnsupportedArchitecture(
                    "timed out querying Android runtime ABIs".to_string(),
                )
            })?
            .map_err(|e| {
                PackageManagerError::UnsupportedArchitecture(format!(
                    "could not query Android runtime ABIs: {e}"
                ))
            })?;
            if !abi_output.status.success() {
                return Err(PackageManagerError::UnsupportedArchitecture(format!(
                    "Android runtime ABI query failed: {}",
                    String::from_utf8_lossy(&abi_output.stderr)
                )));
            }
            let runtime_abis = parse_runtime_abis(&abi_output.stdout);
            if runtime_abis.is_empty() {
                return Err(PackageManagerError::UnsupportedArchitecture(
                    "Android runtime reported no supported ABIs".to_string(),
                ));
            }
            if let Some(abi) = preferred_abi {
                validate_abi_override(abi, &apk_info.supported_abis, &runtime_abis)?;
            } else if !apk_info
                .supported_abis
                .iter()
                .any(|abi| runtime_abis.iter().any(|supported| supported == abi))
            {
                return Err(PackageManagerError::UnsupportedArchitecture(format!(
                    "APK native ABIs {:?} do not match Android runtime ABIs {:?}",
                    apk_info.supported_abis, runtime_abis
                )));
            }
        }

        let package_name = apk_info.package_name.clone();

        // Copy APK into the container's /tmp directory.
        let container_tmp_path = format!("/tmp/mai-install-{}.apk", uuid::Uuid::new_v4().simple());
        self.copy_bytes_to_container(container_name, &apk_data, &container_tmp_path)
            .await?;
        let mut staged_path = RemoteStagedPathGuard::new(container_name, &container_tmp_path);
        let expected_digest = format!("{:x}", Sha256::digest(&apk_data));
        let digest_output = match self
            .run_in_container(container_name, &["sha256sum", "--", &container_tmp_path])
            .await
        {
            Ok(output) if output.status.success() => output,
            Ok(output) => {
                return Err(PackageManagerError::InstallationFailed(format!(
                    "could not verify staged APK copy: {}",
                    String::from_utf8_lossy(&output.stderr)
                )));
            }
            Err(error) => {
                return Err(PackageManagerError::InstallationFailed(format!(
                    "could not verify staged APK copy: {error}"
                )));
            }
        };
        let actual_digest = String::from_utf8_lossy(&digest_output.stdout)
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned();
        if !actual_digest.eq_ignore_ascii_case(&expected_digest) {
            return Err(PackageManagerError::InstallationFailed(
                "staged APK SHA-256 does not match input".to_string(),
            ));
        }

        // Run `pm install` inside the container.
        let install_output = match if let Some(abi) = preferred_abi {
            self.run_in_container(
                container_name,
                &["pm", "install", "-r", "--abi", abi, &container_tmp_path],
            )
            .await
        } else {
            self.run_in_container(
                container_name,
                &["pm", "install", "-r", &container_tmp_path],
            )
            .await
        } {
            Ok(output) => output,
            Err(error) => {
                return Err(PackageManagerError::InstallationFailed(error.to_string()));
            }
        };

        if !install_output.status.success() {
            let stderr = String::from_utf8_lossy(&install_output.stderr);
            return Err(PackageManagerError::InstallationFailed(format!(
                "pm install failed: {stderr}"
            )));
        }

        // Clean up the temporary APK in the container.
        let cleanup = self
            .run_in_container(container_name, &["rm", "-f", "--", &container_tmp_path])
            .await;
        if cleanup.as_ref().is_err() || cleanup.as_ref().is_ok_and(|out| !out.status.success()) {
            warn!(
                "failed to remove staged APK {container_tmp_path} from container {container_name}"
            );
        } else {
            staged_path.disarm();
        }

        // Query the installed package name via `pm list packages`.
        let list_output = self
            .run_in_container(container_name, &["pm", "list", "packages"])
            .await
            .map_err(|e| PackageManagerError::InstallationFailed(e.to_string()))?;

        if let Err(error) = package_query_result(
            list_output.status.success(),
            &list_output.stdout,
            &list_output.stderr,
            &package_name,
        ) {
            return Err(PackageManagerError::InstallationFailed(format!(
                "Package Manager install returned success, but package verification failed: {error}"
            )));
        }

        let info = PackageInfo {
            id: package_name.clone(),
            name: apk_info
                .application_label
                .clone()
                .unwrap_or_else(|| package_name.clone()),
            version: apk_info.version_name.clone().unwrap_or_default(),
            version_code: apk_info.version_code.and_then(|v| i32::try_from(v).ok()),
            description: "Installed from APK".to_string(),
            summary: "Installed from APK file via pm install".to_string(),
            icon_url: None,
            developer: "Unknown".to_string(),
            developer_url: None,
            license: "Unknown".to_string(),
            size_bytes: apk_data.len() as u64,
            installed_size: 0,
            update_available: false,
            latest_version: None,
            architecture: architecture_for_apk_info(&apk_info),
            min_sdk_version: apk_info.min_sdk_version.and_then(|v| i32::try_from(v).ok()),
            target_sdk_version: apk_info
                .target_sdk_version
                .and_then(|v| i32::try_from(v).ok()),
            permissions: None,
            android_metadata: Some(super::AndroidPackageMetadata {
                application_label: apk_info.application_label.clone(),
                version_name: apk_info.version_name.clone(),
                version_code: apk_info.version_code,
                min_sdk_version: apk_info.min_sdk_version,
                target_sdk_version: apk_info.target_sdk_version,
                requested_permissions: apk_info.requested_permissions.clone(),
            }),
            features: vec![],
            screenshots: vec![],
            rating: None,
            review_count: 0,
            installed: true,
            source: PackageSource::Local,
            installed_date: Some(SystemTime::now()),
            update_date: None,
            signature: None,
            signatures: vec![],
            installed_path: None,
            apk_path: Some(apk_path.to_path_buf()),
        };

        info!(
            "Installed APK {} as package {}",
            apk_path.display(),
            info.id
        );
        Ok(info)
    }

    /// Remove an installed package from the Android container.
    ///
    /// Crate-private: external callers must go through
    /// [`crate::transaction::PackageTransactionManager::uninstall`], which
    /// journals the operation, mints an [`crate::TransactionAuthorization`]
    /// bound to this package and reconciles the Registry afterwards.
    pub(crate) async fn remove_package(&self, package_id: &str) -> PackageManagerResult<()> {
        let container_name = self.container_name.as_deref().ok_or_else(|| {
            PackageManagerError::PermissionDenied(
                "no container configured for APK removal".to_string(),
            )
        })?;

        // Run `pm uninstall` inside the container.
        let output = self
            .run_in_container(container_name, &["pm", "uninstall", package_id])
            .await
            .map_err(|e| PackageManagerError::RemovalFailed(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(PackageManagerError::RemovalFailed(format!(
                "pm uninstall failed: {stderr}"
            )));
        }

        let installed = self
            .list_installed_packages()
            .await
            .map_err(|e| PackageManagerError::RemovalFailed(e.to_string()))?;
        if installed.iter().any(|name| name == package_id) {
            return Err(PackageManagerError::RemovalFailed(format!(
                "Package Manager still reports {package_id} installed after uninstall"
            )));
        }

        info!("Removed package {package_id} from container {container_name}");
        Ok(())
    }

    /// List installed packages in the Android container.
    pub async fn list_installed_packages(&self) -> PackageManagerResult<Vec<String>> {
        let container_name = self.container_name.as_deref().ok_or_else(|| {
            PackageManagerError::PermissionDenied(
                "no container configured for package listing".to_string(),
            )
        })?;

        let output = self
            .run_in_container(container_name, &["pm", "list", "packages"])
            .await
            .map_err(|e| PackageManagerError::InstallationFailed(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(PackageManagerError::InstallationFailed(format!(
                "pm list packages failed: {stderr}"
            )));
        }

        Ok(parse_package_list(&output.stdout))
    }

    /// Return whether the Android package manager currently reports the exact
    /// package as installed.
    pub async fn is_package_installed(&self, package_id: &str) -> PackageManagerResult<bool> {
        let container_name = self.container_name.as_deref().ok_or_else(|| {
            PackageManagerError::PermissionDenied(
                "no container configured for package query".to_string(),
            )
        })?;

        let output = self
            .run_in_container(container_name, &["pm", "list", "packages", package_id])
            .await
            .map_err(|e| PackageManagerError::InstallationFailed(e.to_string()))?;

        if !output.status.success() {
            return Err(PackageManagerError::InstallationFailed(format!(
                "pm list packages failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }

        Ok(parse_package_list(&output.stdout)
            .iter()
            .any(|name| name == package_id))
    }

    /// Query the installed `versionCode` reported by `dumpsys package`.
    ///
    /// Returns `Ok(None)` when the output contains no parsable `versionCode`.
    /// The value is reported as-is; it is never inferred from other metadata.
    pub async fn installed_version_code(
        &self,
        package_id: &str,
    ) -> PackageManagerResult<Option<i64>> {
        let container_name = self.container_name.as_deref().ok_or_else(|| {
            PackageManagerError::PermissionDenied(
                "no container configured for package query".to_string(),
            )
        })?;

        let output = self
            .run_in_container(container_name, &["dumpsys", "package", package_id])
            .await
            .map_err(|e| PackageManagerError::InstallationFailed(e.to_string()))?;

        if !output.status.success() {
            return Err(PackageManagerError::InstallationFailed(format!(
                "dumpsys package failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }

        Ok(parse_installed_version_code(&output.stdout))
    }

    /// Update an installed package (reinstall with new APK).
    #[allow(dead_code)]
    pub(crate) async fn update_package(
        &self,
        apk_path: &Path,
    ) -> PackageManagerResult<PackageInfo> {
        // `pm install -r` handles replacement; delegate to install_apk.
        self.install_apk(apk_path).await
    }

    /// Update an APK after the caller has reviewed its requested permissions.
    #[allow(dead_code)]
    pub(crate) async fn update_package_after_permission_review(
        &self,
        apk_path: &Path,
        approved_permissions: &[String],
    ) -> PackageManagerResult<PackageInfo> {
        self.install_apk_after_permission_review(apk_path, approved_permissions)
            .await
    }

    /// Validate an APK file without installing it.
    ///
    /// Performs all the same validation as `install_apk` but does not
    /// require a container or attempt installation. Returns detailed
    /// metadata about the APK including ABI support, package name,
    /// and whether ARM translation is needed.
    pub async fn validate_apk(&self, apk_path: &Path) -> PackageManagerResult<ApkValidationResult> {
        // Read APK data
        let apk_data = read_apk_file(apk_path).await?;

        // Validate APK using the library
        let apk_info = mark_apk_inspector::apk::inspect_apk(&apk_data)
            .map_err(|e| PackageManagerError::InvalidPackage(e.to_string()))?;

        // Extract package name
        let package_name = apk_info.package_name.clone();

        // Check if package is already installed (requires container)
        let already_installed = if self.has_container() {
            if let Some(container_name) = &self.container_name {
                match self
                    .run_in_container(container_name, &["pm", "list", "packages", &package_name])
                    .await
                {
                    Ok(output) => {
                        if !output.status.success() {
                            return Err(PackageManagerError::InstallationFailed(format!(
                                "package query failed: {}",
                                String::from_utf8_lossy(&output.stderr)
                            )));
                        }
                        parse_package_list(&output.stdout)
                            .iter()
                            .any(|name| name == &package_name)
                    }
                    Err(error) => {
                        return Err(PackageManagerError::InstallationFailed(error.to_string()));
                    }
                }
            } else {
                false
            }
        } else {
            false
        };

        Ok(ApkValidationResult {
            valid: apk_info.valid_apk,
            package_name,
            android_metadata: Some(super::AndroidPackageMetadata {
                application_label: apk_info.application_label,
                version_name: apk_info.version_name,
                version_code: apk_info.version_code,
                min_sdk_version: apk_info.min_sdk_version,
                target_sdk_version: apk_info.target_sdk_version,
                requested_permissions: apk_info.requested_permissions,
            }),
            supported_abis: apk_info.supported_abis,
            has_native_x86_64: apk_info.has_native_x86_64,
            has_native_arm64: apk_info.has_native_arm64,
            needs_arm_translation: apk_info.needs_arm_translation,
            translation_method: apk_info.translation_method,
            file_count: apk_info.files_count,
            file_size: apk_data.len() as u64,
            already_installed,
            validation_errors: Vec::new(),
        })
    }

    // -----------------------------------------------------------------------
    // Internal helpers
    // -----------------------------------------------------------------------

    /// Copy APK bytes into a collision-safe path via a fixed shell command.
    /// The path is generated internally and contains only safe ASCII characters.
    async fn copy_bytes_to_container(
        &self,
        container_name: &str,
        bytes: &[u8],
        container_path: &str,
    ) -> PackageManagerResult<()> {
        let mut cmd = tokio::process::Command::new("lxc-attach");
        cmd.kill_on_drop(true);
        cmd.arg("-n").arg(container_name).arg("--");
        cmd.arg("sh")
            .arg("-c")
            .arg("cat > \"$1\"")
            .arg("sh")
            .arg(container_path);
        cmd.stdin(std::process::Stdio::piped());

        let child = cmd.spawn().map_err(PackageManagerError::IoError)?;
        let mut writer = StagingChildGuard::new(child, container_name, container_path);

        let mut stdin = writer
            .child_mut()
            .and_then(|child| child.stdin.take())
            .ok_or_else(|| {
                PackageManagerError::IoError(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "failed to open lxc-attach stdin",
                ))
            })?;

        write_staged_input(&mut stdin, bytes, Duration::from_secs(120))
            .await
            .map_err(PackageManagerError::IoError)?;
        drop(stdin);

        let child = writer.child_mut().ok_or_else(|| {
            PackageManagerError::IoError(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "staging writer exited before completion",
            ))
        })?;
        let status = tokio::time::timeout(Duration::from_secs(120), child.wait())
            .await
            .map_err(|_| {
                PackageManagerError::IoError(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "timed out waiting for staged APK copy",
                ))
            })?
            .map_err(PackageManagerError::IoError)?;

        if !status.success() {
            return Err(PackageManagerError::IoError(std::io::Error::other(
                format!("lxc-attach cat > {container_path} failed with status: {status}"),
            )));
        }

        writer.disarm();
        Ok(())
    }

    /// Run a command inside the container via `lxc-attach`.
    async fn run_in_container(
        &self,
        container_name: &str,
        args: &[&str],
    ) -> Result<ContainerOutput, std::io::Error> {
        let mut cmd = tokio::process::Command::new("lxc-attach");
        cmd.kill_on_drop(true);
        cmd.arg("-n").arg(container_name).arg("--");
        for arg in args {
            cmd.arg(arg);
        }
        let output = tokio::time::timeout(Duration::from_secs(120), cmd.output())
            .await
            .map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "timed out running Android package command",
                )
            })??;
        Ok(ContainerOutput {
            status: output.status,
            stdout: output.stdout,
            stderr: output.stderr,
        })
    }
}

/// Owns an in-progress remote staging writer. If the future is cancelled or
/// exits with an error, it kills/reaps the writer before asynchronously
/// removing the partial destination, so cleanup cannot race an active writer.
struct StagingChildGuard {
    child: Option<tokio::process::Child>,
    container_name: String,
    container_path: String,
    cleanup_on_drop: bool,
}

/// Removes a completed staging path if installation is cancelled before the
/// normal cleanup point. The writer has exited before this guard is created.
struct RemoteStagedPathGuard {
    container_name: String,
    container_path: String,
    armed: bool,
}

impl RemoteStagedPathGuard {
    fn new(container_name: &str, container_path: &str) -> Self {
        Self {
            container_name: container_name.to_owned(),
            container_path: container_path.to_owned(),
            armed: true,
        }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for RemoteStagedPathGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let container_name = self.container_name.clone();
        let container_path = self.container_path.clone();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let mut cleanup = tokio::process::Command::new("lxc-attach");
                cleanup.kill_on_drop(true);
                cleanup
                    .arg("-n")
                    .arg(container_name)
                    .arg("--")
                    .arg("rm")
                    .arg("-f")
                    .arg("--")
                    .arg(container_path);
                let _ = tokio::time::timeout(Duration::from_secs(20), cleanup.output()).await;
            });
        }
    }
}

impl StagingChildGuard {
    fn new(child: tokio::process::Child, container_name: &str, container_path: &str) -> Self {
        Self {
            child: Some(child),
            container_name: container_name.to_owned(),
            container_path: container_path.to_owned(),
            cleanup_on_drop: true,
        }
    }

    fn child_mut(&mut self) -> Option<&mut tokio::process::Child> {
        self.child.as_mut()
    }

    fn disarm(&mut self) {
        self.cleanup_on_drop = false;
        self.child.take();
    }
}

impl Drop for StagingChildGuard {
    fn drop(&mut self) {
        if !self.cleanup_on_drop {
            return;
        }
        let Some(mut child) = self.child.take() else {
            return;
        };
        let container_name = self.container_name.clone();
        let container_path = self.container_path.clone();
        let _ = child.start_kill();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                if !matches!(
                    tokio::time::timeout(Duration::from_secs(10), child.wait()).await,
                    Ok(Ok(_))
                ) {
                    // Do not remove the path while the writer may still own it.
                    return;
                }
                let mut cleanup = tokio::process::Command::new("lxc-attach");
                cleanup.kill_on_drop(true);
                cleanup
                    .arg("-n")
                    .arg(container_name)
                    .arg("--")
                    .arg("rm")
                    .arg("-f")
                    .arg("--")
                    .arg(container_path);
                let _ = tokio::time::timeout(Duration::from_secs(20), cleanup.output()).await;
            });
        }
    }
}

/// Result of a container command execution.
#[derive(Debug)]
struct ContainerOutput {
    status: std::process::ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

async fn write_staged_input<W>(
    stdin: &mut W,
    bytes: &[u8],
    timeout: Duration,
) -> std::io::Result<()>
where
    W: tokio::io::AsyncWrite + Unpin,
{
    tokio::time::timeout(timeout, async {
        stdin.write_all(bytes).await?;
        stdin.shutdown().await
    })
    .await
    .map_err(|_| {
        std::io::Error::new(std::io::ErrorKind::TimedOut, "timed out writing staged APK")
    })?
}

fn parse_package_list(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter_map(|line| {
            let value = line.trim().strip_prefix("package:")?.trim();
            (!value.is_empty()).then(|| value.to_owned())
        })
        .collect()
}

pub(crate) fn validate_apk_input_path(path: &Path) -> PackageManagerResult<()> {
    if path.as_os_str().is_empty() {
        return Err(PackageManagerError::InvalidPackage(
            "APK path must not be empty".to_string(),
        ));
    }
    let display = path.to_string_lossy();
    if display
        .bytes()
        .any(|byte| byte == 0 || byte < 0x20 || byte == 0x7f)
    {
        return Err(PackageManagerError::InvalidPackage(
            "APK path contains invalid control characters".to_string(),
        ));
    }
    if path
        .components()
        .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err(PackageManagerError::InvalidPackage(
            "APK path must not contain parent directory traversal ('..')".to_string(),
        ));
    }
    Ok(())
}

pub(crate) async fn read_apk_file(path: &Path) -> PackageManagerResult<Vec<u8>> {
    validate_apk_input_path(path)?;
    let link_meta = tokio::fs::symlink_metadata(path)
        .await
        .map_err(PackageManagerError::IoError)?;
    if link_meta.file_type().is_symlink() {
        return Err(PackageManagerError::InvalidPackage(format!(
            "refusing to read symlinked APK path: {}",
            path.display()
        )));
    }
    if !link_meta.is_file() {
        return Err(PackageManagerError::InvalidPackage(format!(
            "APK path is not a regular file: {}",
            path.display()
        )));
    }
    if link_meta.len() > mark_apk_inspector::apk::MAX_APK_BYTES as u64 {
        return Err(PackageManagerError::InvalidPackage(
            "APK exceeds the 512 MiB input limit".to_string(),
        ));
    }
    let mut options = tokio::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let file = options.open(path).await.map_err(|error| {
        #[cfg(unix)]
        if error.raw_os_error() == Some(libc::ELOOP) {
            return PackageManagerError::InvalidPackage(format!(
                "refusing to read symlinked APK path: {}",
                path.display()
            ));
        }
        PackageManagerError::IoError(error)
    })?;
    let opened_meta = file
        .metadata()
        .await
        .map_err(PackageManagerError::IoError)?;
    if !opened_meta.is_file() {
        return Err(PackageManagerError::InvalidPackage(format!(
            "APK path is not a regular file: {}",
            path.display()
        )));
    }
    if opened_meta.len() > mark_apk_inspector::apk::MAX_APK_BYTES as u64 {
        return Err(PackageManagerError::InvalidPackage(
            "APK exceeds the 512 MiB input limit".to_string(),
        ));
    }
    let mut bounded = file.take(mark_apk_inspector::apk::MAX_APK_BYTES as u64 + 1);
    let mut bytes = Vec::with_capacity(opened_meta.len() as usize);
    bounded
        .read_to_end(&mut bytes)
        .await
        .map_err(PackageManagerError::IoError)?;
    if bytes.len() > mark_apk_inspector::apk::MAX_APK_BYTES {
        return Err(PackageManagerError::InvalidPackage(
            "APK exceeds the 512 MiB input limit".to_string(),
        ));
    }
    Ok(bytes)
}

fn package_query_result(
    success: bool,
    stdout: &[u8],
    stderr: &[u8],
    package: &str,
) -> Result<(), String> {
    if !success {
        return Err(format!(
            "query command failed: {}",
            String::from_utf8_lossy(stderr)
        ));
    }
    if parse_package_list(stdout)
        .iter()
        .any(|name| name == package)
    {
        Ok(())
    } else {
        Err(format!(
            "Package Manager did not confirm installed package {package}"
        ))
    }
}

pub(crate) fn permission_review_matches(requested: &[String], approved: &[String]) -> bool {
    let mut requested = requested.to_vec();
    let mut approved = approved.to_vec();
    requested.sort();
    requested.dedup();
    approved.sort();
    approved.dedup();
    requested == approved
}

pub(crate) fn parse_runtime_abis(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .trim()
        .split(',')
        .map(str::trim)
        .filter(|abi| !abi.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(crate) fn is_known_android_abi(abi: &str) -> bool {
    matches!(
        abi,
        "x86_64" | "x86" | "arm64-v8a" | "armeabi-v7a" | "armeabi"
    )
}

pub(crate) fn validate_abi_override(
    abi: &str,
    apk_abis: &[String],
    runtime_abis: &[String],
) -> PackageManagerResult<()> {
    if !is_known_android_abi(abi) {
        return Err(PackageManagerError::UnsupportedArchitecture(format!(
            "unsupported or invalid Android ABI override '{abi}'"
        )));
    }
    if !apk_abis.is_empty() && !apk_abis.iter().any(|a| a == abi) {
        return Err(PackageManagerError::UnsupportedArchitecture(format!(
            "requested ABI '{abi}' is not provided by the APK ({apk_abis:?})"
        )));
    }
    if !runtime_abis.iter().any(|a| a == abi) {
        return Err(PackageManagerError::UnsupportedArchitecture(format!(
            "requested ABI '{abi}' is not supported by the Android runtime ({runtime_abis:?})"
        )));
    }
    Ok(())
}

pub(crate) fn architecture_for_apk_info(info: &mark_apk_inspector::apk::ApkInfo) -> Architecture {
    match (
        info.has_native_x86_64,
        info.has_native_x86,
        info.has_native_arm64,
        info.has_native_arm32,
    ) {
        (true, false, false, false) => Architecture::X86_64,
        (false, true, false, false) => Architecture::X86,
        (false, false, true, false) => Architecture::Arm64,
        (false, false, false, true) => Architecture::ArmV7,
        _ => Architecture::Universal,
    }
}

pub(crate) fn parse_runtime_sdk(bytes: &[u8]) -> Option<u32> {
    let sdk = std::str::from_utf8(bytes)
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()?;
    (sdk > 0).then_some(sdk)
}

/// Extract `versionCode=` from `dumpsys package` output.
///
/// Returns `None` when the field is absent or unparsable; callers must treat
/// that as unknown rather than substituting a default.
fn parse_installed_version_code(bytes: &[u8]) -> Option<i64> {
    String::from_utf8_lossy(bytes)
        .split_whitespace()
        .find_map(|token| token.strip_prefix("versionCode="))
        .and_then(|value| value.parse::<i64>().ok())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn push_u16(out: &mut Vec<u8>, value: u16) {
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn push_u32(out: &mut Vec<u8>, value: u32) {
        out.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn build_apk_bytes(entries: &[&str]) -> Vec<u8> {
        fn crc32(bytes: &[u8]) -> u32 {
            let mut crc = !0u32;
            for byte in bytes {
                crc ^= *byte as u32;
                for _ in 0..8 {
                    crc = (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1));
                }
            }
            !crc
        }
        let strings = ["manifest", "package", "com.test.app"];
        let mut string_data = Vec::new();
        let mut indexes = Vec::new();
        for text in strings {
            indexes.push(string_data.len() as u32);
            string_data.push(text.len() as u8);
            string_data.push(text.len() as u8);
            string_data.extend_from_slice(text.as_bytes());
            string_data.push(0);
        }
        while string_data.len() % 4 != 0 {
            string_data.push(0);
        }
        let mut pool = Vec::new();
        push_u16(&mut pool, 1);
        push_u16(&mut pool, 28);
        push_u32(
            &mut pool,
            (28 + indexes.len() * 4 + string_data.len()) as u32,
        );
        push_u32(&mut pool, indexes.len() as u32);
        push_u32(&mut pool, 0);
        push_u32(&mut pool, 0x100);
        push_u32(&mut pool, (28 + indexes.len() * 4) as u32);
        push_u32(&mut pool, 0);
        for index in indexes {
            push_u32(&mut pool, index);
        }
        pool.extend_from_slice(&string_data);
        let mut start = Vec::new();
        push_u16(&mut start, 0x0102);
        push_u16(&mut start, 16);
        push_u32(&mut start, 56);
        push_u32(&mut start, 1);
        push_u32(&mut start, u32::MAX);
        push_u32(&mut start, u32::MAX);
        push_u32(&mut start, 0);
        push_u16(&mut start, 20);
        push_u16(&mut start, 20);
        push_u16(&mut start, 1);
        push_u16(&mut start, 0);
        push_u16(&mut start, 0);
        push_u16(&mut start, 0);
        push_u32(&mut start, u32::MAX);
        push_u32(&mut start, 1);
        push_u32(&mut start, 2);
        push_u16(&mut start, 8);
        start.push(0);
        start.push(3);
        push_u32(&mut start, 2);
        let mut end = Vec::new();
        push_u16(&mut end, 0x0103);
        push_u16(&mut end, 16);
        push_u32(&mut end, 24);
        push_u32(&mut end, 1);
        push_u32(&mut end, u32::MAX);
        push_u32(&mut end, u32::MAX);
        push_u32(&mut end, 0);
        let total = 8 + pool.len() + start.len() + end.len();
        let mut manifest = Vec::new();
        push_u16(&mut manifest, 3);
        push_u16(&mut manifest, 8);
        push_u32(&mut manifest, total as u32);
        manifest.extend_from_slice(&pool);
        manifest.extend_from_slice(&start);
        manifest.extend_from_slice(&end);

        let mut names = entries.to_vec();
        if !names.contains(&"AndroidManifest.xml") {
            names.push("AndroidManifest.xml");
        }
        let mut out = Vec::new();
        let mut records = Vec::new();
        for name in names {
            let name_bytes = name.as_bytes();
            let data = if name == "AndroidManifest.xml" {
                manifest.clone()
            } else {
                Vec::new()
            };
            let local_offset = out.len() as u32;
            push_u32(&mut out, 0x04034B50);
            push_u16(&mut out, 20);
            push_u16(&mut out, 0);
            push_u16(&mut out, 0);
            push_u16(&mut out, 0);
            push_u16(&mut out, 0);
            push_u32(&mut out, crc32(&data));
            push_u32(&mut out, data.len() as u32);
            push_u32(&mut out, data.len() as u32);
            push_u16(&mut out, name_bytes.len() as u16);
            push_u16(&mut out, 0);
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(&data);
            records.push((name_bytes.to_vec(), data, local_offset));
        }
        let cd_offset = out.len() as u32;
        for (name, data, local_offset) in &records {
            push_u32(&mut out, 0x02014B50);
            push_u16(&mut out, 20);
            push_u16(&mut out, 20);
            push_u16(&mut out, 0);
            push_u16(&mut out, 0);
            push_u16(&mut out, 0);
            push_u16(&mut out, 0);
            push_u32(&mut out, crc32(data));
            push_u32(&mut out, data.len() as u32);
            push_u32(&mut out, data.len() as u32);
            push_u16(&mut out, name.len() as u16);
            push_u16(&mut out, 0);
            push_u16(&mut out, 0);
            push_u16(&mut out, 0);
            push_u16(&mut out, 0);
            push_u32(&mut out, 0);
            push_u32(&mut out, *local_offset);
            out.extend_from_slice(name);
        }
        let cd_size = out.len() as u32 - cd_offset;
        push_u32(&mut out, 0x06054B50);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, records.len() as u16);
        push_u16(&mut out, records.len() as u16);
        push_u32(&mut out, cd_size);
        push_u32(&mut out, cd_offset);
        push_u16(&mut out, 0);
        out
    }

    #[test]
    fn test_inspect_arm64_apk_needs_translation() {
        let data = build_apk_bytes(&["lib/arm64-v8a/libtest.so", "AndroidManifest.xml"]);
        let info = mark_apk_inspector::apk::inspect_apk(&data).expect("valid synthetic APK");
        assert!(info.valid_apk);
        assert_eq!(info.files_count, 2);
        assert_eq!(info.supported_abis, vec!["arm64-v8a".to_string()]);
        assert!(info.has_native_arm64);
        assert!(!info.has_native_x86_64);
        assert!(info.needs_arm_translation);
    }

    #[test]
    fn test_inspect_x86_64_apk_no_translation() {
        let data = build_apk_bytes(&["lib/x86_64/libtest.so"]);
        let info = mark_apk_inspector::apk::inspect_apk(&data).expect("valid synthetic APK");
        assert!(info.valid_apk);
        assert!(info.has_native_x86_64);
        assert!(!info.needs_arm_translation);
    }

    #[test]
    fn test_inspect_invalid_apk() {
        let result = mark_apk_inspector::apk::inspect_apk(&[]);
        assert!(result.is_err());
    }

    #[test]
    fn package_list_matching_is_exact() {
        let listed = parse_package_list(b"package:com.example\npackage:com.example.extra\n");
        assert!(listed.iter().any(|name| name == "com.example"));
        assert!(!listed.iter().any(|name| name == "com.ex"));
    }

    #[test]
    fn package_query_requires_success_and_exact_identity() {
        assert!(package_query_result(true, b"package:com.example\n", b"", "com.example").is_ok());
        assert!(
            package_query_result(true, b"package:com.example.extra\n", b"", "com.example").is_err()
        );
        assert!(
            package_query_result(
                false,
                b"package:com.example\n",
                b"permission denied",
                "com.example"
            )
            .is_err()
        );
    }

    #[test]
    fn permission_review_requires_complete_requested_set() {
        let requested = vec!["android.permission.CAMERA".to_string()];
        assert!(permission_review_matches(&requested, &requested));
        assert!(!permission_review_matches(&requested, &[]));
        assert!(!permission_review_matches(
            &requested,
            &["android.permission.LOCATION".into()]
        ));
    }

    #[test]
    fn runtime_abi_property_is_parsed_as_exact_values() {
        assert_eq!(
            parse_runtime_abis(b"x86_64,arm64-v8a\n"),
            vec!["x86_64", "arm64-v8a"]
        );
        assert!(parse_runtime_abis(b"\n").is_empty());
    }

    #[test]
    fn runtime_sdk_property_requires_a_positive_numeric_api_level() {
        assert_eq!(parse_runtime_sdk(b"35\n"), Some(35));
        assert_eq!(parse_runtime_sdk(b"0"), None);
        assert_eq!(parse_runtime_sdk(b""), None);
        assert_eq!(parse_runtime_sdk(b"current"), None);
    }

    #[test]
    fn installed_version_code_is_parsed_without_inventing_defaults() {
        assert_eq!(
            parse_installed_version_code(
                b"Packages:\n  Package [com.example] (abc):\n    versionCode=42 minSdk=21 targetSdk=35\n"
            ),
            Some(42)
        );
        assert_eq!(parse_installed_version_code(b"no version field here"), None);
        assert_eq!(parse_installed_version_code(b"versionCode=unknown"), None);
        assert_eq!(parse_installed_version_code(b""), None);
    }

    #[tokio::test]
    async fn staged_writer_timeout_is_reported() {
        use std::pin::Pin;
        use std::task::{Context, Poll};

        struct PendingWriter;
        impl tokio::io::AsyncWrite for PendingWriter {
            fn poll_write(
                self: Pin<&mut Self>,
                _cx: &mut Context<'_>,
                _bytes: &[u8],
            ) -> Poll<std::io::Result<usize>> {
                Poll::Pending
            }
            fn poll_flush(
                self: Pin<&mut Self>,
                _cx: &mut Context<'_>,
            ) -> Poll<std::io::Result<()>> {
                Poll::Pending
            }
            fn poll_shutdown(
                self: Pin<&mut Self>,
                _cx: &mut Context<'_>,
            ) -> Poll<std::io::Result<()>> {
                Poll::Pending
            }
        }

        let mut writer = PendingWriter;
        let error = write_staged_input(&mut writer, b"apk", Duration::from_millis(5))
            .await
            .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    }

    #[tokio::test]
    async fn test_install_without_container_is_permission_denied() {
        let installer = ApkInstaller::new(
            std::path::PathBuf::from("/tmp/cache"),
            std::path::PathBuf::from("/tmp/install"),
            std::path::PathBuf::from("/tmp/temp"),
        );
        assert!(!installer.has_container());

        // Create a fake APK file path (doesn't need to exist for the container check to fire first)
        let apk_path = std::path::Path::new("/tmp/fake.apk");
        let result = installer.install_apk(apk_path).await;
        assert!(
            matches!(result, Err(PackageManagerError::PermissionDenied(_))),
            "expected PermissionDenied, got {result:?}"
        );
    }

    #[tokio::test]
    async fn test_remove_without_container_is_permission_denied() {
        let installer = ApkInstaller::new(
            std::path::PathBuf::from("/tmp/cache"),
            std::path::PathBuf::from("/tmp/install"),
            std::path::PathBuf::from("/tmp/temp"),
        );
        let result = installer.remove_package("com.example.app").await;
        assert!(
            matches!(result, Err(PackageManagerError::PermissionDenied(_))),
            "expected PermissionDenied, got {result:?}"
        );
    }

    #[tokio::test]
    async fn test_list_without_container_is_permission_denied() {
        let installer = ApkInstaller::new(
            std::path::PathBuf::from("/tmp/cache"),
            std::path::PathBuf::from("/tmp/install"),
            std::path::PathBuf::from("/tmp/temp"),
        );
        let result = installer.list_installed_packages().await;
        assert!(
            matches!(result, Err(PackageManagerError::PermissionDenied(_))),
            "expected PermissionDenied, got {result:?}"
        );
    }

    #[test]
    fn test_has_container_defaults_to_false() {
        let installer = ApkInstaller::new(
            std::path::PathBuf::from("/tmp/cache"),
            std::path::PathBuf::from("/tmp/install"),
            std::path::PathBuf::from("/tmp/temp"),
        );
        assert!(!installer.has_container());

        let installer = installer.with_container_name("marklinux-android");
        assert!(installer.has_container());
    }

    #[tokio::test]
    async fn test_validate_apk_without_container_works() {
        let installer = ApkInstaller::new(
            std::path::PathBuf::from("/tmp/cache"),
            std::path::PathBuf::from("/tmp/install"),
            std::path::PathBuf::from("/tmp/temp"),
        );

        // Create a fake APK with x86_64 native library
        let data = build_apk_bytes(&["lib/x86_64/libtest.so", "AndroidManifest.xml"]);

        // Write to a temp file
        let temp_dir = tempfile::tempdir().unwrap();
        let apk_path = temp_dir.path().join("test.apk");
        tokio::fs::write(&apk_path, &data).await.unwrap();

        let result = installer.validate_apk(&apk_path).await;
        assert!(
            result.is_ok(),
            "validate_apk should succeed without container"
        );

        let validation = result.unwrap();
        assert!(validation.valid);
        assert!(validation.has_native_x86_64);
        assert!(!validation.needs_arm_translation);
        assert!(!validation.already_installed);
    }

    #[tokio::test]
    async fn test_validate_arm64_apk_needs_translation() {
        let installer = ApkInstaller::new(
            std::path::PathBuf::from("/tmp/cache"),
            std::path::PathBuf::from("/tmp/install"),
            std::path::PathBuf::from("/tmp/temp"),
        );

        let data = build_apk_bytes(&["lib/arm64-v8a/libtest.so", "AndroidManifest.xml"]);

        let temp_dir = tempfile::tempdir().unwrap();
        let apk_path = temp_dir.path().join("test.apk");
        tokio::fs::write(&apk_path, &data).await.unwrap();

        let result = installer.validate_apk(&apk_path).await.unwrap();
        assert!(result.valid);
        assert!(result.has_native_arm64);
        assert!(!result.has_native_x86_64);
        assert!(result.needs_arm_translation);
        assert_eq!(result.translation_method, "arm-native-bridge");
    }

    #[test]
    fn architecture_mapping_handles_arm32_x86_and_mixed_apks() {
        let legacy_arm =
            mark_apk_inspector::apk::inspect_apk(&build_apk_bytes(&["lib/armeabi/libold.so"]))
                .unwrap();
        assert!(legacy_arm.has_native_arm32);
        assert_eq!(architecture_for_apk_info(&legacy_arm), Architecture::ArmV7);

        let v7a_arm =
            mark_apk_inspector::apk::inspect_apk(&build_apk_bytes(&["lib/armeabi-v7a/libv7a.so"]))
                .unwrap();
        assert_eq!(architecture_for_apk_info(&v7a_arm), Architecture::ArmV7);

        let x86 =
            mark_apk_inspector::apk::inspect_apk(&build_apk_bytes(&["lib/x86/libx86.so"])).unwrap();
        assert!(x86.has_native_x86);
        assert_eq!(architecture_for_apk_info(&x86), Architecture::X86);

        let mixed = mark_apk_inspector::apk::inspect_apk(&build_apk_bytes(&[
            "lib/arm64-v8a/liba.so",
            "lib/armeabi-v7a/liba.so",
        ]))
        .unwrap();
        assert_eq!(architecture_for_apk_info(&mixed), Architecture::Universal);

        let pure_dex =
            mark_apk_inspector::apk::inspect_apk(&build_apk_bytes(&["classes.dex"])).unwrap();
        assert_eq!(
            architecture_for_apk_info(&pure_dex),
            Architecture::Universal
        );
    }

    #[test]
    fn abi_override_validation_rejects_injection_and_mismatches() {
        let apk = vec!["arm64-v8a".to_string(), "armeabi-v7a".to_string()];
        let runtime = vec![
            "x86_64".to_string(),
            "x86".to_string(),
            "arm64-v8a".to_string(),
        ];
        assert!(validate_abi_override("arm64-v8a", &apk, &runtime).is_ok());
        assert!(validate_abi_override("--bypass", &apk, &runtime).is_err());
        assert!(validate_abi_override("x86_64", &apk, &runtime).is_err());
        assert!(validate_abi_override("armeabi-v7a", &apk, &runtime).is_err());
    }

    #[tokio::test]
    async fn test_validate_invalid_apk() {
        let installer = ApkInstaller::new(
            std::path::PathBuf::from("/tmp/cache"),
            std::path::PathBuf::from("/tmp/install"),
            std::path::PathBuf::from("/tmp/temp"),
        );

        let temp_dir = tempfile::tempdir().unwrap();
        let apk_path = temp_dir.path().join("invalid.apk");
        tokio::fs::write(&apk_path, b"not an apk").await.unwrap();

        let result = installer.validate_apk(&apk_path).await;
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            PackageManagerError::InvalidPackage(_)
        ));
    }

    #[tokio::test]
    async fn read_apk_file_rejects_parent_traversal_control_chars_and_symlinks() {
        let temp_dir = tempfile::tempdir().unwrap();
        let real_apk = temp_dir.path().join("real.apk");
        tokio::fs::write(&real_apk, b"PK\x03\x04test")
            .await
            .unwrap();

        let traversal = temp_dir.path().join("sub").join("..").join("real.apk");
        let err = read_apk_file(&traversal).await.unwrap_err();
        assert!(matches!(err, PackageManagerError::InvalidPackage(_)));
        assert!(err.to_string().contains("parent directory traversal"));

        let control = temp_dir.path().join("bad\nname.apk");
        let err = read_apk_file(&control).await.unwrap_err();
        assert!(matches!(err, PackageManagerError::InvalidPackage(_)));
        assert!(err.to_string().contains("control characters"));

        #[cfg(unix)]
        {
            let link_path = temp_dir.path().join("symlink.apk");
            std::os::unix::fs::symlink(&real_apk, &link_path).unwrap();
            let err = read_apk_file(&link_path).await.unwrap_err();
            assert!(matches!(err, PackageManagerError::InvalidPackage(_)));
            assert!(err.to_string().contains("symlinked"));
        }

        let unicode_apk = temp_dir.path().join("Ứng dụng thử nghiệm v1.0.apk");
        tokio::fs::write(&unicode_apk, b"PK\x03\x04unicode")
            .await
            .unwrap();
        let bytes = read_apk_file(&unicode_apk).await.unwrap();
        assert_eq!(bytes, b"PK\x03\x04unicode");
    }
}
