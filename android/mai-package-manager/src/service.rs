//! Production composition root for MAI's Waydroid backed package lifecycle.
//!
//! Android Package Manager remains authoritative. The service recovers durable
//! package transactions and then refreshes the local registry from Android PM.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use mai_core::{AppRegistry, RegisteredApp};
use mai_waydroid_adapter::runtime_orchestrator::{
    DesiredState, OrchestratorConfig, RuntimeOrchestrator,
};
use mai_waydroid_adapter::{WaydroidAdapter, WaydroidAdapterConfig};
use tokio::sync::Mutex;

use crate::{
    ApkInspection, PackageBackend, PackageTransactionManager, RecoveryReport, TransactionPolicy,
    UninstallOutcome, VerificationReport, WaydroidPackageBackend,
};

/// A Waydroid launch request result. It deliberately does not claim that the
/// Android process or a desktop window has started.
#[derive(Debug, Clone, serde::Serialize)]
pub struct LaunchRequestOutcome {
    pub package_name: String,
    pub activity_name: String,
    pub request_accepted: bool,
    pub completion_confirmed: bool,
}

/// Structured diagnostics reported by [`MaiPackageService::diagnostics`].
#[derive(Debug, Clone, serde::Serialize)]
pub struct ServiceDiagnostics {
    pub protocol_version: u32,
    pub waydroid_cli_path: PathBuf,
    pub state_dir: PathBuf,
    pub staging_dir: PathBuf,
    pub runtime_status: mai_waydroid_adapter::RuntimeStatus,
    pub installed_packages: usize,
    pub launchable_packages: usize,
    pub desktop_bridges_integrated: bool,
    pub permission_grants_owner: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime_telemetry: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_bridge: Option<mai_waydroid_adapter::native_bridge::NativeBridgeStatus>,
}

/// Runtime and storage configuration for [`MaiPackageService`].
#[derive(Debug, Clone)]
pub struct MaiPackageServiceConfig {
    /// Base directory for the registry and durable transaction journal.
    pub state_dir: PathBuf,
    /// Private staging directory for APK install requests.
    pub staging_dir: PathBuf,
    /// Waydroid adapter configuration. Production callers should keep
    /// `use_mock` false; tests may explicitly supply the mock adapter.
    pub waydroid: WaydroidAdapterConfig,
    /// Runtime state machine configuration.
    pub runtime: OrchestratorConfig,
    /// Signature and downgrade policy.
    pub policy: TransactionPolicy,
}

impl Default for MaiPackageServiceConfig {
    fn default() -> Self {
        let state_dir = PathBuf::from("/var/lib/mark/mai");
        Self {
            staging_dir: state_dir.join("staging"),
            state_dir,
            waydroid: WaydroidAdapterConfig::default(),
            runtime: OrchestratorConfig::default(),
            policy: TransactionPolicy::default(),
        }
    }
}

/// Wired MAI runtime, package transaction manager, and registry.
///
/// The operation gate serializes a full-registry PM refresh with package
/// mutations in this service instance. The transaction manager separately
/// serializes transactions by package name.
pub struct MaiPackageService {
    adapter: Arc<WaydroidAdapter>,
    runtime: RuntimeOrchestrator,
    backend: Arc<WaydroidPackageBackend>,
    registry: Arc<AppRegistry>,
    transactions: PackageTransactionManager,
    state_dir: PathBuf,
    staging_dir: PathBuf,
    waydroid_cli_path: PathBuf,
    owns_session: bool,
    operation_gate: Mutex<()>,
}

async fn cleanup_failed_startup(
    runtime: &RuntimeOrchestrator,
    adapter: &WaydroidAdapter,
    owns_session: bool,
) -> Vec<String> {
    let mut failures = Vec::new();
    if owns_session
        && let Err(error) = runtime
            .set_desired_state(DesiredState::SessionStopped)
            .await
    {
        failures.push(format!("stop runtime session: {error}"));
    }
    if let Err(error) = adapter.shutdown(false).await {
        failures.push(format!("stop adapter health monitor: {error}"));
    }
    failures
}

fn startup_error(error: anyhow::Error, cleanup_failures: Vec<String>) -> anyhow::Error {
    if cleanup_failures.is_empty() {
        error
    } else {
        anyhow::anyhow!(
            "{error:#}; startup cleanup also failed: {}",
            cleanup_failures.join("; ")
        )
    }
}

