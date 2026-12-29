//! MAI Application Registry
//!
//! Persistent application registry for tracking installed Android applications,
//! their metadata, installation state, and runtime availability.
//!
//! The registry provides a query interface for the LEOS Launcher and persists
//! application metadata across MAI restarts.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, Weak};
use std::time::SystemTime;

use anyhow::Context;
use dirs;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::fs;
use tokio::sync::RwLock;
use tracing::{debug, info, warn};

use crate::{AppId, AppMetadata};

/// Convert anyhow::Error to RegistryError
impl From<anyhow::Error> for RegistryError {
    fn from(err: anyhow::Error) -> Self {
        RegistryError::Io(std::io::Error::other(err.to_string()))
    }
}

/// Registry schema version for migration support
const REGISTRY_SCHEMA_VERSION: u32 = 1;

/// Registry file name
const REGISTRY_FILE_NAME: &str = "app_registry.json";

/// Upper bound on persisted registry file size to avoid unbounded allocation.
const MAX_REGISTRY_BYTES: usize = 16 * 1024 * 1024;

/// Application registry errors
#[derive(Error, Debug)]
pub enum RegistryError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("Application not found: {0}")]
    AppNotFound(String),

    #[error("Application already registered: {0}")]
    AppAlreadyRegistered(String),

    #[error("Invalid registry data: {0}")]
    InvalidData(String),

    #[error("Schema migration failed: {0}")]
    MigrationFailed(String),

    #[error("Corrupted registry data: {0}")]
    CorruptedData(String),

    #[error("Duplicate package registration: {0}")]
    DuplicatePackage(String),

    #[error("Invalid registry path: {0}")]
    InvalidPath(String),

    /// Persisting the registry snapshot failed before the atomic rename (the
    /// commit point). The in-memory state has already been rolled back to
    /// match the last successfully persisted snapshot.
    #[error("Registry persistence failed before commit: {0}")]
    PersistenceFailure(String),

    /// The atomic rename committed the new snapshot, but a subsequent
    /// durability step (parent-directory sync) failed. The on-disk snapshot is
    /// the new one and the in-memory state is kept in sync with it; callers
    /// must not treat this as "nothing was written".
    #[error("Registry snapshot committed to {path}, but durability is uncertain: {reason}")]
    PersistenceCommittedAfterError { path: String, reason: String },
}

/// Registry-specific result type
pub type RegistryResult<T> = Result<T, RegistryError>;

/// Application installation state
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[derive(Default)]
pub enum InstallState {
    /// Application is not installed
    #[default]
    NotInstalled,
    /// Installation in progress
    Installing,
    /// Successfully installed
    Installed,
    /// Installation failed
    Failed(String),
    /// Update in progress
    Updating,
    /// Uninstall in progress
    Uninstalling,
}

/// Registered application entry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisteredApp {
    /// Unique application identifier
    pub app_id: AppId,
    /// Application metadata (package name, label, version, etc.)
    pub metadata: AppMetadata,
    /// Application configuration
    pub config: crate::AppConfig,
    /// Current installation state
    pub install_state: InstallState,
    /// When the application was first installed
    pub installed_at: SystemTime,
    /// Last time the application was launched
    pub last_launched: Option<SystemTime>,
    /// Total number of launches
    pub launch_count: u64,
    /// Runtime availability (whether Android runtime is available)
    pub runtime_available: bool,
    /// Whether the application is eligible for launch
    pub launch_eligible: bool,
    /// Application runtime information
    pub runtime_info: crate::AppRuntimeInfo,
    /// Last metadata update timestamp
    pub metadata_updated_at: SystemTime,
    /// Last known host APK path, used only for update rollback. `None` means
    /// the path is unknown; callers must not fabricate one.
    #[serde(default)]
    pub apk_path: Option<PathBuf>,
}

impl RegisteredApp {
    /// Create a new registered application entry
    pub fn new(app_id: AppId, metadata: AppMetadata, config: crate::AppConfig) -> Self {
        let now = SystemTime::now();
        let runtime_info = crate::AppRuntimeInfo {
            app_id: app_id.clone(),
            ..Default::default()
        };
        Self {
            app_id,
            metadata,
            config,
            install_state: InstallState::NotInstalled,
            installed_at: now,
            last_launched: None,
            launch_count: 0,
            runtime_available: false,
            launch_eligible: false,
            runtime_info,
            metadata_updated_at: now,
            apk_path: None,
        }
    }

    /// Mark application as installed
    pub fn mark_installed(&mut self) {
        self.install_state = InstallState::Installed;
        self.installed_at = SystemTime::now();
        self.update_launch_eligibility();
    }

    /// Mark installation as failed
    pub fn mark_install_failed(&mut self, error: String) {
        self.install_state = InstallState::Failed(error);
        self.launch_eligible = false;
    }

    /// Mark installation in progress
    pub fn mark_installing(&mut self) {
        self.install_state = InstallState::Installing;
        self.launch_eligible = false;
    }

    /// Mark update in progress
    pub fn mark_updating(&mut self) {
        self.install_state = InstallState::Updating;
    }

    /// Mark uninstall in progress
    pub fn mark_uninstalling(&mut self) {
        self.install_state = InstallState::Uninstalling;
        self.launch_eligible = false;
    }

    /// Record a successful launch
    pub fn record_launch(&mut self) {
        self.last_launched = Some(SystemTime::now());
        self.launch_count += 1;
        self.runtime_info.last_activity = SystemTime::now();
    }

    /// Update runtime availability
    pub fn set_runtime_available(&mut self, available: bool) {
        self.runtime_available = available;
        self.update_launch_eligibility();
    }

    /// Update launch eligibility based on current state
    fn update_launch_eligibility(&mut self) {
        self.launch_eligible = self.runtime_available
            && matches!(self.install_state, InstallState::Installed)
            && !self.metadata.activity_name.trim().is_empty()
            && self.runtime_info.state == crate::AppState::Stopped;
    }

    /// Update runtime info
    pub fn update_runtime_info(&mut self, runtime_info: crate::AppRuntimeInfo) {
        self.runtime_info = runtime_info;
        self.update_launch_eligibility();
    }

    /// Update metadata
    pub fn update_metadata(&mut self, metadata: AppMetadata) {
        self.metadata = metadata;
        self.metadata_updated_at = SystemTime::now();
        self.config.metadata = self.metadata.clone();
        self.update_launch_eligibility();
    }

    /// Update launcher activity and rekey this entry's `AppId`, config ID, and
    /// runtime info ID together.
    pub fn rekey_activity(&mut self, activity_name: String) -> AppId {
        let new_id = AppId::new(self.metadata.package_name.clone(), activity_name.clone());
        self.metadata.activity_name = activity_name;
        self.config.metadata = self.metadata.clone();
        self.app_id.clone_from(&new_id);
        self.config.app_id.clone_from(&new_id);
        self.runtime_info.app_id.clone_from(&new_id);
        self.metadata_updated_at = SystemTime::now();
        self.update_launch_eligibility();
        new_id
    }

    /// Update configuration
    pub fn update_config(&mut self, config: crate::AppConfig) {
        self.config = config;
        self.metadata_updated_at = SystemTime::now();
    }

    /// Check if application is launchable
    pub fn is_launchable(&self) -> bool {
        self.launch_eligible
            && matches!(self.install_state, InstallState::Installed)
            && self.runtime_info.state == crate::AppState::Stopped
    }
}

/// Process-wide registry state shared by every handle for the same registry
/// file.
///
/// F.10 C-1: if each `AppRegistry` handle kept its own map and persist lock,
/// two handles could overwrite each other's updates and a rolled-back
/// transitional state could still be persisted by the other handle. Keying the
/// state by canonical registry path makes every handle for one file share a
/// single map and a single persist lock. This is a per-file lock, not a global
/// registry lock: registries in different directories proceed independently.
///
/// The shared map is per-process. Separate processes are synchronized by the
/// advisory OS file lock acquired in [`AppRegistry::acquire_file_lock`], and
/// every mutation reloads the persisted snapshot under that lock before
/// writing.
struct RegistryShared {
    /// In-memory registry cache
    apps: RwLock<HashMap<AppId, RegisteredApp>>,
    /// Serializes persistence so an older snapshot can never overwrite a newer
    /// one when two mutations finish out of order, and so a mutation that is
    /// rolled back is never persisted by a concurrent writer.
    persist_lock: tokio::sync::Mutex<()>,
    /// Whether the persisted registry has been loaded into `apps`. Only
    /// accessed while holding `persist_lock`.
    initialized: AtomicBool,
    /// Set when a cancelled mutation could not restore the in-memory map
    /// synchronously. The next read/write reloads the persisted snapshot
    /// instead of serving a transitional state.
    needs_reload: AtomicBool,
    /// Test-only hook: make the next save fail before the commit point.
    #[cfg(test)]
    fail_next_save: AtomicBool,
    /// Test-only hook: make the next save fail after the commit point
    /// (simulated parent-directory sync failure).
    #[cfg(test)]
    fail_parent_sync: AtomicBool,
    /// Test-only pause hooks: `(entered, release)` before/after the rename.
    #[cfg(test)]
    pause_before_commit:
        std::sync::Mutex<Option<(Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>)>>,
    #[cfg(test)]
    pause_after_commit:
        std::sync::Mutex<Option<(Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>)>>,
}

impl RegistryShared {
    fn new() -> Self {
        Self {
            apps: RwLock::new(HashMap::new()),
            persist_lock: tokio::sync::Mutex::new(()),
            initialized: AtomicBool::new(false),
            needs_reload: AtomicBool::new(false),
            #[cfg(test)]
            fail_next_save: AtomicBool::new(false),
            #[cfg(test)]
            fail_parent_sync: AtomicBool::new(false),
            #[cfg(test)]
            pause_before_commit: std::sync::Mutex::new(None),
            #[cfg(test)]
            pause_after_commit: std::sync::Mutex::new(None),
        }
    }
}

/// Describes how to undo one in-memory registry mutation if persistence does
/// not reach the commit point (the atomic rename).
enum RegistryUndo {
    Remove(AppId),
    Restore {
        id: AppId,
        previous: Box<RegisteredApp>,
    },
    Replace {
        remove: AppId,
        restore_id: AppId,
        previous: Box<RegisteredApp>,
    },
    RestoreAll(HashMap<AppId, RegisteredApp>),
}

impl RegistryUndo {
    fn apply(self, apps: &mut HashMap<AppId, RegisteredApp>) {
        match self {
            RegistryUndo::Remove(id) => {
                apps.remove(&id);
            }
            RegistryUndo::Restore { id, previous } => {
                apps.insert(id, *previous);
            }
            RegistryUndo::Replace {
                remove,
                restore_id,
                previous,
            } => {
                apps.remove(&remove);
                apps.insert(restore_id, *previous);
            }
            RegistryUndo::RestoreAll(previous) => {
                *apps = previous;
            }
        }
    }
}

/// Roll back a mutation when the save future is dropped before the commit
/// point (cancellation), or when the save fails before the rename.
///
/// `try_write` is used because `Drop` cannot await. If the lock is contended,
/// `needs_reload` makes the next read/write reload the persisted snapshot, so
/// a transitional in-memory state is never treated as durable.
struct RegistryPersistGuard<'a> {
    shared: &'a RegistryShared,
    undo: Option<RegistryUndo>,
    committed: &'a AtomicBool,
    armed: bool,
}

impl<'a> RegistryPersistGuard<'a> {
    fn new(shared: &'a RegistryShared, undo: RegistryUndo, committed: &'a AtomicBool) -> Self {
        Self {
            shared,
            undo: Some(undo),
            committed,
            armed: true,
        }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }

    fn committed(&self) -> bool {
        self.committed.load(Ordering::SeqCst)
    }
}

impl Drop for RegistryPersistGuard<'_> {
    fn drop(&mut self) {
        if !self.armed || self.committed() {
            return;
        }
        // The mutation has not been committed to disk. Restore the previous
        // in-memory entry if possible; otherwise mark the cache for reload.
        let Some(undo) = self.undo.take() else {
            return;
        };
        match self.shared.apps.try_write() {
            Ok(mut apps) => undo.apply(&mut apps),
            Err(_) => {
                self.shared.needs_reload.store(true, Ordering::SeqCst);
            }
        }
    }
}

/// OS-level advisory lock guarding a registry file across processes.
///
/// The lock is released when the file handle is dropped (or explicitly
/// unlocked). `std::fs::File::lock` is stable in Rust 1.89 and needs no new
/// dependency.
struct RegistryFileLock {
    file: Option<std::fs::File>,
}

impl Drop for RegistryFileLock {
    fn drop(&mut self) {
        if let Some(file) = self.file.take() {
            let _ = file.unlock();
        }
    }
}

/// Weak pointers to the shared state of every live registry handle, keyed by
/// the canonical registry directory.
fn shared_registries() -> &'static std::sync::Mutex<HashMap<PathBuf, Weak<RegistryShared>>> {
    static SHARED_REGISTRIES: OnceLock<std::sync::Mutex<HashMap<PathBuf, Weak<RegistryShared>>>> =
        OnceLock::new();
    SHARED_REGISTRIES.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

/// Return the shared state for `canonical_dir`, reusing a live entry or
/// installing a fresh one.
fn shared_registry_state(canonical_dir: &Path) -> Arc<RegistryShared> {
    let mut states = shared_registries()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(existing) = states.get(canonical_dir).and_then(Weak::upgrade) {
        return existing;
    }
    let shared = Arc::new(RegistryShared::new());
    states.insert(canonical_dir.to_path_buf(), Arc::downgrade(&shared));
    shared
}

/// Drop the shared state entry for `registry_dir` so the next
/// `AppRegistry::new` call behaves like a process restart. Test-only.
#[cfg(test)]
pub(crate) fn forget_shared_state_for_tests(registry_dir: &Path) {
    if let Ok(canonical) = std::fs::canonicalize(registry_dir) {
        shared_registries()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&canonical);
    }
}

/// Application registry for persistent storage and querying
pub struct AppRegistry {
    /// State shared by every handle for the same registry file in this
    /// process.
    shared: Arc<RegistryShared>,
    /// Registry file path
    registry_path: PathBuf,
}

impl AppRegistry {
    /// Create a new application registry
    ///
    /// # Arguments
    /// * `registry_dir` - Directory where the registry file will be stored
    ///
    /// # Returns
    /// A new `AppRegistry` instance
    pub async fn new<P: AsRef<Path>>(registry_dir: P) -> RegistryResult<Self> {
        let registry_dir = registry_dir.as_ref();

        // Refuse symlinked registry directory before creating or canonicalizing it.
        if let Ok(meta) = fs::symlink_metadata(registry_dir).await {
            if meta.file_type().is_symlink() {
                return Err(RegistryError::InvalidPath(format!(
                    "refusing to use symlinked registry directory {}",
                    registry_dir.display()
                )));
            }
            if !meta.is_dir() {
                return Err(RegistryError::InvalidPath(format!(
                    "registry path is not a directory: {}",
                    registry_dir.display()
                )));
            }
        } else {
            fs::create_dir_all(registry_dir)
                .await
                .context("Failed to create registry directory")?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            let meta = fs::symlink_metadata(registry_dir)
                .await
                .context("Failed to inspect registry directory metadata")?;
            if meta.file_type().is_symlink() {
                return Err(RegistryError::InvalidPath(format!(
                    "refusing to use symlinked registry directory {}",
                    registry_dir.display()
                )));
            }
            // SAFETY: geteuid() is an infallible POSIX getter with no memory-safety preconditions.
            let expected_uid = unsafe { libc::geteuid() };
            if meta.uid() != expected_uid {
                return Err(RegistryError::InvalidPath(format!(
                    "registry directory {} is owned by UID {}, expected {}",
                    registry_dir.display(),
                    meta.uid(),
                    expected_uid
                )));
            }
            fs::set_permissions(registry_dir, std::fs::Permissions::from_mode(0o700))
                .await
                .context("Failed to secure registry directory permissions")?;
        }
        let canonical_dir = fs::canonicalize(registry_dir)
            .await
            .context("Failed to canonicalize registry directory")?;
        let registry_path = canonical_dir.join(REGISTRY_FILE_NAME);

        let shared = shared_registry_state(&canonical_dir);

        let registry = Self {
            shared: Arc::clone(&shared),
            registry_path,
        };

        // Load the persisted registry exactly once per shared state. Holding
        // the persist lock keeps a concurrent mutation from interleaving with
        // the load, and the OS lock keeps a writer in another process from
        // being observed mid-rename.
        {
            let _persist = shared.persist_lock.lock().await;
            if !shared.initialized.load(Ordering::SeqCst) {
                let _file_lock = registry.acquire_file_lock().await?;
                registry.load().await?;
                shared.initialized.store(true, Ordering::SeqCst);
            }
        }

        Ok(registry)
    }

    /// Create a new registry at the default location
    pub async fn new_default() -> RegistryResult<Self> {
        let registry_dir = dirs::data_dir()
            .ok_or_else(|| {
                RegistryError::InvalidPath("Could not determine data directory".to_string())
            })?
            .join("mai")
            .join("registry");

        Self::new(registry_dir).await
    }

    /// Load the persisted registry into memory, replacing the in-memory map.
    ///
    /// A missing or empty file loads an empty registry rather than leaving a
    /// stale in-memory map behind; that is what makes reload-after-cancel
    /// converge to disk.
    async fn load(&self) -> RegistryResult<()> {
        let apps_map = match fs::symlink_metadata(&self.registry_path).await {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                info!("No existing registry found, starting fresh");
                HashMap::new()
            }
            Err(error) => {
                return Err(RegistryError::Io(error));
            }
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(RegistryError::InvalidPath(format!(
                        "refusing to load symlinked registry file {}",
                        self.registry_path.display()
                    )));
                }
                if !meta.is_file() {
                    return Err(RegistryError::InvalidPath(format!(
                        "registry path is not a regular file: {}",
                        self.registry_path.display()
                    )));
                }
                if meta.len() > MAX_REGISTRY_BYTES as u64 {
                    return Err(RegistryError::CorruptedData(format!(
                        "registry file {} exceeds the {} byte limit",
                        self.registry_path.display(),
                        MAX_REGISTRY_BYTES
                    )));
                }
                let mut options = tokio::fs::OpenOptions::new();
                options.read(true);
                #[cfg(unix)]
                {
                    options.custom_flags(libc::O_NOFOLLOW);
                }
                let file = options
                    .open(&self.registry_path)
                    .await
                    .context("Failed to open registry file")?;
                let mut data = Vec::with_capacity(meta.len() as usize);
                tokio::io::AsyncReadExt::read_to_end(
                    &mut tokio::io::AsyncReadExt::take(file, MAX_REGISTRY_BYTES as u64 + 1),
                    &mut data,
                )
                .await
                .context("Failed to read registry file")?;
                if data.len() > MAX_REGISTRY_BYTES {
                    return Err(RegistryError::CorruptedData(format!(
                        "registry file {} exceeds the {} byte limit",
                        self.registry_path.display(),
                        MAX_REGISTRY_BYTES
                    )));
                }