/// Remove orphaned per-transaction `mai-install-*` staging entries left behind
/// by a previous crashed service instance without touching unrelated files.
async fn cleanup_stale_staging_dirs(staging_dir: &std::path::Path) -> Result<usize> {
    let mut removed = 0usize;
    let mut entries = tokio::fs::read_dir(staging_dir)
        .await
        .with_context(|| format!("read APK staging directory {}", staging_dir.display()))?;
    while let Some(entry) = entries
        .next_entry()
        .await
        .with_context(|| format!("iterate APK staging directory {}", staging_dir.display()))?
    {
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if !name.starts_with("mai-install-") {
            continue;
        }
        let path = entry.path();
        let meta = tokio::fs::symlink_metadata(&path)
            .await
            .with_context(|| format!("inspect stale staging entry {}", path.display()))?;
        if meta.file_type().is_symlink() {
            anyhow::bail!(
                "refusing to remove symlinked stale staging entry {}",
                path.display()
            );
        }
        if meta.is_dir() {
            tokio::fs::remove_dir_all(&path)
                .await
                .with_context(|| format!("remove stale staging directory {}", path.display()))?;
        } else {
            tokio::fs::remove_file(&path)
                .await
                .with_context(|| format!("remove stale staging file {}", path.display()))?;
        }
        removed += 1;
    }
    Ok(removed)
}

impl MaiPackageService {
    /// Construct the real adapter and recover/synchronize persistent state.
    pub async fn initialize(config: MaiPackageServiceConfig) -> Result<Self> {
        let state_dir = config.state_dir.clone();
        let staging_dir = config.staging_dir.clone();
        let waydroid_cli_path = config.waydroid.cli_path.clone();

        if let Ok(meta) = tokio::fs::symlink_metadata(&state_dir).await
            && meta.file_type().is_symlink()
        {
            anyhow::bail!(
                "refusing to use symlinked MAI state directory {}",
                state_dir.display()
            );
        }
        tokio::fs::create_dir_all(&state_dir)
            .await
            .with_context(|| format!("create MAI state directory {}", state_dir.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            // SAFETY: geteuid() is an infallible POSIX getter with no memory-safety preconditions.
            let expected_uid = unsafe { libc::geteuid() };
            let state_meta = tokio::fs::symlink_metadata(&state_dir)
                .await
                .with_context(|| format!("inspect MAI state directory {}", state_dir.display()))?;
            if state_meta.file_type().is_symlink() || !state_meta.is_dir() {
                anyhow::bail!(
                    "MAI state directory {} is not a real directory",
                    state_dir.display()
                );
            }
            if state_meta.uid() != expected_uid {
                anyhow::bail!(
                    "MAI state directory {} is owned by UID {}, expected {}",
                    state_dir.display(),
                    state_meta.uid(),
                    expected_uid
                );
            }
            tokio::fs::set_permissions(&state_dir, std::fs::Permissions::from_mode(0o700))
                .await
                .with_context(|| format!("secure MAI state directory {}", state_dir.display()))?;
        }
        if let Ok(meta) = tokio::fs::symlink_metadata(&staging_dir).await
            && meta.file_type().is_symlink()
        {
            anyhow::bail!(
                "refusing to use symlinked APK staging directory {}",
                staging_dir.display()
            );
        }
        tokio::fs::create_dir_all(&staging_dir)
            .await
            .with_context(|| format!("create APK staging directory {}", staging_dir.display()))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            // SAFETY: geteuid() is an infallible POSIX getter with no memory-safety preconditions.
            let expected_uid = unsafe { libc::geteuid() };
            let staging_meta = tokio::fs::symlink_metadata(&staging_dir)
                .await
                .with_context(|| {
                    format!("inspect APK staging directory {}", staging_dir.display())
                })?;
            if staging_meta.file_type().is_symlink() || !staging_meta.is_dir() {
                anyhow::bail!(
                    "APK staging directory {} is not a real directory",
                    staging_dir.display()
                );
            }
            if staging_meta.uid() != expected_uid {
                anyhow::bail!(
                    "APK staging directory {} is owned by UID {}, expected {}",
                    staging_dir.display(),
                    staging_meta.uid(),
                    expected_uid
                );
            }
            tokio::fs::set_permissions(&staging_dir, std::fs::Permissions::from_mode(0o700))
                .await
                .with_context(|| {
                    format!("secure APK staging directory {}", staging_dir.display())
                })?;
        }

        let removed_staging = cleanup_stale_staging_dirs(&staging_dir)
            .await
            .context("clean up leftover MAI APK staging directories")?;
        if removed_staging > 0 {
            tracing::info!(
                removed = removed_staging,
                staging_dir = %staging_dir.display(),
                "removed stale MAI APK staging entries during startup recovery"
            );
        }

        let adapter = Arc::new(
            WaydroidAdapter::new(config.waydroid)
                .await
                .context("construct Waydroid adapter")?,
        );
        let adapter_trait: Arc<dyn mai_waydroid_adapter::WaydroidAdapterTrait> = adapter.clone();
        let runtime = RuntimeOrchestrator::new(adapter_trait.clone(), config.runtime);

        if let Err(error) = runtime.initialize().await {
            let cleanup = cleanup_failed_startup(&runtime, &adapter, false).await;
            return Err(startup_error(error.into(), cleanup))
                .context("initialize MAI runtime orchestrator");
        }
        let was_running = runtime.observed_state().await.session_state
            == mai_waydroid_adapter::SessionState::Running;
        let owns_session = !was_running;
        if let Err(error) = runtime
            .set_desired_state(DesiredState::SessionRunning)
            .await
        {
            let cleanup = cleanup_failed_startup(&runtime, &adapter, owns_session).await;
            return Err(startup_error(error.into(), cleanup))
                .context("start Waydroid session for MAI package service");
        }

        let registry = match AppRegistry::new(&config.state_dir).await {
            Ok(registry) => Arc::new(registry),
            Err(error) => {
                let cleanup = cleanup_failed_startup(&runtime, &adapter, owns_session).await;
                return Err(startup_error(error.into(), cleanup))
                    .context("open MAI application registry");
            }
        };
        let backend = Arc::new(WaydroidPackageBackend::new(
            adapter_trait,
            config.staging_dir,
        ));
        let transactions = PackageTransactionManager::new(
            backend.clone(),
            registry.clone(),
            config.state_dir.join("transactions"),
            config.policy,
        );

        let recovery = match transactions.initialize().await {
            Ok(report) if report.is_complete() => report,
            Ok(report) => {
                let error = anyhow::anyhow!(
                    "unresolved MAI transaction recovery entries: {}",
                    report.unresolved.join("; ")
                );
                let cleanup = cleanup_failed_startup(&runtime, &adapter, owns_session).await;
                return Err(startup_error(error, cleanup));
            }
            Err(error) => {
                let cleanup = cleanup_failed_startup(&runtime, &adapter, owns_session).await;
                return Err(startup_error(error.into(), cleanup))
                    .context("recover interrupted MAI package transactions");
            }
        };
        let _recovery: RecoveryReport = recovery;

        if let Err(error) = backend.sync_registry_from_waydroid(&registry).await {
            let cleanup = cleanup_failed_startup(&runtime, &adapter, owns_session).await;
            return Err(startup_error(error.into(), cleanup))
                .context("synchronize MAI registry from Android Package Manager");
        }
        if let Err(error) = registry.set_runtime_available_all(true).await {
            tracing::warn!("could not mark synced registry entries runtime-available: {error}");
        }

        Ok(Self {
            adapter,
            runtime,
            backend,
            registry,
            transactions,
            state_dir,
            staging_dir,
            waydroid_cli_path,
            owns_session,
            operation_gate: Mutex::new(()),
        })
    }

    /// Install a new APK after explicit permission approval.
    pub async fn install(
        &self,
        apk_path: impl AsRef<std::path::Path>,
        approved_permissions: &[String],
    ) -> Result<mai_core::RegisteredApp> {
        let _gate = self.operation_gate.lock().await;
        let app = self
            .transactions
            .install(apk_path.as_ref(), approved_permissions)
            .await
            .context("install APK through MAI transaction manager")?;
        let _ = self.registry.set_runtime_available(&app.app_id, true).await;
        Ok(self.registry.get(&app.app_id).await.unwrap_or(app))
    }