                if data.is_empty() {
                    warn!("Registry file is empty, starting fresh");
                    HashMap::new()
                } else {
                    // Parse registry data
                    let persisted: PersistedRegistry =
                        serde_json::from_slice(&data).context("Failed to parse registry JSON")?;

                    // Verify schema version
                    if persisted.schema_version > REGISTRY_SCHEMA_VERSION {
                        return Err(RegistryError::MigrationFailed(format!(
                            "Registry schema version {} is newer than supported version {}",
                            persisted.schema_version, REGISTRY_SCHEMA_VERSION
                        )));
                    }

                    // Migrate if needed
                    let apps = if persisted.schema_version < REGISTRY_SCHEMA_VERSION {
                        self.migrate(persisted.apps, persisted.schema_version)
                            .await?
                    } else {
                        persisted.apps
                    };

                    // Validate and populate registry
                    let mut apps_map = HashMap::new();
                    for (_, app) in apps {
                        // Validate app data
                        if app.app_id.0.is_empty() {
                            warn!("Skipping app with empty ID");
                            continue;
                        }
                        apps_map.insert(app.app_id.clone(), app);
                    }
                    apps_map
                }
            }
        };

        let loaded = apps_map.len();
        let mut apps_lock = self.shared.apps.write().await;
        *apps_lock = apps_map;
        info!("Loaded {} applications from registry", loaded);
        Ok(())
    }

    /// Reload the registry from disk.
    ///
    /// Serializes with every in-process mutation and takes the cross-process
    /// file lock, so it observes a complete snapshot. Use this after another
    /// process may have written, or to converge after a cancelled save.
    pub async fn reload(&self) -> RegistryResult<()> {
        let _persist = self.shared.persist_lock.lock().await;
        let _file_lock = self.acquire_file_lock().await?;
        self.load().await?;
        self.shared.needs_reload.store(false, Ordering::SeqCst);
        Ok(())
    }

    /// Acquire the cross-process advisory lock for this registry file.
    async fn acquire_file_lock(&self) -> RegistryResult<RegistryFileLock> {
        let lock_path = self.registry_path.with_extension("lock");
        let open_path = lock_path.clone();
        let file = tokio::task::spawn_blocking(move || -> std::io::Result<std::fs::File> {
            if let Ok(meta) = std::fs::symlink_metadata(&open_path)
                && meta.file_type().is_symlink()
            {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!(
                        "refusing symlinked registry lock file {}",
                        open_path.display()
                    ),
                ));
            }
            let mut options = std::fs::OpenOptions::new();
            options.create(true).truncate(false).read(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
            }
            let file = options.open(&open_path)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
            }
            file.lock()?;
            Ok(file)
        })
        .await
        .map_err(|error| {
            RegistryError::PersistenceFailure(format!(
                "registry lock task for {} failed: {error}",
                lock_path.display()
            ))
        })?
        .map_err(|error| {
            RegistryError::PersistenceFailure(format!(
                "could not acquire registry lock {}: {error}",
                lock_path.display()
            ))
        })?;

        Ok(RegistryFileLock { file: Some(file) })
    }

    /// Begin a mutation: take the in-process persist lock, take the
    /// cross-process file lock, and reload the persisted snapshot so a write
    /// from another process is never overwritten by a stale in-memory map.
    async fn begin_mutation(
        &self,
    ) -> RegistryResult<(tokio::sync::MutexGuard<'_, ()>, RegistryFileLock)> {
        let persist = self.shared.persist_lock.lock().await;
        let file_lock = self.acquire_file_lock().await?;
        self.load().await?;
        self.shared.needs_reload.store(false, Ordering::SeqCst);
        Ok((persist, file_lock))
    }

    /// If a cancelled save could not restore the in-memory map synchronously,
    /// reload it from disk before serving a read.
    async fn ensure_synced(&self) {
        if !self.shared.needs_reload.load(Ordering::SeqCst) {
            return;
        }
        let _persist = self.shared.persist_lock.lock().await;
        let _file_lock = match self.acquire_file_lock().await {
            Ok(lock) => lock,
            Err(error) => {
                warn!("could not reload the registry after a cancelled save: {error}");
                return;
            }
        };
        if self.shared.needs_reload.swap(false, Ordering::SeqCst)
            && let Err(error) = self.load().await
        {
            self.shared.needs_reload.store(true, Ordering::SeqCst);
            warn!(
                "could not reload the registry after a cancelled save; state may be stale: {error}"
            );
        }
    }

    /// Migrate registry from older schema version
    async fn migrate(
        &self,
        mut apps: HashMap<AppId, RegisteredApp>,
        from_version: u32,
    ) -> RegistryResult<HashMap<AppId, RegisteredApp>> {
        info!(
            "Migrating registry from version {} to {}",
            from_version, REGISTRY_SCHEMA_VERSION
        );

        // Perform migrations based on version
        for version in from_version..REGISTRY_SCHEMA_VERSION {
            match version {
                0 => {
                    // Version 0 -> 1: Add missing fields with defaults
                    for app in apps.values_mut() {
                        if app.runtime_info.gpu_memory.is_none() {
                            app.runtime_info.gpu_memory = None;
                        }
                        if app.metadata.icon_data.is_none() {
                            app.metadata.icon_data = None;
                        }
                        if app.config.resource_limits.max_fds.is_none() {
                            app.config.resource_limits.max_fds = Some(1024);
                        }
                    }
                }
                _ => {
                    warn!("No migration defined for version {}", version);
                }
            }
        }

        info!("Migration completed successfully");
        Ok(apps)
    }

    /// Snapshot the current in-memory map and persist it to disk atomically.
    ///
    /// The caller must hold both the in-process persist lock and the
    /// cross-process file lock (see [`AppRegistry::begin_mutation`]).
    ///
    /// `committed` is set synchronously immediately after the atomic rename
    /// succeeds. The mutation's rollback guard reads it to distinguish
    /// "nothing was written" from "the new snapshot is on disk".
    async fn save_snapshot(&self, committed: &AtomicBool) -> RegistryResult<()> {
        // Deterministic test hook (F.12): fail before any disk write so tests
        // can exercise rollback and reload behavior without timing tricks.
        #[cfg(test)]
        if self.shared.fail_next_save.swap(false, Ordering::SeqCst) {
            return Err(RegistryError::PersistenceFailure(
                "injected save failure (test hook)".to_string(),
            ));
        }

        // Deterministic test hook (F.13): pause before the rename so a test can
        // cancel the save future at a known pre-commit point.
        #[cfg(test)]
        {
            let hook = self
                .shared
                .pause_before_commit
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            if let Some((entered, release)) = hook {
                entered.notify_one();
                release.notified().await;
            }
        }

        // Snapshot the map inside the critical section so an older
        // snapshot can never overwrite a newer one when two mutations
        // finish out of order.
        let apps = self.shared.apps.read().await.clone();

        let persisted = PersistedRegistry {
            schema_version: REGISTRY_SCHEMA_VERSION,
            saved_at: SystemTime::now(),
            apps,
        };

        let data = serde_json::to_vec_pretty(&persisted).map_err(|error| {
            RegistryError::PersistenceFailure(format!("failed to serialize registry: {error}"))
        })?;

        // Atomic write: write to a temporary file, sync it, then rename.
        let temp_path = self.registry_path.with_extension("tmp");
        if let Ok(meta) = fs::symlink_metadata(&temp_path).await
            && meta.file_type().is_symlink()
        {
            return Err(RegistryError::PersistenceFailure(format!(
                "refusing to write through symlinked temporary registry file {}",
                temp_path.display()
            )));
        }
        {
            let mut options = tokio::fs::OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
            }
            let mut file = options.open(&temp_path).await.map_err(|error| {
                RegistryError::PersistenceFailure(format!(
                    "failed to open temporary registry file {}: {error}",
                    temp_path.display()
                ))
            })?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.set_permissions(std::fs::Permissions::from_mode(0o600))
                    .await
                    .map_err(|error| {
                        RegistryError::PersistenceFailure(format!(
                            "failed to secure temporary registry file {}: {error}",
                            temp_path.display()
                        ))
                    })?;
            }
            tokio::io::AsyncWriteExt::write_all(&mut file, &data)
                .await
                .map_err(|error| {
                    RegistryError::PersistenceFailure(format!(
                        "failed to write temporary registry file {}: {error}",
                        temp_path.display()
                    ))
                })?;
            file.sync_all().await.map_err(|error| {
                RegistryError::PersistenceFailure(format!(
                    "failed to sync temporary registry file {}: {error}",
                    temp_path.display()
                ))
            })?;
        }

        // Atomic rename: the commit point.
        fs::rename(&temp_path, &self.registry_path)
            .await
            .map_err(|error| {
                RegistryError::PersistenceFailure(format!(
                    "failed to rename temporary registry file {} to {}: {error}",
                    temp_path.display(),
                    self.registry_path.display()
                ))
            })?;
        committed.store(true, Ordering::SeqCst);

        // Deterministic test hook (F.13): pause after the rename so a test can
        // cancel the save future at a known post-commit point.
        #[cfg(test)]
        {
            let hook = self
                .shared
                .pause_after_commit
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            if let Some((entered, release)) = hook {
                entered.notify_one();
                release.notified().await;
            }
        }

        // Sync the parent directory so the rename is durable. The rename is
        // already the commit point: the new snapshot is visible on disk and
        // the in-memory mutation is kept. A directory-sync failure is reported
        // as a distinct post-commit error, never as a pre-commit failure.
        #[cfg(test)]
        if self.shared.fail_parent_sync.swap(false, Ordering::SeqCst) {
            return Err(self.committed_after_error(
                "injected parent-directory sync failure (test hook)".to_string(),
            ));
        }

        if let Some(parent) = self.registry_path.parent() {
            let sync_result = match tokio::fs::File::open(parent).await {
                Ok(dir) => dir.sync_all().await.map_err(|error| {
                    format!(
                        "could not sync parent directory {}: {error}",
                        parent.display()
                    )
                }),
                Err(error) => Err(format!(
                    "could not open parent directory {} for sync: {error}",
                    parent.display()
                )),
            };
            if let Err(source) = sync_result {
                return Err(self.committed_after_error(source));
            }
        }

        debug!("Registry saved to {}", self.registry_path.display());
        Ok(())
    }

    fn committed_after_error(&self, reason: String) -> RegistryError {
        RegistryError::PersistenceCommittedAfterError {
            path: self.registry_path.display().to_string(),
            reason,
        }
    }

    /// Persist a mutation that replaced one existing entry, restoring the
    /// previous entry if the save is cancelled or fails before commit.
    async fn persist_restore(&self, app_id: &AppId, previous: RegisteredApp) -> RegistryResult<()> {
        let committed = AtomicBool::new(false);
        let mut guard = RegistryPersistGuard::new(
            &self.shared,
            RegistryUndo::Restore {
                id: app_id.clone(),
                previous: Box::new(previous),
            },
            &committed,
        );
        if let Err(error) = self.save_snapshot(&committed).await {
            drop(guard);
            return Err(error);
        }
        guard.disarm();
        Ok(())
    }

    /// Register a new application
    pub async fn register(&self, app: RegisteredApp) -> RegistryResult<()> {
        let app_id = app.app_id.clone();
        // Hold the persist lock across the mutation and its save so a
        // concurrent save cannot observe or persist a mutation that is
        // later rolled back.
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;

        // Check for duplicate package name (not just AppId)
        for existing in apps.values() {
            if existing.metadata.package_name == app.metadata.package_name
                && existing.app_id != app_id
            {
                return Err(RegistryError::DuplicatePackage(format!(
                    "Package '{}' already registered with ID '{}'",
                    app.metadata.package_name, existing.app_id
                )));
            }
        }

        if apps.contains_key(&app_id) {
            return Err(RegistryError::AppAlreadyRegistered(app_id.0));
        }

        apps.insert(app_id.clone(), app);
        drop(apps);

        // Persist changes. If this future is cancelled before the rename, the
        // guard removes the inserted entry again; after the rename the entry
        // stays because it is already durable.
        let committed = AtomicBool::new(false);
        let mut guard = RegistryPersistGuard::new(
            &self.shared,
            RegistryUndo::Remove(app_id.clone()),
            &committed,
        );
        if let Err(error) = self.save_snapshot(&committed).await {
            drop(guard);
            return Err(error);
        }
        guard.disarm();

        info!("Registered application: {}", app_id);
        Ok(())
    }

    /// Register a new application from metadata and config
    pub async fn register_new(
        &self,
        metadata: AppMetadata,
        config: crate::AppConfig,
    ) -> RegistryResult<AppId> {
        let app_id = AppId::new(
            metadata.package_name.clone(),
            metadata.activity_name.clone(),
        );

        let app = RegisteredApp::new(app_id.clone(), metadata, config);
        self.register(app).await?;
        Ok(app_id)
    }

    /// Get an application by ID
    pub async fn get(&self, app_id: &AppId) -> Option<RegisteredApp> {
        self.ensure_synced().await;
        self.shared.apps.read().await.get(app_id).cloned()
    }

    /// Get an application by package name
    pub async fn get_by_package(&self, package_name: &str) -> Option<RegisteredApp> {
        self.ensure_synced().await;
        self.shared
            .apps
            .read()
            .await
            .values()
            .find(|app| app.metadata.package_name == package_name)
            .cloned()
    }

    /// List all registered applications
    pub async fn list(&self) -> Vec<RegisteredApp> {
        self.ensure_synced().await;
        self.shared.apps.read().await.values().cloned().collect()
    }

    /// List installed applications only
    pub async fn list_installed(&self) -> Vec<RegisteredApp> {
        self.ensure_synced().await;
        self.shared
            .apps
            .read()
            .await
            .values()
            .filter(|app| {
                matches!(
                    app.install_state,
                    crate::app_registry::InstallState::Installed
                )
            })
            .cloned()
            .collect()
    }

    /// List applications eligible for launch
    pub async fn list_launchable(&self) -> Vec<RegisteredApp> {
        self.ensure_synced().await;
        self.shared
            .apps
            .read()
            .await
            .values()
            .filter(|app| app.is_launchable())
            .cloned()
            .collect()
    }

    /// Query applications with filters
    pub async fn query(&self, query: AppQuery) -> Vec<RegisteredApp> {
        self.ensure_synced().await;
        let apps = self.shared.apps.read().await;
        apps.values()
            .filter(|app| {
                // Filter by category
                if let Some(ref category) = query.category
                    && !app.metadata.categories.iter().any(|c| c == category)
                {
                    return false;
                }

                // Filter by installed only
                if query.installed_only
                    && !matches!(
                        app.install_state,
                        crate::app_registry::InstallState::Installed
                    )
                {
                    return false;
                }

                // Filter by search term
                if let Some(ref term) = query.search_term {
                    let term_lower = term.to_lowercase();
                    let matches = app.metadata.label.to_lowercase().contains(&term_lower)
                        || app
                            .metadata
                            .package_name
                            .to_lowercase()
                            .contains(&term_lower)
                        || app
                            .metadata
                            .categories
                            .iter()
                            .any(|c| c.to_lowercase().contains(&term_lower));
                    if !matches {
                        return false;
                    }
                }

                true
            })
            .cloned()
            .collect()
    }

    /// Update application install state
    pub async fn update_install_state(
        &self,
        app_id: &AppId,
        state: crate::app_registry::InstallState,
    ) -> RegistryResult<()> {
        let is_installed = matches!(state, crate::app_registry::InstallState::Installed);
        let is_failed = matches!(state, crate::app_registry::InstallState::Failed(_));

        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;
        let app = apps
            .get_mut(app_id)
            .ok_or_else(|| RegistryError::AppNotFound(app_id.0.clone()))?;
        let previous = app.clone();

        app.install_state = state;
        if is_installed {
            app.mark_installed();
        } else if is_failed {
            // Error message would need to be passed separately
        }

        drop(apps);
        self.persist_restore(app_id, previous).await?;
        Ok(())
    }

    /// Record application launch
    pub async fn record_launch(&self, app_id: &AppId) -> RegistryResult<()> {
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;
        let app = apps
            .get_mut(app_id)
            .ok_or_else(|| RegistryError::AppNotFound(app_id.0.clone()))?;
        let previous = app.clone();

        app.record_launch();
        drop(apps);
        self.persist_restore(app_id, previous).await?;
        Ok(())
    }

    /// Update application runtime availability
    pub async fn set_runtime_available(
        &self,
        app_id: &AppId,
        available: bool,
    ) -> RegistryResult<()> {
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;
        let app = apps
            .get_mut(app_id)
            .ok_or_else(|| RegistryError::AppNotFound(app_id.0.clone()))?;
        let previous = app.clone();

        app.set_runtime_available(available);
        drop(apps);
        self.persist_restore(app_id, previous).await?;
        Ok(())
    }

    /// Atomically update runtime availability for every registered application
    /// with a single file lock and single atomic persistence commit.
    pub async fn set_runtime_available_all(&self, available: bool) -> RegistryResult<()> {
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;
        let previous = apps.clone();
        let mut changed = false;
        for app in apps.values_mut() {
            let prev_avail = app.runtime_available;
            let prev_eligible = app.launch_eligible;
            app.set_runtime_available(available);
            if app.runtime_available != prev_avail || app.launch_eligible != prev_eligible {
                changed = true;
            }
        }
        drop(apps);

        if !changed {
            return Ok(());
        }

        let committed = AtomicBool::new(false);
        let mut guard =
            RegistryPersistGuard::new(&self.shared, RegistryUndo::RestoreAll(previous), &committed);
        if let Err(error) = self.save_snapshot(&committed).await {
            drop(guard);
            return Err(error);
        }
        guard.disarm();
        Ok(())
    }

    /// Atomically apply a batch of registry updates, additions, rekeyings, and
    /// removals under a single file lock and a single atomic write+fsync+rename
    /// commit.
    ///
    /// If `mutate` returns an error, produces invalid invariants (empty package
    /// name, mismatched `AppId` key, or duplicate package names), or persistence
    /// fails before the atomic rename commit point, the in-memory state is
    /// restored to the pre-batch snapshot.
    pub async fn sync_batch<F, R>(&self, mutate: F) -> RegistryResult<R>
    where
        F: FnOnce(&mut HashMap<AppId, RegisteredApp>) -> RegistryResult<R>,
    {
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;
        let previous = apps.clone();
        let outcome = match mutate(&mut apps) {
            Ok(value) => value,
            Err(error) => {
                *apps = previous;
                return Err(error);
            }
        };

        if let Err(validation_error) = validate_batch_invariants(&apps) {
            *apps = previous;
            return Err(validation_error);
        }
        drop(apps);

        let committed = AtomicBool::new(false);
        let mut guard =
            RegistryPersistGuard::new(&self.shared, RegistryUndo::RestoreAll(previous), &committed);
        if let Err(error) = self.save_snapshot(&committed).await {
            drop(guard);
            return Err(error);
        }
        guard.disarm();
        Ok(outcome)
    }

    /// Update application runtime info
    pub async fn update_runtime_info(
        &self,
        app_id: &AppId,
        runtime_info: crate::AppRuntimeInfo,
    ) -> RegistryResult<()> {
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;
        let app = apps
            .get_mut(app_id)
            .ok_or_else(|| RegistryError::AppNotFound(app_id.0.clone()))?;
        let previous = app.clone();

        app.update_runtime_info(runtime_info);
        drop(apps);
        self.persist_restore(app_id, previous).await?;
        Ok(())
    }

    /// Update application metadata
    pub async fn update_metadata(
        &self,
        app_id: &AppId,
        metadata: AppMetadata,
    ) -> RegistryResult<()> {
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;
        let app = apps
            .get_mut(app_id)
            .ok_or_else(|| RegistryError::AppNotFound(app_id.0.clone()))?;
        let previous = app.clone();

        app.update_metadata(metadata);
        drop(apps);
        self.persist_restore(app_id, previous).await?;
        Ok(())
    }

    /// Replace an app's launcher activity and atomically rekey its registry ID.
    pub async fn refresh_launcher_activity(
        &self,
        app_id: &AppId,
        activity_name: String,
    ) -> RegistryResult<AppId> {
        let (_persist, _file_lock) = self.begin_mutation().await?;
        let mut apps = self.shared.apps.write().await;
        let previous = apps
            .get(app_id)
            .cloned()
            .ok_or_else(|| RegistryError::AppNotFound(app_id.0.clone()))?;
        let new_id = AppId::new(
            previous.metadata.package_name.clone(),
            activity_name.clone(),
        );
        if new_id == *app_id {
            return Ok(new_id);
        }
        if apps.contains_key(&new_id) {
            return Err(RegistryError::DuplicatePackage(format!(
                "launcher activity update for '{}' collides with registry ID '{}'",
                previous.metadata.package_name, new_id
            )));
        }

        let mut updated = previous.clone();
        updated.metadata.activity_name = activity_name;
        let metadata = updated.metadata.clone();
        updated.update_metadata(metadata);
        updated.app_id.clone_from(&new_id);
        updated.config.app_id.clone_from(&new_id);
        updated.runtime_info.app_id.clone_from(&new_id);
        updated.update_launch_eligibility();
        apps.remove(app_id);
        apps.insert(new_id.clone(), updated);
        drop(apps);

        let committed = AtomicBool::new(false);
        let mut guard = RegistryPersistGuard::new(
            &self.shared,
            RegistryUndo::Replace {
                remove: new_id.clone(),
                restore_id: app_id.clone(),
                previous: Box::new(previous),
            },
            &committed,
        );
        if let Err(error) = self.save_snapshot(&committed).await {
            drop(guard);
            return Err(error);
        }
        guard.disarm();
        Ok(new_id)
    }

    /// Update application configuration
    pub async fn update_config(
        &self,
        app_id: &AppId,
        config: crate::AppConfig,
    ) -> RegistryResult<()> {
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;
        let app = apps
            .get_mut(app_id)
            .ok_or_else(|| RegistryError::AppNotFound(app_id.0.clone()))?;
        let previous = app.clone();

        app.update_config(config);
        drop(apps);
        self.persist_restore(app_id, previous).await?;
        Ok(())
    }

    /// Update runtime info and state from runtime driver
    pub async fn sync_from_runtime(
        &self,
        app_id: &AppId,
        runtime_state: crate::AppState,
        runtime_info: crate::AppRuntimeInfo,
    ) -> RegistryResult<()> {
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;
        let app = apps
            .get_mut(app_id)
            .ok_or_else(|| RegistryError::AppNotFound(app_id.0.clone()))?;
        let previous = app.clone();

        app.runtime_info.state = runtime_state;
        app.update_runtime_info(runtime_info);
        drop(apps);
        self.persist_restore(app_id, previous).await?;
        Ok(())
    }

    /// Mark application as installed
    pub async fn mark_installed(&self, app_id: &AppId) -> RegistryResult<()> {
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;
        let app = apps
            .get_mut(app_id)
            .ok_or_else(|| RegistryError::AppNotFound(app_id.0.clone()))?;
        let previous = app.clone();

        app.mark_installed();
        drop(apps);
        self.persist_restore(app_id, previous).await?;
        Ok(())
    }

    /// Mark installation as failed
    pub async fn mark_install_failed(&self, app_id: &AppId, error: String) -> RegistryResult<()> {
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;
        let app = apps
            .get_mut(app_id)
            .ok_or_else(|| RegistryError::AppNotFound(app_id.0.clone()))?;
        let previous = app.clone();

        app.mark_install_failed(error);
        drop(apps);
        self.persist_restore(app_id, previous).await?;
        Ok(())
    }

    /// Mark installation as in progress
    pub async fn mark_installing(&self, app_id: &AppId) -> RegistryResult<()> {
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;
        let app = apps
            .get_mut(app_id)
            .ok_or_else(|| RegistryError::AppNotFound(app_id.0.clone()))?;
        let previous = app.clone();

        app.mark_installing();
        drop(apps);
        self.persist_restore(app_id, previous).await?;
        Ok(())
    }

    /// Mark an update as in progress
    pub async fn mark_updating(&self, app_id: &AppId) -> RegistryResult<()> {
        // Hold the persist lock across the mutation and its save so a
        // concurrent save cannot persist a mutation that is later rolled
        // back.
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;
        let app = apps
            .get_mut(app_id)
            .ok_or_else(|| RegistryError::AppNotFound(app_id.0.clone()))?;
        let previous = app.clone();

        app.mark_updating();
        drop(apps);

        self.persist_restore(app_id, previous).await?;
        Ok(())
    }

    /// Mark an uninstall as in progress
    pub async fn mark_uninstalling(&self, app_id: &AppId) -> RegistryResult<()> {
        // Hold the persist lock across the mutation and its save so a
        // concurrent save cannot persist a mutation that is later rolled
        // back.
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;
        let app = apps
            .get_mut(app_id)
            .ok_or_else(|| RegistryError::AppNotFound(app_id.0.clone()))?;
        let previous = app.clone();

        app.mark_uninstalling();
        drop(apps);

        self.persist_restore(app_id, previous).await?;
        Ok(())
    }

    /// Atomically record a completed, Package-Manager-verified installation.
    ///
    /// This is the only transition that may set [`InstallState::Installed`] for
    /// a fresh install. It refuses to overwrite an already-installed or
    /// mid-transition entry, and reuses a stale failed/not-installed entry for
    /// the same package instead of creating a duplicate registration.
    ///
    /// The caller is responsible for confirming with the Android package
    /// manager that the package is actually installed before calling this.
    pub async fn commit_fresh_install(
        &self,
        metadata: AppMetadata,
        config: crate::AppConfig,
        apk_path: Option<PathBuf>,
    ) -> RegistryResult<AppId> {
        if metadata.package_name.trim().is_empty() {
            return Err(RegistryError::InvalidData(
                "cannot commit an installation with an empty package name".to_string(),
            ));
        }

        // Hold the persist lock across the mutation and its save so a
        // concurrent save cannot persist a mutation that is later rolled
        // back.
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut metadata = metadata;
        let mut apps = self.shared.apps.write().await;

        if let Some((existing_id, existing)) = apps
            .iter()
            .find(|(_, app)| app.metadata.package_name == metadata.package_name)
            .map(|(id, app)| (id.clone(), app.clone()))
        {
            if matches!(
                existing.install_state,
                InstallState::Installed
                    | InstallState::Installing
                    | InstallState::Updating
                    | InstallState::Uninstalling
            ) {
                return Err(RegistryError::DuplicatePackage(format!(
                    "Package '{}' already registered with ID '{}'",
                    metadata.package_name, existing_id
                )));
            }

            // The caller frequently does not know the activity. Preserve the
            // previously registered activity instead of degrading the key to
            // "unknown".
            if metadata.activity_name.is_empty() {
                metadata.activity_name = existing.metadata.activity_name.clone();
            }
            let desired_id = AppId::new(
                metadata.package_name.clone(),
                metadata.activity_name.clone(),
            );
            let original = existing.clone();
            let mut app = existing;
            if desired_id != existing_id {
                apps.remove(&existing_id);
            }
            app.update_config(config);
            app.update_metadata(metadata);
            app.apk_path = apk_path;
            app.mark_installed();
            apps.insert(desired_id.clone(), app);
            drop(apps);

            let committed = AtomicBool::new(false);
            let mut guard = RegistryPersistGuard::new(
                &self.shared,
                RegistryUndo::Replace {
                    remove: desired_id.clone(),
                    restore_id: existing_id,
                    previous: Box::new(original),
                },
                &committed,
            );
            if let Err(error) = self.save_snapshot(&committed).await {
                drop(guard);
                return Err(error);
            }
            guard.disarm();
            info!("Committed installation for existing entry: {}", desired_id);
            return Ok(desired_id);
        }

        let app_id = AppId::new(
            metadata.package_name.clone(),
            metadata.activity_name.clone(),
        );
        if apps.contains_key(&app_id) {
            return Err(RegistryError::AppAlreadyRegistered(app_id.0.clone()));
        }

        let mut app = RegisteredApp::new(app_id.clone(), metadata, config);
        app.apk_path = apk_path;
        app.mark_installed();
        apps.insert(app_id.clone(), app);
        drop(apps);

        let committed = AtomicBool::new(false);
        let mut guard = RegistryPersistGuard::new(
            &self.shared,
            RegistryUndo::Remove(app_id.clone()),
            &committed,
        );
        if let Err(error) = self.save_snapshot(&committed).await {
            drop(guard);
            return Err(error);
        }
        guard.disarm();
        info!("Committed installation for new entry: {}", app_id);
        Ok(app_id)
    }

    /// Atomically record a Package-Manager-verified update for an existing
    /// entry.
    ///
    /// The caller must confirm the new version with the Android package manager
    /// before calling this.
    pub async fn commit_verified_install(
        &self,
        app_id: &AppId,
        metadata: AppMetadata,
        apk_path: Option<PathBuf>,
    ) -> RegistryResult<()> {
        if metadata.package_name.trim().is_empty() {
            return Err(RegistryError::InvalidData(
                "cannot commit an update with an empty package name".to_string(),
            ));
        }

        // Hold the persist lock across the mutation and its save so a
        // concurrent save cannot persist a mutation that is later rolled
        // back.
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;
        let app = apps
            .get_mut(app_id)
            .ok_or_else(|| RegistryError::AppNotFound(app_id.0.clone()))?;
        if app.metadata.package_name != metadata.package_name {
            return Err(RegistryError::DuplicatePackage(format!(
                "refusing to rewrite package '{}' as '{}' under registry ID '{}'",
                app.metadata.package_name, metadata.package_name, app_id
            )));
        }

        let original = app.clone();
        // An update is not a fresh installation; keep the original install time.
        let installed_at = app.installed_at;
        app.update_metadata(metadata);
        app.apk_path = apk_path;
        app.mark_installed();
        app.installed_at = installed_at;
        drop(apps);

        self.persist_restore(app_id, original).await?;
        Ok(())
    }

    /// Restore a previously captured entry snapshot.
    ///
    /// Used to roll a failed update or a failed uninstall back to the last
    /// known-good registry state. The caller must have verified that the
    /// Package Manager state matches the snapshot; this method does not guess.
    pub async fn restore_snapshot(&self, snapshot: RegisteredApp) -> RegistryResult<()> {
        if snapshot.metadata.package_name.trim().is_empty() {
            return Err(RegistryError::InvalidData(
                "refusing to restore a snapshot with an empty package name".to_string(),
            ));
        }

        // Hold the persist lock across the mutation and its save so a
        // concurrent save cannot persist a mutation that is later rolled
        // back.
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let app_id = snapshot.app_id.clone();
        let mut apps = self.shared.apps.write().await;
        if let Some(existing) = apps.get(&app_id)
            && existing.metadata.package_name != snapshot.metadata.package_name
        {
            return Err(RegistryError::DuplicatePackage(format!(
                "refusing to restore package '{}' under registry ID '{}' occupied by '{}'",
                snapshot.metadata.package_name, app_id, existing.metadata.package_name
            )));
        }
        let previous = apps.insert(app_id.clone(), snapshot);
        drop(apps);

        let committed = AtomicBool::new(false);
        let undo = match previous {
            Some(previous) => RegistryUndo::Restore {
                id: app_id.clone(),
                previous: Box::new(previous),
            },
            None => RegistryUndo::Remove(app_id.clone()),
        };
        let mut guard = RegistryPersistGuard::new(&self.shared, undo, &committed);
        if let Err(error) = self.save_snapshot(&committed).await {
            drop(guard);
            return Err(error);
        }
        guard.disarm();
        warn!("Restored registry snapshot for application: {}", app_id);
        Ok(())
    }

    /// Unregister (uninstall) an application
    pub async fn unregister(&self, app_id: &AppId) -> RegistryResult<()> {
        // Hold the persist lock across the mutation and its save so a
        // concurrent save cannot persist a mutation that is later rolled
        // back.
        let (_persist, _file_lock) = self.begin_mutation().await?;

        let mut apps = self.shared.apps.write().await;

        if !apps.contains_key(app_id) {
            return Err(RegistryError::AppNotFound(app_id.0.clone()));
        }

        let removed = apps.remove(app_id);
        drop(apps);

        let Some(removed) = removed else {
            return Err(RegistryError::AppNotFound(app_id.0.clone()));
        };
        let committed = AtomicBool::new(false);
        let mut guard = RegistryPersistGuard::new(
            &self.shared,
            RegistryUndo::Restore {
                id: app_id.clone(),
                previous: Box::new(removed),
            },
            &committed,
        );
        if let Err(error) = self.save_snapshot(&committed).await {
            drop(guard);
            return Err(error);
        }
        guard.disarm();
        info!("Unregistered application: {}", app_id);
        Ok(())
    }

    /// Get registry statistics
    pub async fn stats(&self) -> RegistryStats {
        self.ensure_synced().await;
        let apps = self.shared.apps.read().await;
        let total = apps.len();
        let installed = apps
            .values()
            .filter(|a| {
                matches!(
                    a.install_state,
                    crate::app_registry::InstallState::Installed
                )
            })
            .count();
        let launchable = apps.values().filter(|a| a.is_launchable()).count();
        let failed = apps
            .values()
            .filter(|a| {
                matches!(
                    a.install_state,
                    crate::app_registry::InstallState::Failed(_)
                )
            })
            .count();

        RegistryStats {
            total_apps: total,
            installed_apps: installed,
            launchable_apps: launchable,
            failed_apps: failed,
        }
    }

    /// Validate registry integrity
    pub async fn validate(&self) -> RegistryResult<ValidationReport> {
        self.ensure_synced().await;
        let apps = self.shared.apps.read().await;
        let mut report = ValidationReport::default();

        for (app_id, app) in apps.iter() {
            // Check for empty package name
            if app.metadata.package_name.is_empty() {
                report
                    .errors
                    .push(format!("App {} has empty package name", app_id));
            }

            // Check for empty activity name
            if app.metadata.activity_name.is_empty() {
                report
                    .warnings
                    .push(format!("App {} has empty activity name", app_id));
            }

            // Check for duplicate package names
            let count = apps
                .values()
                .filter(|a| a.metadata.package_name == app.metadata.package_name)
                .count();
            if count > 1 {
                report.errors.push(format!(
                    "Duplicate package name: {}",
                    app.metadata.package_name
                ));
            }

            // Check install state consistency
            if matches!(
                app.install_state,
                crate::app_registry::InstallState::Installed
            ) && app.runtime_info.state == crate::AppState::Stopped
                && !app.launch_eligible
            {
                report.warnings.push(format!(
                    "App {} is installed but not launch eligible",
                    app_id
                ));
            }
        }

        report.total_checked = apps.len();
        Ok(report)
    }

    /// Test-only hook: force the next save attempt to fail deterministically.
    #[cfg(test)]
    pub(crate) fn fail_next_save(&self) {
        self.shared.fail_next_save.store(true, Ordering::SeqCst);
    }

    /// Test-only hook: force the next save to fail after the commit point.
    #[cfg(test)]
    pub(crate) fn fail_parent_sync_after_commit(&self) {
        self.shared.fail_parent_sync.store(true, Ordering::SeqCst);
    }

    /// Test-only hook: pause the next save immediately before the rename.
    /// Returns `(entered, release)` notifications.
    #[cfg(test)]
    pub(crate) fn pause_next_save_before_commit(
        &self,
    ) -> (Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>) {
        let entered = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        *self
            .shared
            .pause_before_commit
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some((entered.clone(), release.clone()));
        (entered, release)
    }

    /// Test-only hook: pause the next save immediately after the rename
    /// (after the commit point). Returns `(entered, release)` notifications.
    #[cfg(test)]
    pub(crate) fn pause_next_save_after_commit(
        &self,
    ) -> (Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>) {
        let entered = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        *self
            .shared
            .pause_after_commit
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some((entered.clone(), release.clone()));
        (entered, release)
    }
}