    /// Install only if the APK still matches the identity and digest shown
    /// during explicit desktop permission review.
    pub async fn install_reviewed(
        &self,
        apk_path: impl AsRef<std::path::Path>,
        approved_permissions: &[String],
        reviewed_package_name: &str,
        reviewed_sha256: &str,
    ) -> Result<mai_core::RegisteredApp> {
        self.install_reviewed_with_signer(
            apk_path,
            approved_permissions,
            reviewed_package_name,
            reviewed_sha256,
            None,
        )
        .await
    }

    /// Install only if the APK still matches the package identity, SHA-256
    /// digest, and optional verified signer fingerprint shown during review.
    pub async fn install_reviewed_with_signer(
        &self,
        apk_path: impl AsRef<std::path::Path>,
        approved_permissions: &[String],
        reviewed_package_name: &str,
        reviewed_sha256: &str,
        reviewed_signer_sha256: Option<&str>,
    ) -> Result<mai_core::RegisteredApp> {
        let _gate = self.operation_gate.lock().await;
        let app = self
            .transactions
            .install_reviewed_with_signer(
                apk_path.as_ref(),
                approved_permissions,
                reviewed_package_name,
                reviewed_sha256,
                reviewed_signer_sha256,
            )
            .await
            .context("install the APK approved during MAI permission review")?;
        let _ = self.registry.set_runtime_available(&app.app_id, true).await;
        Ok(self.registry.get(&app.app_id).await.unwrap_or(app))
    }

    /// Inspect an APK without installing it.
    pub async fn inspect_apk(
        &self,
        apk_path: impl AsRef<std::path::Path>,
    ) -> Result<ApkInspection> {
        self.backend
            .inspect(apk_path.as_ref())
            .await
            .context("inspect APK through the bounded APK inspector")
    }

    /// Get a current runtime snapshot from the adapter.
    pub async fn runtime_status(&self) -> Result<mai_waydroid_adapter::RuntimeStatus> {
        self.adapter
            .runtime_status()
            .await
            .context("read Waydroid runtime status")
    }

    /// Refresh and return installed registry entries.
    pub async fn list_installed(&self) -> Result<Vec<RegisteredApp>> {
        let _gate = self.operation_gate.lock().await;
        self.backend
            .sync_registry_from_waydroid(&self.registry)
            .await
            .context("refresh MAI registry from Android Package Manager")?;
        Ok(self.registry.list_installed().await)
    }

    /// Update an installed APK after explicit permission approval.
    pub async fn update(
        &self,
        apk_path: impl AsRef<std::path::Path>,
        approved_permissions: &[String],
    ) -> Result<mai_core::RegisteredApp> {
        let _gate = self.operation_gate.lock().await;
        self.transactions
            .update(apk_path.as_ref(), approved_permissions)
            .await
            .context("update APK through MAI transaction manager")
    }

    /// Update only if the APK still matches the identity and digest shown
    /// during explicit desktop permission review.
    pub async fn update_reviewed(
        &self,
        apk_path: impl AsRef<std::path::Path>,
        approved_permissions: &[String],
        reviewed_package_name: &str,
        reviewed_sha256: &str,
    ) -> Result<mai_core::RegisteredApp> {
        self.update_reviewed_with_signer(
            apk_path,
            approved_permissions,
            reviewed_package_name,
            reviewed_sha256,
            None,
        )
        .await
    }

    /// Update only if the APK still matches the package identity, SHA-256
    /// digest, and optional verified signer fingerprint shown during review.
    pub async fn update_reviewed_with_signer(
        &self,
        apk_path: impl AsRef<std::path::Path>,
        approved_permissions: &[String],
        reviewed_package_name: &str,
        reviewed_sha256: &str,
        reviewed_signer_sha256: Option<&str>,
    ) -> Result<mai_core::RegisteredApp> {
        let _gate = self.operation_gate.lock().await;
        self.transactions
            .update_reviewed_with_signer(
                apk_path.as_ref(),
                approved_permissions,
                reviewed_package_name,
                reviewed_sha256,
                reviewed_signer_sha256,
            )
            .await
            .context("update the APK approved during MAI permission review")
    }