/// Validate registry map invariants before persisting a batch mutation.
fn validate_batch_invariants(apps: &HashMap<AppId, RegisteredApp>) -> RegistryResult<()> {
    let mut seen_packages = std::collections::HashSet::with_capacity(apps.len());
    for (key, app) in apps {
        if app.metadata.package_name.trim().is_empty() {
            return Err(RegistryError::InvalidData(format!(
                "registry entry '{}' has an empty package name",
                key
            )));
        }
        if *key != app.app_id {
            return Err(RegistryError::InvalidData(format!(
                "registry key '{}' does not match entry app_id '{}'",
                key, app.app_id
            )));
        }
        if !seen_packages.insert(app.metadata.package_name.as_str()) {
            return Err(RegistryError::DuplicatePackage(format!(
                "duplicate package '{}' in batch registry sync",
                app.metadata.package_name
            )));
        }
    }
    Ok(())
}

/// Persisted registry format for serialization
#[derive(Debug, Serialize, Deserialize)]
struct PersistedRegistry {
    schema_version: u32,
    saved_at: SystemTime,
    apps: HashMap<AppId, RegisteredApp>,
}

/// Registry statistics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistryStats {
    pub total_apps: usize,
    pub installed_apps: usize,
    pub launchable_apps: usize,
    pub failed_apps: usize,
}

/// Query parameters for application search
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppQuery {
    pub category: Option<String>,
    pub installed_only: bool,
    pub search_term: Option<String>,
    pub launchable_only: bool,
}

impl AppQuery {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_category(mut self, category: String) -> Self {
        self.category = Some(category);
        self
    }

    pub fn installed_only(mut self) -> Self {
        self.installed_only = true;
        self
    }

    pub fn with_search_term(mut self, term: String) -> Self {
        self.search_term = Some(term);
        self
    }

    pub fn launchable_only(mut self) -> Self {
        self.launchable_only = true;
        self
    }
}

/// Registry validation report
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ValidationReport {
    pub total_checked: usize,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl ValidationReport {
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }

    pub fn error_count(&self) -> usize {
        self.errors.len()
    }

    pub fn warning_count(&self) -> usize {
        self.warnings.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AppConfig, AppMetadata, ResourceLimits, RestartPolicy, WindowConfig};
    use tempfile::TempDir;

    fn create_test_metadata() -> AppMetadata {
        AppMetadata {
            package_name: "com.test.app".to_string(),
            activity_name: "MainActivity".to_string(),
            label: "Test App".to_string(),
            version_name: "1.0".to_string(),
            version_code: 1,
            icon_path: None,
            categories: vec!["test".to_string()],
            permissions: vec![],
            min_sdk_version: 21,
            target_sdk_version: 33,
            supports_native_x86_64: true,
            supports_native_x86: false,
            supports_native_arm64: false,
            supports_native_arm32: false,
            requires_arm_translation: false,
            icon_data: None,
            signer_sha256: None,
        }
    }

    fn create_test_config() -> crate::AppConfig {
        crate::AppConfig {
            app_id: AppId::new("com.test.app".to_string(), "MainActivity".to_string()),
            metadata: create_test_metadata(),
            window_config: WindowConfig::default(),
            resource_limits: ResourceLimits::default(),
            auto_start: false,
            auto_restart: true,
            restart_policy: RestartPolicy::OnFailure,
        }
    }

    #[tokio::test]
    async fn test_registry_creation() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();
        let stats = registry.stats().await;
        assert_eq!(stats.total_apps, 0);
    }

    #[tokio::test]
    async fn test_register_and_get() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        let metadata = create_test_metadata();
        let config = create_test_config();
        let app_id = registry
            .register_new(metadata.clone(), config.clone())
            .await
            .unwrap();

        let retrieved = registry.get(&app_id).await.unwrap();
        assert_eq!(retrieved.app_id, app_id);
        assert_eq!(retrieved.metadata.package_name, "com.test.app");
    }

    #[tokio::test]
    async fn launcher_activity_refresh_rekeys_registry_and_runtime_ids() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();
        let old_id = registry
            .register_new(create_test_metadata(), create_test_config())
            .await
            .unwrap();

        let new_id = registry
            .refresh_launcher_activity(&old_id, "com.test.app.MainActivity".to_string())
            .await
            .unwrap();
        assert_ne!(new_id, old_id);
        assert!(registry.get(&old_id).await.is_none());
        let app = registry.get(&new_id).await.unwrap();
        assert_eq!(app.metadata.activity_name, "com.test.app.MainActivity");
        assert_eq!(app.config.app_id, new_id);
        assert_eq!(app.runtime_info.app_id, new_id);
    }

    #[tokio::test]
    async fn test_duplicate_package_rejected() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        let metadata = create_test_metadata();
        let config = create_test_config();

        // Register first app
        registry
            .register_new(metadata.clone(), config.clone())
            .await
            .unwrap();

        // Try to register same package with different activity - should fail
        let mut metadata2 = metadata.clone();
        metadata2.activity_name = "OtherActivity".to_string();
        let config2 = crate::AppConfig {
            app_id: AppId::new("com.test.app".to_string(), "OtherActivity".to_string()),
            ..config.clone()
        };

        let result = registry.register_new(metadata2, config2).await;
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            RegistryError::DuplicatePackage(_)
        ));
    }

    #[tokio::test]
    async fn test_duplicate_app_id_rejected() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        let metadata = create_test_metadata();
        let config = create_test_config();
        registry
            .register_new(metadata.clone(), config.clone())
            .await
            .unwrap();

        // Try to register same AppId again
        let result = registry.register_new(metadata, config).await;
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            RegistryError::AppAlreadyRegistered(_)
        ));
    }

    #[tokio::test]
    async fn test_list_installed() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        let metadata = create_test_metadata();
        let config = create_test_config();
        let app_id = registry.register_new(metadata, config).await.unwrap();

        // Initially not installed
        let installed = registry.list_installed().await;
        assert_eq!(installed.len(), 0);

        // Mark as installed
        registry.mark_installed(&app_id).await.unwrap();

        let installed = registry.list_installed().await;
        assert_eq!(installed.len(), 1);
        assert_eq!(installed[0].app_id, app_id);
    }

    #[tokio::test]
    async fn test_launchable_filter() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        let metadata = create_test_metadata();
        let config = create_test_config();
        let app_id = registry.register_new(metadata, config).await.unwrap();

        // Not installed, not launchable
        let launchable = registry.list_launchable().await;
        assert_eq!(launchable.len(), 0);

        // Mark installed
        registry.mark_installed(&app_id).await.unwrap();

        // Still not launchable (runtime not available)
        let launchable = registry.list_launchable().await;
        assert_eq!(launchable.len(), 0);

        // Set runtime available
        registry.set_runtime_available(&app_id, true).await.unwrap();

        // Now should be launchable
        let launchable = registry.list_launchable().await;
        assert_eq!(launchable.len(), 1);
    }

    #[tokio::test]
    async fn app_without_manifest_launcher_is_never_launchable() {
        let dir = tempfile::tempdir().unwrap();
        let registry = AppRegistry::new(dir.path()).await.unwrap();
        let mut metadata = create_test_metadata();
        metadata.activity_name.clear();
        let config = AppConfig {
            app_id: AppId::new(metadata.package_name.clone(), String::new()),
            metadata: metadata.clone(),
            ..Default::default()
        };
        let app_id = registry.register_new(metadata, config).await.unwrap();
        registry.mark_installed(&app_id).await.unwrap();
        registry.set_runtime_available(&app_id, true).await.unwrap();

        assert!(registry.list_launchable().await.is_empty());
    }

    #[tokio::test]
    async fn test_persistence() {
        let temp_dir = TempDir::new().unwrap();

        // Create registry and register app
        {
            let registry = AppRegistry::new(temp_dir.path()).await.unwrap();
            let metadata = create_test_metadata();
            let config = create_test_config();
            registry.register_new(metadata, config).await.unwrap();
        }

        // Simulate a process restart: drop the in-process shared state so the
        // next handle must load from disk.
        forget_shared_state_for_tests(temp_dir.path());

        // Create new registry instance - should load persisted data
        {
            let registry = AppRegistry::new(temp_dir.path()).await.unwrap();
            let apps = registry.list().await;
            assert_eq!(apps.len(), 1);
        }
    }

    #[tokio::test]
    async fn test_update_metadata() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        let metadata = create_test_metadata();
        let config = create_test_config();
        let app_id = registry.register_new(metadata, config).await.unwrap();

        // Update metadata
        let mut new_metadata = create_test_metadata();
        new_metadata.label = "Updated Label".to_string();
        new_metadata.version_name = "2.0".to_string();
        new_metadata.version_code = 2;

        registry
            .update_metadata(&app_id, new_metadata.clone())
            .await
            .unwrap();

        let retrieved = registry.get(&app_id).await.unwrap();
        assert_eq!(retrieved.metadata.label, "Updated Label");
        assert_eq!(retrieved.metadata.version_name, "2.0");
        assert_eq!(retrieved.metadata.version_code, 2);
    }

    #[tokio::test]
    async fn test_install_state_transitions() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        let metadata = create_test_metadata();
        let config = create_test_config();
        let app_id = registry.register_new(metadata, config).await.unwrap();

        // Initial state: NotInstalled
        let app = registry.get(&app_id).await.unwrap();
        assert_eq!(
            app.install_state,
            crate::app_registry::InstallState::NotInstalled
        );

        // Mark installing
        registry.mark_installing(&app_id).await.unwrap();
        let app = registry.get(&app_id).await.unwrap();
        assert_eq!(
            app.install_state,
            crate::app_registry::InstallState::Installing
        );

        // Mark installed
        registry.mark_installed(&app_id).await.unwrap();
        let app = registry.get(&app_id).await.unwrap();
        assert_eq!(
            app.install_state,
            crate::app_registry::InstallState::Installed
        );

        // Mark failed
        registry
            .mark_install_failed(&app_id, "Test error".to_string())
            .await
            .unwrap();
        let app = registry.get(&app_id).await.unwrap();
        assert!(matches!(
            app.install_state,
            crate::app_registry::InstallState::Failed(_)
        ));
    }

    #[tokio::test]
    async fn test_unregister() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        let metadata = create_test_metadata();
        let config = create_test_config();
        let app_id = registry.register_new(metadata, config).await.unwrap();

        // Verify registered
        assert!(registry.get(&app_id).await.is_some());

        // Unregister
        registry.unregister(&app_id).await.unwrap();

        // Verify removed
        assert!(registry.get(&app_id).await.is_none());
    }

    #[tokio::test]
    async fn test_query_filtering() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        // Register multiple apps
        let mut metadata1 = create_test_metadata();
        metadata1.package_name = "com.app.one".to_string();
        metadata1.activity_name = "MainActivity".to_string();
        metadata1.categories = vec!["game".to_string()];
        let config1 = create_test_config();
        registry
            .register_new(metadata1, config1.clone())
            .await
            .unwrap();

        let mut metadata2 = create_test_metadata();
        metadata2.package_name = "com.app.two".to_string();
        metadata2.activity_name = "MainActivity".to_string();
        metadata2.categories = vec!["utility".to_string()];
        let config2 = create_test_config();
        registry
            .register_new(metadata2, config2.clone())
            .await
            .unwrap();

        let mut metadata3 = create_test_metadata();
        metadata3.package_name = "com.app.three".to_string();
        metadata3.activity_name = "MainActivity".to_string();
        metadata3.categories = vec!["game".to_string(), "action".to_string()];
        let config3 = create_test_config();
        registry.register_new(metadata3, config3).await.unwrap();

        // Query by category
        let games = registry
            .query(AppQuery::new().with_category("game".to_string()))
            .await;
        assert_eq!(games.len(), 2);

        // Query by search term
        let results = registry
            .query(AppQuery::new().with_search_term("one".to_string()))
            .await;
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].metadata.package_name, "com.app.one");
    }

    #[tokio::test]
    async fn test_registry_stats() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        let metadata = create_test_metadata();
        let config = create_test_config();
        let app_id = registry.register_new(metadata, config).await.unwrap();

        let stats = registry.stats().await;
        assert_eq!(stats.total_apps, 1);
        assert_eq!(stats.installed_apps, 0);
        assert_eq!(stats.launchable_apps, 0);

        registry.mark_installed(&app_id).await.unwrap();
        let stats = registry.stats().await;
        assert_eq!(stats.installed_apps, 1);
    }

    #[tokio::test]
    async fn test_launch_tracking() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        let metadata = create_test_metadata();
        let config = create_test_config();
        let app_id = registry.register_new(metadata, config).await.unwrap();

        registry.mark_installed(&app_id).await.unwrap();
        registry.set_runtime_available(&app_id, true).await.unwrap();

        // Record launch
        registry.record_launch(&app_id).await.unwrap();

        let app = registry.get(&app_id).await.unwrap();
        assert_eq!(app.launch_count, 1);
        assert!(app.last_launched.is_some());
    }

    #[tokio::test]
    async fn test_validation() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        let metadata = create_test_metadata();
        let config = create_test_config();
        registry.register_new(metadata, config).await.unwrap();

        let report = registry.validate().await.unwrap();
        assert!(report.is_valid());
        assert_eq!(report.total_checked, 1);
    }

    #[tokio::test]
    async fn test_runtime_availability() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        let metadata = create_test_metadata();
        let config = create_test_config();
        let app_id = registry.register_new(metadata, config).await.unwrap();

        registry.mark_installed(&app_id).await.unwrap();

        // Initially not launchable (runtime not available)
        assert!(!registry.get(&app_id).await.unwrap().is_launchable());

        // Set runtime available
        registry.set_runtime_available(&app_id, true).await.unwrap();

        // Now should be launchable
        assert!(registry.get(&app_id).await.unwrap().is_launchable());

        // Set runtime unavailable
        registry
            .set_runtime_available(&app_id, false)
            .await
            .unwrap();
        assert!(!registry.get(&app_id).await.unwrap().is_launchable());
    }

    #[tokio::test]
    async fn test_registry_handles_share_state() {
        let temp_dir = TempDir::new().unwrap();
        let first = AppRegistry::new(temp_dir.path()).await.unwrap();
        let second = AppRegistry::new(temp_dir.path()).await.unwrap();

        let metadata = create_test_metadata();
        let config = create_test_config();
        let app_id = first.register_new(metadata, config).await.unwrap();

        // F.12 (F.10 C-1): a second handle for the same registry file must
        // observe the first handle's committed mutation, not a stale map.
        assert!(second.get(&app_id).await.is_some());

        second.mark_installed(&app_id).await.unwrap();
        assert_eq!(
            first.get(&app_id).await.unwrap().install_state,
            InstallState::Installed
        );
    }

    #[tokio::test]
    async fn test_concurrent_installs_via_two_handles_do_not_lose_updates() {
        let temp_dir = TempDir::new().unwrap();
        let first = AppRegistry::new(temp_dir.path()).await.unwrap();
        let second = AppRegistry::new(temp_dir.path()).await.unwrap();

        let mut metadata_alpha = create_test_metadata();
        metadata_alpha.package_name = "com.example.alpha".to_string();
        let mut metadata_beta = create_test_metadata();
        metadata_beta.package_name = "com.example.beta".to_string();

        // Deterministic interleaving: run both package registrations as one
        // joined future. Before F.12 each handle had its own map, so one of
        // the two updates was always lost from the other handle's view and
        // from the final snapshot.
        let (result_alpha, result_beta) = tokio::join!(
            first.register_new(metadata_alpha, create_test_config()),
            second.register_new(metadata_beta, create_test_config()),
        );
        result_alpha.unwrap();
        result_beta.unwrap();

        assert_eq!(first.list().await.len(), 2);
        assert_eq!(second.list().await.len(), 2);

        drop(first);
        drop(second);
        forget_shared_state_for_tests(temp_dir.path());

        let reloaded = AppRegistry::new(temp_dir.path()).await.unwrap();
        let packages: Vec<String> = reloaded
            .list()
            .await
            .into_iter()
            .map(|app| app.metadata.package_name)
            .collect();
        assert!(packages.contains(&"com.example.alpha".to_string()));
        assert!(packages.contains(&"com.example.beta".to_string()));
    }

    #[tokio::test]
    async fn test_failed_save_rolls_back_register() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        registry.fail_next_save();
        let error = registry
            .register_new(create_test_metadata(), create_test_config())
            .await
            .expect_err("injected save failure must surface");
        assert!(matches!(error, RegistryError::PersistenceFailure(_)));
        assert!(registry.list().await.is_empty());

        drop(registry);
        forget_shared_state_for_tests(temp_dir.path());
        let reloaded = AppRegistry::new(temp_dir.path()).await.unwrap();
        assert!(reloaded.list().await.is_empty());
    }

    #[tokio::test]
    async fn test_failed_save_rolls_back_install_state() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();
        let app_id = registry
            .register_new(create_test_metadata(), create_test_config())
            .await
            .unwrap();

        registry.fail_next_save();
        let error = registry
            .update_install_state(&app_id, InstallState::Installed)
            .await
            .expect_err("injected save failure must surface");
        assert!(matches!(error, RegistryError::PersistenceFailure(_)));

        // In-memory state must match the last successfully persisted snapshot.
        assert_eq!(
            registry.get(&app_id).await.unwrap().install_state,
            InstallState::NotInstalled
        );

        drop(registry);
        forget_shared_state_for_tests(temp_dir.path());
        let reloaded = AppRegistry::new(temp_dir.path()).await.unwrap();
        assert_eq!(
            reloaded.get(&app_id).await.unwrap().install_state,
            InstallState::NotInstalled
        );
    }

    #[tokio::test]
    async fn test_failed_save_rolls_back_transitional_state() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();
        let app_id = registry
            .register_new(create_test_metadata(), create_test_config())
            .await
            .unwrap();
        registry.mark_installed(&app_id).await.unwrap();

        // F.10 C-1/H-1: a failed save while entering `Updating` must not
        // strand either memory or disk in the transitional state.
        registry.fail_next_save();
        let error = registry
            .mark_updating(&app_id)
            .await
            .expect_err("injected save failure must surface");
        assert!(matches!(error, RegistryError::PersistenceFailure(_)));
        assert_eq!(
            registry.get(&app_id).await.unwrap().install_state,
            InstallState::Installed
        );

        drop(registry);
        forget_shared_state_for_tests(temp_dir.path());
        let reloaded = AppRegistry::new(temp_dir.path()).await.unwrap();
        assert_eq!(
            reloaded.get(&app_id).await.unwrap().install_state,
            InstallState::Installed
        );
    }

    #[tokio::test]
    async fn test_later_save_persists_rolled_back_state() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();
        let app_id = registry
            .register_new(create_test_metadata(), create_test_config())
            .await
            .unwrap();

        registry.fail_next_save();
        registry
            .update_install_state(&app_id, InstallState::Uninstalling)
            .await
            .expect_err("injected save failure must surface");

        // A later successful mutation must persist the rolled-back state plus
        // the new mutation, not resurrect the failed transition.
        registry.mark_installed(&app_id).await.unwrap();

        drop(registry);
        forget_shared_state_for_tests(temp_dir.path());
        let reloaded = AppRegistry::new(temp_dir.path()).await.unwrap();
        assert_eq!(
            reloaded.get(&app_id).await.unwrap().install_state,
            InstallState::Installed
        );
    }

    #[tokio::test]
    async fn test_failed_save_rolls_back_unregister() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();
        let app_id = registry
            .register_new(create_test_metadata(), create_test_config())
            .await
            .unwrap();

        registry.fail_next_save();
        let error = registry
            .unregister(&app_id)
            .await
            .expect_err("injected save failure must surface");
        assert!(matches!(error, RegistryError::PersistenceFailure(_)));
        assert!(registry.get(&app_id).await.is_some());

        drop(registry);
        forget_shared_state_for_tests(temp_dir.path());
        let reloaded = AppRegistry::new(temp_dir.path()).await.unwrap();
        assert!(reloaded.get(&app_id).await.is_some());
    }

    #[tokio::test]
    async fn test_failed_save_rolls_back_commit_fresh_install() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        registry.fail_next_save();
        let error = registry
            .commit_fresh_install(create_test_metadata(), create_test_config(), None)
            .await
            .expect_err("injected save failure must surface");
        assert!(matches!(error, RegistryError::PersistenceFailure(_)));
        assert!(registry.get_by_package("com.test.app").await.is_none());

        drop(registry);
        forget_shared_state_for_tests(temp_dir.path());
        let reloaded = AppRegistry::new(temp_dir.path()).await.unwrap();
        assert!(reloaded.get_by_package("com.test.app").await.is_none());
    }

    #[tokio::test]
    async fn test_rolled_back_transition_is_not_persisted_by_other_handle() {
        let temp_dir = TempDir::new().unwrap();
        let first = AppRegistry::new(temp_dir.path()).await.unwrap();
        let second = AppRegistry::new(temp_dir.path()).await.unwrap();

        let app_id = first
            .register_new(create_test_metadata(), create_test_config())
            .await
            .unwrap();

        // The first handle fails to persist `Uninstalling`; the second handle
        // then writes a snapshot for a different package. The failed
        // transition must not appear in that snapshot.
        first.fail_next_save();
        first
            .update_install_state(&app_id, InstallState::Uninstalling)
            .await
            .expect_err("injected save failure must surface");

        let mut other_metadata = create_test_metadata();
        other_metadata.package_name = "com.example.other".to_string();
        second
            .register_new(other_metadata, create_test_config())
            .await
            .unwrap();

        drop(first);
        drop(second);
        forget_shared_state_for_tests(temp_dir.path());

        let reloaded = AppRegistry::new(temp_dir.path()).await.unwrap();
        assert_eq!(
            reloaded.get(&app_id).await.unwrap().install_state,
            InstallState::NotInstalled
        );
        assert!(reloaded.get_by_package("com.example.other").await.is_some());
    }

    fn config_for(metadata: &AppMetadata) -> crate::AppConfig {
        crate::AppConfig {
            app_id: AppId::new(
                metadata.package_name.clone(),
                metadata.activity_name.clone(),
            ),
            metadata: metadata.clone(),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn post_commit_parent_sync_failure_reports_committed_and_keeps_state() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        registry.fail_parent_sync_after_commit();
        let error = registry
            .register_new(create_test_metadata(), create_test_config())
            .await
            .expect_err("injected post-commit failure must surface");

        match &error {
            RegistryError::PersistenceCommittedAfterError { path, reason } => {
                assert!(path.contains("app_registry.json"), "path: {path}");
                assert!(reason.contains("test hook"), "reason: {reason}");
            }
            other => panic!("expected a committed-after-error, got {other:?}"),
        }

        // The rename committed, so memory and disk must both keep the entry.
        assert!(registry.get_by_package("com.test.app").await.is_some());
        drop(registry);
        forget_shared_state_for_tests(temp_dir.path());
        let reloaded = AppRegistry::new(temp_dir.path()).await.unwrap();
        assert!(reloaded.get_by_package("com.test.app").await.is_some());
    }

    #[tokio::test]
    async fn cancelled_save_before_commit_restores_memory_and_disk() {
        let temp_dir = TempDir::new().unwrap();
        let registry = Arc::new(AppRegistry::new(temp_dir.path()).await.unwrap());
        let (entered, _release) = registry.pause_next_save_before_commit();

        let task_registry = Arc::clone(&registry);
        let task = tokio::spawn(async move {
            task_registry
                .register_new(create_test_metadata(), create_test_config())
                .await
        });

        entered.notified().await;
        task.abort();
        let join = task.await;
        assert!(join.unwrap_err().is_cancelled());

        assert!(
            registry.get_by_package("com.test.app").await.is_none(),
            "a pre-commit cancellation must not leave a live entry"
        );

        drop(registry);
        forget_shared_state_for_tests(temp_dir.path());
        let reloaded = AppRegistry::new(temp_dir.path()).await.unwrap();
        assert!(reloaded.get_by_package("com.test.app").await.is_none());
    }

    #[tokio::test]
    async fn cancelled_save_after_commit_keeps_the_committed_state() {
        let temp_dir = TempDir::new().unwrap();
        let registry = Arc::new(AppRegistry::new(temp_dir.path()).await.unwrap());
        let (entered, _release) = registry.pause_next_save_after_commit();

        let task_registry = Arc::clone(&registry);
        let task = tokio::spawn(async move {
            task_registry
                .register_new(create_test_metadata(), create_test_config())
                .await
        });

        entered.notified().await;
        task.abort();
        let join = task.await;
        assert!(join.unwrap_err().is_cancelled());

        assert!(
            registry.get_by_package("com.test.app").await.is_some(),
            "a post-commit cancellation must not roll the mutation back"
        );

        drop(registry);
        forget_shared_state_for_tests(temp_dir.path());
        let reloaded = AppRegistry::new(temp_dir.path()).await.unwrap();
        assert!(reloaded.get_by_package("com.test.app").await.is_some());
    }

    #[tokio::test]
    async fn cancelled_save_marks_reload_when_rollback_lock_is_held() {
        let temp_dir = TempDir::new().unwrap();
        let registry = Arc::new(AppRegistry::new(temp_dir.path()).await.unwrap());
        let (entered, _release) = registry.pause_next_save_before_commit();

        let task_registry = Arc::clone(&registry);
        let task = tokio::spawn(async move {
            task_registry
                .register_new(create_test_metadata(), create_test_config())
                .await
        });

        entered.notified().await;
        // Hold a read lock so the cancellation guard's `try_write` fails and
        // it must request a reload instead.
        let read_guard = registry.shared.apps.read().await;
        task.abort();
        let join = task.await;
        assert!(join.unwrap_err().is_cancelled());
        assert!(registry.shared.needs_reload.load(Ordering::SeqCst));
        drop(read_guard);

        // The next read converges to the persisted (empty) snapshot.
        assert!(registry.get_by_package("com.test.app").await.is_none());
        assert!(!registry.shared.needs_reload.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn cancelled_commit_fresh_install_before_commit_leaves_no_installed_entry() {
        let temp_dir = TempDir::new().unwrap();
        let registry = Arc::new(AppRegistry::new(temp_dir.path()).await.unwrap());
        let (entered, _release) = registry.pause_next_save_before_commit();

        let task_registry = Arc::clone(&registry);
        let task = tokio::spawn(async move {
            task_registry
                .commit_fresh_install(create_test_metadata(), create_test_config(), None)
                .await
        });

        entered.notified().await;
        task.abort();
        let join = task.await;
        assert!(join.unwrap_err().is_cancelled());

        let registered = registry.get_by_package("com.test.app").await;
        assert!(registered.is_none(), "unexpected entry: {registered:?}");
        drop(registry);
        forget_shared_state_for_tests(temp_dir.path());
        let reloaded = AppRegistry::new(temp_dir.path()).await.unwrap();
        assert!(reloaded.get_by_package("com.test.app").await.is_none());
    }

    /// Child-process helper for [`registry_cross_process_writes_merge`].
    ///
    /// Run only by the parent test with `MAI_REGISTRY_CHILD_DIR` set.
    #[tokio::test]
    #[ignore = "child process helper; invoked by registry_cross_process_writes_merge"]
    async fn registry_child_writer() {
        let Ok(dir) = std::env::var("MAI_REGISTRY_CHILD_DIR") else {
            return;
        };
        let registry = AppRegistry::new(&dir).await.expect("child registry");
        for index in 0..10 {
            let mut metadata = create_test_metadata();
            metadata.package_name = format!("com.child.{index}");
            registry
                .register_new(metadata.clone(), config_for(&metadata))
                .await
                .expect("child register");
        }
    }

    #[tokio::test]
    async fn registry_cross_process_writes_merge() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();
        let executable = std::env::current_exe().expect("current test executable");

        let mut child = std::process::Command::new(executable)
            .args([
                "--ignored",
                "--exact",
                "app_registry::tests::registry_child_writer",
                "--nocapture",
            ])
            .env("MAI_REGISTRY_CHILD_DIR", temp_dir.path())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .spawn()
            .expect("spawn child registry writer");

        for index in 0..10 {
            let mut metadata = create_test_metadata();
            metadata.package_name = format!("com.parent.{index}");
            registry
                .register_new(metadata.clone(), config_for(&metadata))
                .await
                .expect("parent register");
        }

        let status = child.wait().expect("wait for child");
        assert!(status.success(), "child writer failed: {status}");

        registry.reload().await.expect("reload merged registry");
        let apps = registry.list().await;
        assert_eq!(
            apps.len(),
            20,
            "cross-process writes were lost: {} entries",
            apps.len()
        );
        for index in 0..10 {
            assert!(
                registry
                    .get_by_package(&format!("com.parent.{index}"))
                    .await
                    .is_some(),
                "missing parent app {index}"
            );
            assert!(
                registry
                    .get_by_package(&format!("com.child.{index}"))
                    .await
                    .is_some(),
                "missing child app {index}"
            );
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn registry_refuses_symlinked_dir_file_and_temp_path() {
        let temp_dir = TempDir::new().unwrap();
        let target_dir = temp_dir.path().join("real-dir");
        std::fs::create_dir_all(&target_dir).unwrap();
        let link_dir = temp_dir.path().join("link-dir");
        std::os::unix::fs::symlink(&target_dir, &link_dir).unwrap();
        assert!(
            matches!(
                AppRegistry::new(&link_dir).await,
                Err(RegistryError::InvalidPath(_))
            ),
            "symlinked registry dir must fail closed"
        );

        let reg_dir = temp_dir.path().join("reg-file-symlink");
        std::fs::create_dir_all(&reg_dir).unwrap();
        let outside = temp_dir.path().join("outside.json");
        std::fs::write(&outside, b"{}").unwrap();
        std::os::unix::fs::symlink(&outside, reg_dir.join(REGISTRY_FILE_NAME)).unwrap();
        assert!(
            matches!(
                AppRegistry::new(&reg_dir).await,
                Err(RegistryError::InvalidPath(_))
            ),
            "symlinked registry file must fail closed"
        );

        let reg_tmp_dir = temp_dir.path().join("reg-tmp-symlink");
        let registry = AppRegistry::new(&reg_tmp_dir).await.unwrap();
        let decoy = temp_dir.path().join("decoy.txt");
        std::fs::write(&decoy, b"untouched").unwrap();
        std::os::unix::fs::symlink(&decoy, reg_tmp_dir.join("app_registry.tmp")).unwrap();
        let metadata = create_test_metadata();
        let err = registry
            .register_new(metadata.clone(), config_for(&metadata))
            .await
            .expect_err("symlinked temp file must fail closed");
        assert!(matches!(err, RegistryError::PersistenceFailure(_)));
        assert_eq!(std::fs::read(&decoy).unwrap(), b"untouched");
    }

    #[tokio::test]
    async fn sync_batch_persists_atomically_propagates_runtime_available_and_64bit_version_code() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();
        let long_version_code: i64 = (2i64 << 32) | 42;

        let count = registry
            .sync_batch(|apps| {
                let mut meta1 = create_test_metadata();
                meta1.package_name = "com.example.largever".to_string();
                meta1.activity_name = "com.example.largever.MainActivity".to_string();
                meta1.version_code = long_version_code;
                let cfg1 = config_for(&meta1);
                let mut app1 = RegisteredApp::new(cfg1.app_id.clone(), meta1, cfg1);
                app1.mark_installed();
                app1.set_runtime_available(true);
                apps.insert(app1.app_id.clone(), app1);

                let mut meta2 = create_test_metadata();
                meta2.package_name = "com.example.headless".to_string();
                meta2.activity_name = String::new();
                meta2.version_code = 99;
                let cfg2 = config_for(&meta2);
                let mut app2 = RegisteredApp::new(cfg2.app_id.clone(), meta2, cfg2);
                app2.mark_installed();
                app2.set_runtime_available(true);
                apps.insert(app2.app_id.clone(), app2);

                Ok(apps.len())
            })
            .await
            .unwrap();
        assert_eq!(count, 2);

        let stats = registry.stats().await;
        assert_eq!(stats.installed_apps, 2);
        assert_eq!(stats.launchable_apps, 1);

        // Reload from disk to confirm 64-bit version_code and launch_eligible persisted
        drop(registry);
        forget_shared_state_for_tests(temp_dir.path());
        let reloaded = AppRegistry::new(temp_dir.path()).await.unwrap();
        let large = reloaded
            .get_by_package("com.example.largever")
            .await
            .unwrap();
        assert_eq!(large.metadata.version_code, long_version_code);
        assert!(large.runtime_available);
        assert!(large.is_launchable());

        // Toggle all apps unavailable and back available atomically
        reloaded.set_runtime_available_all(false).await.unwrap();
        assert_eq!(reloaded.stats().await.launchable_apps, 0);
        reloaded.set_runtime_available_all(true).await.unwrap();
        assert_eq!(reloaded.stats().await.launchable_apps, 1);

        // Failed save rolls back the whole batch cleanly
        reloaded.fail_next_save();
        let err = reloaded
            .sync_batch(|apps| {
                apps.clear();
                Ok(())
            })
            .await
            .expect_err("injected save failure must roll back sync_batch");
        assert!(matches!(err, RegistryError::PersistenceFailure(_)));
        assert_eq!(reloaded.list().await.len(), 2);
    }

    #[tokio::test]
    async fn registry_loads_legacy_json_without_32bit_abi_fields_and_persists_new_fields() {
        let temp_dir = TempDir::new().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        let mut arm32_meta = create_test_metadata();
        arm32_meta.package_name = "com.example.arm32".to_string();
        arm32_meta.activity_name = "com.example.arm32.MainActivity".to_string();
        arm32_meta.supports_native_x86_64 = false;
        arm32_meta.supports_native_x86 = false;
        arm32_meta.supports_native_arm64 = false;
        arm32_meta.supports_native_arm32 = true;
        arm32_meta.requires_arm_translation = true;

        let mut x86_meta = create_test_metadata();
        x86_meta.package_name = "com.example.x86".to_string();
        x86_meta.activity_name = "com.example.x86.MainActivity".to_string();
        x86_meta.supports_native_x86_64 = false;
        x86_meta.supports_native_x86 = true;
        x86_meta.supports_native_arm64 = false;
        x86_meta.supports_native_arm32 = false;
        x86_meta.requires_arm_translation = false;

        registry
            .register_new(arm32_meta.clone(), config_for(&arm32_meta))
            .await
            .unwrap();
        registry
            .register_new(x86_meta.clone(), config_for(&x86_meta))
            .await
            .unwrap();

        drop(registry);
        forget_shared_state_for_tests(temp_dir.path());

        // Reload and verify new 32-bit fields persisted.
        let reloaded = AppRegistry::new(temp_dir.path()).await.unwrap();
        let reloaded_arm32 = reloaded.get_by_package("com.example.arm32").await.unwrap();
        assert!(reloaded_arm32.metadata.supports_native_arm32);
        assert!(!reloaded_arm32.metadata.supports_native_x86);
        assert!(reloaded_arm32.metadata.requires_arm_translation);

        let reloaded_x86 = reloaded.get_by_package("com.example.x86").await.unwrap();
        assert!(reloaded_x86.metadata.supports_native_x86);
        assert!(!reloaded_x86.metadata.supports_native_arm32);
        assert!(!reloaded_x86.metadata.requires_arm_translation);

        // Strip the newly added fields from the on-disk JSON to simulate a
        // legacy registry file written before 32-bit ABI tracking existed.
        let registry_file = temp_dir.path().join(REGISTRY_FILE_NAME);
        let mut json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&registry_file).unwrap()).unwrap();
        if let Some(apps_obj) = json.get_mut("apps").and_then(|v| v.as_object_mut()) {
            for entry in apps_obj.values_mut() {
                if let Some(meta) = entry.get_mut("metadata").and_then(|v| v.as_object_mut()) {
                    meta.remove("supports_native_x86");
                    meta.remove("supports_native_arm32");
                }
                if let Some(meta) = entry
                    .get_mut("config")
                    .and_then(|v| v.get_mut("metadata"))
                    .and_then(|v| v.as_object_mut())
                {
                    meta.remove("supports_native_x86");
                    meta.remove("supports_native_arm32");
                }
            }
        }
        std::fs::write(&registry_file, serde_json::to_vec_pretty(&json).unwrap()).unwrap();

        drop(reloaded);
        forget_shared_state_for_tests(temp_dir.path());

        let legacy_loaded = AppRegistry::new(temp_dir.path()).await.unwrap();
        let legacy_arm32 = legacy_loaded
            .get_by_package("com.example.arm32")
            .await
            .unwrap();
        assert!(!legacy_arm32.metadata.supports_native_arm32);
        assert!(!legacy_arm32.metadata.supports_native_x86);
        assert!(legacy_arm32.metadata.requires_arm_translation);
    }
}