    /// Uninstall a package and reconcile its registry entry against Android PM.
    pub async fn uninstall(&self, package_name: &str) -> Result<UninstallOutcome> {
        let _gate = self.operation_gate.lock().await;
        self.transactions
            .uninstall(package_name)
            .await
            .context("uninstall package through MAI transaction manager")
    }

    /// Refresh the registry from authoritative Android Package Manager state.
    pub async fn reconcile_registry(&self) -> Result<Vec<String>> {
        let _gate = self.operation_gate.lock().await;
        self.backend
            .sync_registry_from_waydroid(&self.registry)
            .await
            .context("reconcile MAI registry with Android Package Manager")
    }

    /// Verify one registry/package-manager entry.
    pub async fn verify_package(&self, package_name: &str) -> Result<VerificationReport> {
        let _gate = self.operation_gate.lock().await;
        self.transactions
            .verify(package_name)
            .await
            .context("verify MAI package state")
    }

    /// Launch a registered application. An empty activity is treated as
    /// undiscovered metadata and is never guessed.
    pub async fn launch(&self, package_name: &str) -> Result<LaunchRequestOutcome> {
        let _gate = self.operation_gate.lock().await;
        self.adapter
            .query_installed_package(package_name)
            .await
            .context("query Android Package Manager before launch")?
            .ok_or_else(|| {
                anyhow::anyhow!("Android Package Manager reports {package_name} absent")
            })?;
        let launcher_activities = self
            .adapter
            .list_launcher_activities()
            .await
            .context("query Android launcher metadata before launch")?;
        let activity_name = launcher_activities
            .into_iter()
            .find(|activity| activity.package_name == package_name)
            .map(|activity| activity.activity_name)
            .filter(|activity| !activity.is_empty())
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "Android Package Manager reports no launcher activity for {package_name}"
                )
            })?;
        let mut entry = match self.registry.get_by_package(package_name).await {
            Some(entry) => entry,
            None => {
                self.backend
                    .sync_registry_from_waydroid(&self.registry)
                    .await
                    .context("reconcile MAI registry from Android Package Manager before launch")?;
                self.registry
                    .get_by_package(package_name)
                    .await
                    .ok_or_else(|| {
                        anyhow::anyhow!(
                            "package {package_name} has no registered launch metadata after PM reconciliation"
                        )
                    })?
            }
        };
        if entry.metadata.activity_name != activity_name {
            let new_id = self
                .registry
                .refresh_launcher_activity(&entry.app_id, activity_name)
                .await
                .context("refresh registered launcher activity before launch")?;
            entry = self
                .registry
                .get(&new_id)
                .await
                .ok_or_else(|| anyhow::anyhow!("refreshed registry entry disappeared"))?;
        }
        let (request_accepted, completion_confirmed) = match self
            .adapter
            .launch_component(
                &entry.metadata.package_name,
                Some(&entry.metadata.activity_name),
            )
            .await
        {
            Ok(Some(_pid)) => {
                let _ = self.registry.record_launch(&entry.app_id).await;
                (true, true)
            }
            Ok(None) => (true, false),
            Err(mai_waydroid_adapter::error::WaydroidAdapterError::OperationUnconfirmed {
                ..
            }) => (true, false),
            Err(error) => {
                return Err(error).context("request application launch through Waydroid");
            }
        };
        Ok(LaunchRequestOutcome {
            package_name: entry.metadata.package_name,
            activity_name: entry.metadata.activity_name,
            request_accepted,
            completion_confirmed,
        })
    }

    /// Request Waydroid's full Android launcher UI through the managed MAI
    /// adapter rather than invoking direct `waydroid` commands from desktop
    /// scripts. Window creation remains explicitly unconfirmed.
    pub async fn show_full_ui(&self) -> Result<LaunchRequestOutcome> {
        let _gate = self.operation_gate.lock().await;
        match self.adapter.show_full_ui().await {
            Ok(())
            | Err(mai_waydroid_adapter::error::WaydroidAdapterError::OperationUnconfirmed {
                ..
            }) => Ok(LaunchRequestOutcome {
                package_name: "waydroid.full_ui".to_string(),
                activity_name: String::new(),
                request_accepted: true,
                completion_confirmed: false,
            }),
            Err(error) => Err(error).context("request full Android launcher UI through Waydroid"),
        }
    }

    /// Collect structured runtime, registry, and boundary diagnostics.
    pub async fn diagnostics(&self) -> Result<ServiceDiagnostics> {
        let runtime_status = self
            .adapter
            .runtime_status()
            .await
            .context("read Waydroid runtime status for diagnostics")?;
        let stats = self.registry.stats().await;
        let runtime_telemetry = self.adapter.query_runtime_telemetry().await.ok().flatten();
        let session_ready = runtime_status.session.state
            == mai_waydroid_adapter::SessionState::Running
            && runtime_status.session.android_booted != Some(false)
            && runtime_status.session.package_manager_ready != Some(false);
        let native_bridge = if session_ready {
            self.adapter.native_bridge_status().await.ok()
        } else {
            None
        };
        Ok(ServiceDiagnostics {
            protocol_version: 1,
            waydroid_cli_path: self.waydroid_cli_path.clone(),
            state_dir: self.state_dir.clone(),
            staging_dir: self.staging_dir.clone(),
            runtime_status,
            installed_packages: stats.installed_apps,
            launchable_packages: stats.launchable_apps,
            desktop_bridges_integrated: false,
            permission_grants_owner: "android_package_manager",
            runtime_telemetry,
            native_bridge,
        })
    }

    /// Stop the managed Waydroid session (only if started by this service) and adapter.
    pub async fn shutdown(&self) -> Result<()> {
        let _gate = self.operation_gate.lock().await;
        if self.owns_session {
            self.runtime
                .set_desired_state(DesiredState::SessionStopped)
                .await
                .context("stop Waydroid session through runtime orchestrator")?;
        }
        self.adapter
            .shutdown(false)
            .await
            .context("shut down MAI Waydroid adapter")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mai_waydroid_adapter::{MockConfig, SessionState};

    #[tokio::test]
    async fn composition_root_recovers_and_syncs_before_serving_requests() {
        let temp = tempfile::tempdir().expect("temporary MAI state directory");
        let config = MaiPackageServiceConfig {
            state_dir: temp.path().join("state"),
            staging_dir: temp.path().join("staging"),
            waydroid: WaydroidAdapterConfig {
                use_mock: true,
                mock_config: Some(MockConfig {
                    waydroid_installed: true,
                    version: "1.6.3".to_string(),
                    session_state: SessionState::Running,
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        };

        let service = MaiPackageService::initialize(config)
            .await
            .expect("mock composition root initializes");
        assert!(service.reconcile_registry().await.unwrap().is_empty());
        let full_ui = service.show_full_ui().await.expect("show_full_ui request");
        assert!(full_ui.request_accepted);
        assert!(!full_ui.completion_confirmed);
        let diagnostics = service.diagnostics().await.expect("service diagnostics");
        assert_eq!(diagnostics.protocol_version, 1);
        assert!(!diagnostics.desktop_bridges_integrated);
        assert_eq!(
            diagnostics.permission_grants_owner,
            "android_package_manager"
        );
        let nb = diagnostics
            .native_bridge
            .as_ref()
            .expect("running mock session diagnostics must populate native_bridge");
        assert_eq!(nb.android_version.as_deref(), Some("13"));
        assert_eq!(nb.sdk_version, Some(33));
        assert_eq!(
            nb.bridge_kind,
            mai_waydroid_adapter::native_bridge::NativeBridgeKind::None
        );
        assert!(nb.abis.x86_64);
        assert!(nb.abis.x86);
        assert!(!nb.is_active());
        service.shutdown().await.expect("managed shutdown succeeds");
    }

    #[tokio::test]
    async fn startup_recovery_cleans_orphaned_staging_dirs_without_touching_unrelated_files() {
        let temp = tempfile::tempdir().expect("temporary MAI state directory");
        let staging_dir = temp.path().join("staging");
        let orphaned = staging_dir.join("mai-install-00000000-0000-0000-0000-000000000001");
        tokio::fs::create_dir_all(&orphaned).await.unwrap();
        tokio::fs::write(orphaned.join("application.apk"), b"leftover")
            .await
            .unwrap();
        let unrelated = staging_dir.join("user-note.txt");
        tokio::fs::write(&unrelated, b"preserve").await.unwrap();

        let config = MaiPackageServiceConfig {
            state_dir: temp.path().join("state"),
            staging_dir: staging_dir.clone(),
            waydroid: WaydroidAdapterConfig {
                use_mock: true,
                mock_config: Some(MockConfig {
                    waydroid_installed: true,
                    version: "1.6.3".to_string(),
                    session_state: SessionState::Running,
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        };

        let service = MaiPackageService::initialize(config)
            .await
            .expect("service initializes and cleans orphaned staging");
        assert!(
            !orphaned.exists(),
            "orphaned mai-install-* staging directory must be removed"
        );
        assert_eq!(
            tokio::fs::read(&unrelated).await.unwrap(),
            b"preserve",
            "unrelated files must not be deleted"
        );
        service.shutdown().await.expect("managed shutdown succeeds");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn startup_recovery_refuses_symlinked_staging_entry() {
        let temp = tempfile::tempdir().expect("temporary MAI state directory");
        let staging_dir = temp.path().join("staging");
        let external = temp.path().join("external");
        tokio::fs::create_dir_all(&staging_dir).await.unwrap();
        tokio::fs::create_dir_all(&external).await.unwrap();
        tokio::fs::write(external.join("keep.txt"), b"safe")
            .await
            .unwrap();
        std::os::unix::fs::symlink(&external, staging_dir.join("mai-install-symlink")).unwrap();

        let err = cleanup_stale_staging_dirs(&staging_dir)
            .await
            .expect_err("symlinked staging entry must fail closed");
        assert!(err.to_string().contains("symlinked stale staging entry"));
        assert!(external.join("keep.txt").exists());
    }

    #[tokio::test]
    async fn external_running_session_is_preserved_on_shutdown() {
        let temp = tempfile::tempdir().expect("temporary MAI state directory");
        let config = MaiPackageServiceConfig {
            state_dir: temp.path().join("state"),
            staging_dir: temp.path().join("staging"),
            waydroid: WaydroidAdapterConfig {
                use_mock: true,
                mock_config: Some(MockConfig {
                    waydroid_installed: true,
                    version: "1.6.3".to_string(),
                    session_state: SessionState::Running,
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        };

        let service = MaiPackageService::initialize(config)
            .await
            .expect("service attaches to pre-existing running session");
        assert!(
            !service.owns_session,
            "pre-existing running Waydroid session must not be owned by MAI service"
        );
        service.shutdown().await.expect("shutdown succeeds");
        let after = service
            .adapter
            .runtime_status()
            .await
            .expect("status query after shutdown");
        assert_eq!(
            after.session.state,
            SessionState::Running,
            "shutdown must not tear down an externally started Waydroid session"
        );
    }

    #[tokio::test]
    async fn owned_stopped_session_is_started_and_stopped_on_shutdown() {
        let temp = tempfile::tempdir().expect("temporary MAI state directory");
        let config = MaiPackageServiceConfig {
            state_dir: temp.path().join("state"),
            staging_dir: temp.path().join("staging"),
            waydroid: WaydroidAdapterConfig {
                use_mock: true,
                mock_config: Some(MockConfig {
                    waydroid_installed: true,
                    version: "1.6.3".to_string(),
                    session_state: SessionState::Stopped,
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        };

        let service = MaiPackageService::initialize(config)
            .await
            .expect("service starts stopped session");
        assert!(
            service.owns_session,
            "service that started a stopped Waydroid session should own its lifecycle"
        );
        service
            .shutdown()
            .await
            .expect("shutdown stops owned session");
        let after = service
            .adapter
            .runtime_status()
            .await
            .expect("status query after shutdown");
        assert_eq!(after.session.state, SessionState::Stopped);
    }

    #[tokio::test]
    async fn stopped_session_diagnostics_succeeds_without_restarting_session() {
        let temp = tempfile::tempdir().expect("temporary MAI state directory");
        let config = MaiPackageServiceConfig {
            state_dir: temp.path().join("state"),
            staging_dir: temp.path().join("staging"),
            waydroid: WaydroidAdapterConfig {
                use_mock: true,
                mock_config: Some(MockConfig {
                    waydroid_installed: true,
                    version: "1.6.3".to_string(),
                    session_state: SessionState::Running,
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        };

        let service = MaiPackageService::initialize(config)
            .await
            .expect("mock service initializes");
        service
            .adapter
            .session()
            .stop()
            .await
            .expect("stop mock session");

        let diagnostics = service
            .diagnostics()
            .await
            .expect("diagnostics must succeed when session is stopped");
        assert_eq!(
            diagnostics.runtime_status.session.state,
            SessionState::Stopped
        );
        assert!(!diagnostics.desktop_bridges_integrated);
        assert!(
            diagnostics.native_bridge.is_none(),
            "stopped session diagnostics must leave native_bridge as None"
        );
        let serialized = serde_json::to_value(&diagnostics).expect("serialize diagnostics");
        assert!(
            serialized.get("native_bridge").is_none(),
            "native_bridge=None must be omitted from JSON output"
        );
        let after = service
            .adapter
            .runtime_status()
            .await
            .expect("status query after stopped diagnostics");
        assert_eq!(
            after.session.state,
            SessionState::Stopped,
            "diagnostics must not restart a stopped Waydroid session"
        );
        service.shutdown().await.expect("shutdown succeeds");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn diagnostics_populates_active_libndk_native_bridge_from_container_props() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().expect("temporary MAI state directory");
        let cli_path = temp.path().join("waydroid");
        let script = r#"#!/bin/sh
case "$1" in
  --version)
    echo "Waydroid 1.6.3 (Android 13, LineageOS 20)"
    ;;
  status)
    printf 'Session:\tRUNNING\nContainer:\tRUNNING\n'
    ;;
  shell)
    shift
    if [ "$1" = "--" ]; then shift; fi
    case "$1 $2" in
      "pm list")
        echo "package:android versionCode:33"
        ;;
      "pm query-activities")
        echo "No activities found"
        ;;
      *)
        exit 2
        ;;
    esac
    ;;
  prop)
    if [ "$2" = "get" ]; then
      case "$3" in
        ro.build.version.release) echo "13" ;;
        ro.build.version.sdk) echo "33" ;;
        ro.dalvik.vm.native.bridge) echo "libndk_translation.so" ;;
        ro.ndk_translation.version) echo "0.2.3" ;;
        ro.enable.native.bridge.exec) echo "1" ;;
        ro.enable.native.bridge.exec64) echo "1" ;;
        ro.product.cpu.abilist) echo "x86_64,x86,arm64-v8a,armeabi-v7a" ;;
        ro.dalvik.vm.isa.arm) echo "x86" ;;
        ro.dalvik.vm.isa.arm64) echo "x86_64" ;;
        *) echo "property $3 not found" >&2; exit 1 ;;
      esac
    else
      exit 2
    fi
    ;;
  *)
    exit 2
    ;;
esac
"#;
        std::fs::write(&cli_path, script).expect("write mock waydroid script");
        std::fs::set_permissions(&cli_path, std::fs::Permissions::from_mode(0o755))
            .expect("chmod mock waydroid script");

        let config = MaiPackageServiceConfig {
            state_dir: temp.path().join("state"),
            staging_dir: temp.path().join("staging"),
            waydroid: WaydroidAdapterConfig {
                use_mock: false,
                cli_path,
                ..Default::default()
            },
            ..Default::default()
        };

        let service = MaiPackageService::initialize(config)
            .await
            .expect("service initializes against fake waydroid CLI");
        let diagnostics = service.diagnostics().await.expect("service diagnostics");
        assert!(!diagnostics.desktop_bridges_integrated);
        let nb = diagnostics
            .native_bridge
            .as_ref()
            .expect("native_bridge telemetry must be populated");
        assert_eq!(
            nb.bridge_kind,
            mai_waydroid_adapter::native_bridge::NativeBridgeKind::LibNdk
        );
        assert_eq!(nb.bridge_library.as_deref(), Some("libndk_translation.so"));
        assert!(nb.abis.arm64_v8a);
        assert!(nb.abis.armeabi_v7a);
        assert!(nb.arm32_ready());
        assert!(nb.arm64_ready());
        assert!(nb.is_active());
        assert!(
            nb.issues.is_empty(),
            "unexpected bridge issues: {:?}",
            nb.issues
        );

        service.shutdown().await.expect("shutdown succeeds");
    }
}
