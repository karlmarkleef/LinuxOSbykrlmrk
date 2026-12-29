//! Permission management for MAI Security Manager

use crate::{SecurityError, SecurityResult};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::io::AsyncWriteExt;
use tracing::info;

/// Owner-only permissions for permission store directories (`rwx------`).
const SECURE_DIR_MODE: u32 = 0o700;
/// Owner-only permissions for permission store state, temp, and lock files (`rw-------`).
const SECURE_FILE_MODE: u32 = 0o600;

/// Android permission
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Permission {
    // Standard Android permissions
    Camera,
    Microphone,
    Location,
    FineLocation,
    CoarseLocation,
    ReadContacts,
    WriteContacts,
    ReadCallLog,
    WriteCallLog,
    ReadSms,
    SendSms,
    ReceiveSms,
    ReadExternalStorage,
    WriteExternalStorage,
    ReadMediaImages,
    ReadMediaVideo,
    ReadMediaAudio,
    RecordAudio,
    BodySensors,
    Phone,
    Calendar,
    Contacts,
    // MAI-specific permissions
    WaylandSurface,
    WaylandInput,
    ClipboardAccess,
    NotificationAccess,
    AudioPlayback,
    AudioCapture,
    NetworkAccess,
    BluetoothAccess,
    UsbAccess,
    VpnAccess,
}

impl Permission {
    pub fn android_name(&self) -> &'static str {
        match self {
            Permission::Camera => "android.permission.CAMERA",
            Permission::Microphone => "android.permission.RECORD_AUDIO",
            Permission::Location => "android.permission.ACCESS_FINE_LOCATION",
            Permission::FineLocation => "android.permission.ACCESS_FINE_LOCATION",
            Permission::CoarseLocation => "android.permission.ACCESS_COARSE_LOCATION",
            Permission::ReadContacts => "android.permission.READ_CONTACTS",
            Permission::WriteContacts => "android.permission.WRITE_CONTACTS",
            Permission::ReadCallLog => "android.permission.READ_CALL_LOG",
            Permission::WriteCallLog => "android.permission.WRITE_CALL_LOG",
            Permission::ReadSms => "android.permission.READ_SMS",
            Permission::SendSms => "android.permission.SEND_SMS",
            Permission::ReceiveSms => "android.permission.RECEIVE_SMS",
            Permission::ReadExternalStorage => "android.permission.READ_EXTERNAL_STORAGE",
            Permission::WriteExternalStorage => "android.permission.WRITE_EXTERNAL_STORAGE",
            Permission::ReadMediaImages => "android.permission.READ_MEDIA_IMAGES",
            Permission::ReadMediaVideo => "android.permission.READ_MEDIA_VIDEO",
            Permission::ReadMediaAudio => "android.permission.READ_MEDIA_AUDIO",
            Permission::RecordAudio => "android.permission.RECORD_AUDIO",
            Permission::BodySensors => "android.permission.BODY_SENSORS",
            Permission::Phone => "android.permission.CALL_PHONE",
            Permission::Calendar => "android.permission.READ_CALENDAR",
            Permission::Contacts => "android.permission.READ_CONTACTS",
            Permission::WaylandSurface => "org.marklinux.mai.permission.WAYLAND_SURFACE",
            Permission::WaylandInput => "org.marklinux.mai.permission.WAYLAND_INPUT",
            Permission::ClipboardAccess => "org.marklinux.mai.permission.CLIPBOARD_ACCESS",
            Permission::NotificationAccess => "org.marklinux.mai.permission.NOTIFICATION_LISTENER",
            Permission::AudioPlayback => "org.marklinux.mai.permission.AUDIO_PLAYBACK",
            Permission::AudioCapture => "org.marklinux.mai.permission.AUDIO_CAPTURE",
            Permission::NetworkAccess => "android.permission.INTERNET",
            // These are MAI-specific capabilities, not Android runtime
            // permissions. Mapping them to Android permission names was
            // incorrect (e.g. `android.permission.USB_PERMISSION` and
            // `android.permission.BIND_VPN_SERVICE` do not exist and
            // `android.permission.BLUETOOTH` is a deprecated alias).
            Permission::BluetoothAccess => "org.marklinux.mai.permission.BLUETOOTH",
            Permission::UsbAccess => "org.marklinux.mai.permission.USB",
            Permission::VpnAccess => "org.marklinux.mai.permission.VPN",
        }
    }

    pub fn is_dangerous(&self) -> bool {
        matches!(
            self,
            Permission::Camera
                | Permission::Microphone
                | Permission::Location
                | Permission::FineLocation
                | Permission::CoarseLocation
                | Permission::ReadContacts
                | Permission::WriteContacts
                | Permission::ReadCallLog
                | Permission::WriteCallLog
                | Permission::ReadSms
                | Permission::SendSms
                | Permission::ReceiveSms
                | Permission::ReadExternalStorage
                | Permission::WriteExternalStorage
                | Permission::ReadMediaImages
                | Permission::ReadMediaVideo
                | Permission::ReadMediaAudio
                | Permission::RecordAudio
                | Permission::BodySensors
                | Permission::Phone
                | Permission::Calendar
                | Permission::Contacts
        )
    }

    /// Resolve a permission name to a modeled permission.
    ///
    /// Accepts the short lowercase aliases used by the security-manager API
    /// (for example `"camera"` or `"network"`) and the exact canonical name
    /// returned by [`Permission::android_name`] (for example
    /// `"android.permission.CAMERA"`).
    ///
    /// Returns `None` for anything else. Callers must treat `None` as a
    /// fail-closed rejection: an unrecognized name is never mapped to an
    /// unrelated permission, and MAI does not pretend to model a permission it
    /// does not know.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        let alias = match name {
            "camera" => Some(Permission::Camera),
            "microphone" => Some(Permission::Microphone),
            "location" => Some(Permission::Location),
            // Resolve to the same variant as the canonical Android name.
            // `Location` is the first modeled permission for
            // `android.permission.ACCESS_FINE_LOCATION`.
            "fine_location" => Some(Permission::Location),
            "coarse_location" => Some(Permission::CoarseLocation),
            "read_contacts" => Some(Permission::ReadContacts),
            "write_contacts" => Some(Permission::WriteContacts),
            "read_call_log" => Some(Permission::ReadCallLog),
            "write_call_log" => Some(Permission::WriteCallLog),
            "read_sms" => Some(Permission::ReadSms),
            "send_sms" | "sms" => Some(Permission::SendSms),
            "receive_sms" => Some(Permission::ReceiveSms),
            "read_external_storage" => Some(Permission::ReadExternalStorage),
            "write_external_storage" | "storage" => Some(Permission::WriteExternalStorage),
            "read_media_images" => Some(Permission::ReadMediaImages),
            "read_media_video" => Some(Permission::ReadMediaVideo),
            "read_media_audio" => Some(Permission::ReadMediaAudio),
            // `Microphone` is the first modeled permission for
            // `android.permission.RECORD_AUDIO`.
            "record_audio" => Some(Permission::Microphone),
            "body_sensors" => Some(Permission::BodySensors),
            "phone" => Some(Permission::Phone),
            "calendar" => Some(Permission::Calendar),
            // `ReadContacts` is the first modeled permission for
            // `android.permission.READ_CONTACTS`.
            "contacts" => Some(Permission::ReadContacts),
            "wayland_surface" => Some(Permission::WaylandSurface),
            "wayland_input" => Some(Permission::WaylandInput),
            "clipboard_access" => Some(Permission::ClipboardAccess),
            "notification_access" => Some(Permission::NotificationAccess),
            "audio_playback" => Some(Permission::AudioPlayback),
            "audio_capture" => Some(Permission::AudioCapture),
            "network" | "network_access" => Some(Permission::NetworkAccess),
            "bluetooth" | "bluetooth_access" => Some(Permission::BluetoothAccess),
            "usb" | "usb_access" => Some(Permission::UsbAccess),
            "vpn" | "vpn_access" => Some(Permission::VpnAccess),
            _ => None,
        };
        if alias.is_some() {
            return alias;
        }

        // Exact canonical names. Several modeled permissions intentionally
        // share one canonical Android name; resolve to the first modeled
        // entry so the result is deterministic.
        ALL_PERMISSIONS
            .into_iter()
            .find(|permission| permission.android_name() == name)
    }
}

/// All known permissions, used to seed the default policy table and to
/// resolve canonical permission names. The order is fixed; ambiguous canonical
/// names resolve to the first matching entry.
const ALL_PERMISSIONS: [Permission; 32] = [
    Permission::Camera,
    Permission::Microphone,
    Permission::Location,
    Permission::FineLocation,
    Permission::CoarseLocation,
    Permission::ReadContacts,
    Permission::WriteContacts,
    Permission::ReadCallLog,
    Permission::WriteCallLog,
    Permission::ReadSms,
    Permission::SendSms,
    Permission::ReceiveSms,
    Permission::ReadExternalStorage,
    Permission::WriteExternalStorage,
    Permission::ReadMediaImages,
    Permission::ReadMediaVideo,
    Permission::ReadMediaAudio,
    Permission::RecordAudio,
    Permission::BodySensors,
    Permission::Phone,
    Permission::Calendar,
    Permission::Contacts,
    Permission::WaylandSurface,
    Permission::WaylandInput,
    Permission::ClipboardAccess,
    Permission::NotificationAccess,
    Permission::AudioPlayback,
    Permission::AudioCapture,
    Permission::NetworkAccess,
    Permission::BluetoothAccess,
    Permission::UsbAccess,
    Permission::VpnAccess,
];

/// All known permissions, used to seed the default policy table.
fn all_permissions() -> Vec<Permission> {
    ALL_PERMISSIONS.to_vec()
}

/// Resolve the default storage location for persisted permission state from
/// explicit environment values.
///
/// Uses `$XDG_STATE_HOME`, then `$XDG_DATA_HOME`, then `$HOME/.local/state`,
/// storing state under a dedicated `marklinux-mai/` directory. All candidate
/// environment variables must be non-empty absolute paths. Fails closed with
/// [`SecurityError::ConfigError`] if none is valid — never falls back to `.`.
fn resolve_default_storage_path_from(
    xdg_state_home: Option<OsString>,
    xdg_data_home: Option<OsString>,
    home: Option<OsString>,
) -> SecurityResult<PathBuf> {
    let valid_abs = |value: Option<OsString>| -> Option<PathBuf> {
        let v = value?;
        if v.is_empty() {
            return None;
        }
        let path = PathBuf::from(v);
        if path.is_absolute() { Some(path) } else { None }
    };

    let dir = if let Some(state_home) = valid_abs(xdg_state_home) {
        state_home.join("marklinux-mai")
    } else if let Some(data_home) = valid_abs(xdg_data_home) {
        data_home.join("marklinux-mai")
    } else if let Some(home_dir) = valid_abs(home) {
        home_dir.join(".local").join("state").join("marklinux-mai")
    } else {
        return Err(SecurityError::ConfigError(
            "Cannot determine permission storage path: none of XDG_STATE_HOME, \
             XDG_DATA_HOME, or HOME is set to a valid absolute path"
                .to_string(),
        ));
    };

    Ok(dir.join("permissions.json"))
}

/// Default storage location for the persisted permission state.
fn default_storage_path() -> SecurityResult<PathBuf> {
    resolve_default_storage_path_from(
        std::env::var_os("XDG_STATE_HOME"),
        std::env::var_os("XDG_DATA_HOME"),
        std::env::var_os("HOME"),
    )
}

/// Validate that the parent directory of `path` is a real directory (never a
/// symlink) and enforce owner-only permissions (`0700`). When
/// `create_parent_dir` is `true`, creates the directory with mode `0700` if it
/// does not exist yet; otherwise fails closed when missing.
fn prepare_secure_parent_dir(path: &Path, create_parent_dir: bool) -> std::io::Result<()> {
    if path.as_os_str().is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "permission storage path is empty",
        ));
    }

    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "permission storage path {} has no parent directory",
                    path.display()
                ),
            )
        })?;

    match std::fs::symlink_metadata(parent) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!(
                        "refusing to use symlink parent directory {}",
                        parent.display()
                    ),
                ));
            }
            if !meta.is_dir() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!(
                        "permission storage parent {} is not a directory",
                        parent.display()
                    ),
                ));
            }
            if (meta.permissions().mode() & 0o777) != SECURE_DIR_MODE {
                std::fs::set_permissions(parent, std::fs::Permissions::from_mode(SECURE_DIR_MODE))?;
            }
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && create_parent_dir => {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(SECURE_DIR_MODE)
                .create(parent)?;
            let meta = std::fs::symlink_metadata(parent)?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!(
                        "permission storage parent {} is not a real directory",
                        parent.display()
                    ),
                ));
            }
            std::fs::set_permissions(parent, std::fs::Permissions::from_mode(SECURE_DIR_MODE))?;
            Ok(())
        }
        Err(error) => Err(error),
    }
}

/// Read a permission state file safely with `O_NOFOLLOW`, rejecting symlinks
/// and non-regular files. Returns `Ok(None)` if the file or parent directory
/// does not exist.
async fn read_secure_state_file(path: &Path) -> SecurityResult<Option<Vec<u8>>> {
    if path.as_os_str().is_empty() {
        return Err(SecurityError::PersistenceError(
            "permission storage path is empty".to_string(),
        ));
    }
    let read_path = path.to_path_buf();
    tokio::task::spawn_blocking(move || -> SecurityResult<Option<Vec<u8>>> {
        if let Some(parent) = read_path.parent()
            && !parent.as_os_str().is_empty()
        {
            match std::fs::symlink_metadata(parent) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    return Err(SecurityError::PersistenceError(format!(
                        "refusing to traverse symlink parent directory {}",
                        parent.display()
                    )));
                }
                Ok(meta) if !meta.is_dir() => {
                    return Err(SecurityError::PersistenceError(format!(
                        "permission storage parent {} is not a directory",
                        parent.display()
                    )));
                }
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(error) => return Err(error.into()),
            }
        }

        let mut file = match std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&read_path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) if error.raw_os_error() == Some(libc::ELOOP) => {
                return Err(SecurityError::PersistenceError(format!(
                    "refusing to follow symlink at permission state file {}",
                    read_path.display()
                )));
            }
            Err(error) => return Err(error.into()),
        };

        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(SecurityError::PersistenceError(format!(
                "permission state path {} is not a regular file",
                read_path.display()
            )));
        }

        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        Ok(Some(data))
    })
    .await
    .map_err(|error| {
        SecurityError::PersistenceError(format!(
            "permission read task for {} failed: {error}",
            path.display()
        ))
    })?
}

/// Reject an existing symlink or non-regular file at the target permission
/// state path before replacing it via atomic rename.
async fn verify_target_not_symlink(path: &Path) -> SecurityResult<()> {
    match tokio::fs::symlink_metadata(path).await {
        Ok(meta) if meta.file_type().is_symlink() => Err(SecurityError::PersistenceError(format!(
            "refusing to overwrite symlink at permission state file {}",
            path.display()
        ))),
        Ok(meta) if !meta.is_file() => Err(SecurityError::PersistenceError(format!(
            "refusing to overwrite non-regular file at permission state path {}",
            path.display()
        ))),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(SecurityError::PersistenceError(format!(
            "failed to inspect permission state file {}: {error}",
            path.display()
        ))),
    }
}

/// Permission state for an app
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionState {
    pub permission: Permission,
    pub granted: bool,
    pub flags: PermissionFlags,
}

/// Permission flags
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
pub struct PermissionFlags {
    pub user_set: bool,
    pub user_fixed: bool,
    pub review_required: bool,
    pub one_time: bool,
    pub auto_revoke: bool,
}

/// Snapshot of the permission manager state as persisted to disk.
#[derive(Debug, Serialize, Deserialize)]
struct PersistedPermissions {
    app_permissions: HashMap<String, HashMap<Permission, PermissionState>>,
    default_policies: HashMap<Permission, PermissionPolicy>,
}

/// Permission manager
///
/// Mutations are serialized inside one process by `persist_lock` and across
/// processes by an advisory OS lock on a sidecar `.lock` file. A mutation
/// reloads the persisted snapshot under that lock before applying its change,
/// so one writer never overwrites decisions committed by another writer with a
/// stale in-memory map.
///
/// Reads are served from the in-memory cache and do not take the file lock.
/// Call [`PermissionManager::load`] to observe decisions committed by another
/// process after this manager last loaded or mutated.
pub struct PermissionManager {
    app_permissions: Arc<RwLock<HashMap<String, HashMap<Permission, PermissionState>>>>,
    default_policies: Arc<RwLock<HashMap<Permission, PermissionPolicy>>>,
    path: PathBuf,
    /// Whether this manager owns its dedicated parent directory and should
    /// create it with mode `0700` on first write.
    create_parent_dir: bool,
    /// Serializes mutation+save pairs so a failed save always rolls back to
    /// the last successfully persisted snapshot; without it a concurrent
    /// writer could persist a mutation that another call then rolls back.
    persist_lock: tokio::sync::Mutex<()>,
    /// Test-only hook: make the next save fail deterministically.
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

/// Permission policy for default behavior
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionPolicy {
    pub default_granted: bool,
    pub requires_user_consent: bool,
    pub can_be_revoked: bool,
    pub auto_revoke_timeout: Option<std::time::Duration>,
}

impl Default for PermissionPolicy {
    fn default() -> Self {
        Self {
            default_granted: false,
            requires_user_consent: true,
            can_be_revoked: true,
            auto_revoke_timeout: None,
        }
    }
}

/// Describes how to undo one in-memory permission mutation if persistence does
/// not reach the commit point (the atomic rename).
enum PermissionUndo {
    SetAppPermission {
        app_id: String,
        permission: Permission,
        previous: Option<PermissionState>,
    },
    RemoveApp {
        app_id: String,
        removed: Option<HashMap<Permission, PermissionState>>,
    },
    SetPolicy {
        permission: Permission,
        previous: Option<PermissionPolicy>,
    },
}

impl PermissionUndo {
    fn apply(self, manager: &PermissionManager) {
        match self {
            PermissionUndo::SetAppPermission {
                app_id,
                permission,
                previous,
            } => {
                let mut apps = manager
                    .app_permissions
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                match previous {
                    Some(state) => {
                        if let Some(app) = apps.get_mut(&app_id) {
                            app.insert(permission, state);
                        }
                    }
                    None => {
                        if let Some(app) = apps.get_mut(&app_id) {
                            app.remove(&permission);
                            if app.is_empty() {
                                apps.remove(&app_id);
                            }
                        }
                    }
                }
            }
            PermissionUndo::RemoveApp { app_id, removed } => {
                if let Some(removed) = removed {
                    manager
                        .app_permissions
                        .write()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .insert(app_id, removed);
                }
            }
            PermissionUndo::SetPolicy {
                permission,
                previous,
            } => {
                let mut policies = manager
                    .default_policies
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                match previous {
                    Some(policy) => {
                        policies.insert(permission, policy);
                    }
                    None => {
                        policies.remove(&permission);
                    }
                }
            }
        }
    }
}

/// Roll back a permission mutation when the save future is dropped before the
/// commit point (cancellation), or when the save fails before the rename.
///
/// Cancellation can only happen at an await point inside `save_snapshot`, and
/// no in-memory lock guard is held across those points, so acquiring the write
/// lock here cannot deadlock against the cancelled future itself. The critical
/// section is tiny and lock holders never await while holding it.
struct PermissionPersistGuard<'a> {
    manager: &'a PermissionManager,
    undo: Option<PermissionUndo>,
    committed: &'a AtomicBool,
    armed: bool,
}

impl<'a> PermissionPersistGuard<'a> {
    fn new(
        manager: &'a PermissionManager,
        undo: PermissionUndo,
        committed: &'a AtomicBool,
    ) -> Self {
        Self {
            manager,
            undo: Some(undo),
            committed,
            armed: true,
        }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for PermissionPersistGuard<'_> {
    fn drop(&mut self) {
        if !self.armed || self.committed.load(Ordering::SeqCst) {
            return;
        }
        if let Some(undo) = self.undo.take() {
            undo.apply(self.manager);
        }
    }
}

/// OS-level advisory lock guarding one permissions file across processes.
///
/// The lock is a sidecar file (`permissions.lock`) that is never renamed, so
/// the lock is not tied to the inode that `save_snapshot` replaces. Dropping
/// the handle releases the lock. `std::fs::File::lock` is stable in Rust 1.89
/// and needs no extra dependency.
struct PermissionFileLock {
    file: Option<std::fs::File>,
}

impl Drop for PermissionFileLock {
    fn drop(&mut self) {
        if let Some(file) = self.file.take() {
            let _ = file.unlock();
        }
    }
}

impl PermissionManager {
    pub fn new() -> SecurityResult<Self> {
        Ok(Self {
            app_permissions: Arc::new(RwLock::new(HashMap::new())),
            default_policies: Arc::new(RwLock::new(HashMap::new())),
            path: default_storage_path()?,
            create_parent_dir: true,
            persist_lock: tokio::sync::Mutex::new(()),
            #[cfg(test)]
            fail_next_save: AtomicBool::new(false),
            #[cfg(test)]
            fail_parent_sync: AtomicBool::new(false),
            #[cfg(test)]
            pause_before_commit: std::sync::Mutex::new(None),
            #[cfg(test)]
            pause_after_commit: std::sync::Mutex::new(None),
        })
    }

    /// Create a manager that persists to the given path (the caller is
    /// responsible for ensuring the parent directory exists).
    pub fn with_storage_path(path: PathBuf) -> SecurityResult<Self> {
        if path.as_os_str().is_empty() {
            return Err(SecurityError::ConfigError(
                "Permission storage path must not be empty".to_string(),
            ));
        }
        Ok(Self {
            app_permissions: Arc::new(RwLock::new(HashMap::new())),
            default_policies: Arc::new(RwLock::new(HashMap::new())),
            path,
            create_parent_dir: false,
            persist_lock: tokio::sync::Mutex::new(()),
            #[cfg(test)]
            fail_next_save: AtomicBool::new(false),
            #[cfg(test)]
            fail_parent_sync: AtomicBool::new(false),
            #[cfg(test)]
            pause_before_commit: std::sync::Mutex::new(None),
            #[cfg(test)]
            pause_after_commit: std::sync::Mutex::new(None),
        })
    }

    /// Create a manager that persists to the given path and creates its
    /// dedicated parent directory with mode `0700` on first write.
    pub fn with_managed_storage_path(path: PathBuf) -> SecurityResult<Self> {
        if path.as_os_str().is_empty() {
            return Err(SecurityError::ConfigError(
                "Permission storage path must not be empty".to_string(),
            ));
        }
        Ok(Self {
            app_permissions: Arc::new(RwLock::new(HashMap::new())),
            default_policies: Arc::new(RwLock::new(HashMap::new())),
            path,
            create_parent_dir: true,
            persist_lock: tokio::sync::Mutex::new(()),
            #[cfg(test)]
            fail_next_save: AtomicBool::new(false),
            #[cfg(test)]
            fail_parent_sync: AtomicBool::new(false),
            #[cfg(test)]
            pause_before_commit: std::sync::Mutex::new(None),
            #[cfg(test)]
            pause_after_commit: std::sync::Mutex::new(None),
        })
    }

    fn from_empty() -> Self {
        // Never fall back to `.`; if no valid XDG/HOME path is configured,
        // keep an empty path that fails closed on any persistence operation.
        let (path, create_parent_dir) = match default_storage_path() {
            Ok(p) => (p, true),
            Err(_) => (PathBuf::new(), false),
        };
        Self {
            app_permissions: Arc::new(RwLock::new(HashMap::new())),
            default_policies: Arc::new(RwLock::new(HashMap::new())),
            path,
            create_parent_dir,
            persist_lock: tokio::sync::Mutex::new(()),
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

    pub async fn initialize(&self) -> SecurityResult<()> {
        // Hold the persist lock across the load and default seeding so a
        // concurrent mutation cannot interleave between them.
        let _persist = self.persist_lock.lock().await;

        // Restore persisted state (if any) before applying defaults.
        self.load_snapshot().await?;

        // Seed an explicit policy for every known permission so that the
        // classification cannot drift apart.
        let mut policies = self.default_policies.write().unwrap();
        for perm in all_permissions() {
            policies
                .entry(perm)
                .or_insert_with(|| Self::default_policy(perm));
        }

        Ok(())
    }

    /// Begin a mutation: take the in-process persist lock, take the
    /// cross-process file lock, and reload the persisted snapshot so a write
    /// from another process is never overwritten by a stale in-memory map.
    ///
    /// Lock order is always `persist_lock` then the file lock; no path takes
    /// them in the opposite order, so the two cannot deadlock against each
    /// other.
    async fn begin_mutation(
        &self,
    ) -> SecurityResult<(tokio::sync::MutexGuard<'_, ()>, PermissionFileLock)> {
        let persist = self.persist_lock.lock().await;
        let file_lock = self.acquire_file_lock().await?;
        self.reload_for_mutation().await?;
        Ok((persist, file_lock))
    }

    /// Acquire the cross-process advisory lock for this permissions file.
    ///
    /// Enforces `0700` on the parent directory (refusing symlinks) and opens
    /// the sidecar `.lock` file with `O_NOFOLLOW | O_CLOEXEC` and mode `0600`.
    async fn acquire_file_lock(&self) -> SecurityResult<PermissionFileLock> {
        if self.path.as_os_str().is_empty() {
            return Err(SecurityError::PersistenceError(
                "could not acquire permission lock: storage path is not configured".to_string(),
            ));
        }
        let state_path = self.path.clone();
        let lock_path = self.path.with_extension("lock");
        let open_path = lock_path.clone();
        let create_parent_dir = self.create_parent_dir;
        let file = tokio::task::spawn_blocking(move || -> std::io::Result<std::fs::File> {
            prepare_secure_parent_dir(&state_path, create_parent_dir)?;
            let file = std::fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .mode(SECURE_FILE_MODE)
                .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .open(&open_path)?;
            let meta = file.metadata()?;
            if !meta.is_file() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!(
                        "permission lock path {} is not a regular file",
                        open_path.display()
                    ),
                ));
            }
            if (meta.permissions().mode() & 0o777) != SECURE_FILE_MODE {
                file.set_permissions(std::fs::Permissions::from_mode(SECURE_FILE_MODE))?;
            }
            file.lock()?;
            Ok(file)
        })
        .await
        .map_err(|error| {
            SecurityError::PersistenceError(format!(
                "permission lock task for {} failed: {error}",
                lock_path.display()
            ))
        })?
        .map_err(|error| {
            SecurityError::PersistenceError(format!(
                "could not acquire permission lock {}: {error}",
                lock_path.display()
            ))
        })?;

        Ok(PermissionFileLock { file: Some(file) })
    }

    /// Reload the persisted snapshot while preparing a mutation.
    ///
    /// App permissions are replaced wholesale: every committed mutation
    /// persists immediately, so a value that exists only in memory was rolled
    /// back or belongs to the in-flight mutation that `persist_lock`
    /// serializes. Default policies are merged instead, keeping the
    /// least-privilege defaults seeded by [`PermissionManager::initialize`]
    /// when the persisted file does not contain them. A missing file leaves
    /// the current state untouched.
    async fn reload_for_mutation(&self) -> SecurityResult<()> {
        let Some(data) = read_secure_state_file(&self.path).await? else {
            return Ok(());
        };
        let persisted: PersistedPermissions =
            serde_json::from_slice(&data).map_err(SecurityError::SerializationError)?;
        *self.app_permissions.write().unwrap() = persisted.app_permissions;
        self.default_policies
            .write()
            .unwrap()
            .extend(persisted.default_policies);
        Ok(())
    }

    /// Default policy for a permission under the least-privilege policy:
    /// only NetworkAccess and AudioPlayback are granted by default;
    /// everything else requires explicit user consent.
    fn default_policy(perm: Permission) -> PermissionPolicy {
        let default_granted = matches!(perm, Permission::NetworkAccess | Permission::AudioPlayback);
        PermissionPolicy {
            default_granted,
            requires_user_consent: !default_granted,
            can_be_revoked: true,
            auto_revoke_timeout: if default_granted {
                None
            } else {
                Some(std::time::Duration::from_secs(90 * 24 * 60 * 60)) // 90 days
            },
        }
    }

    /// Persist the current permission state to disk atomically.
    ///
    /// The state is written to a temporary file, synced, renamed over the
    /// destination and the parent directory is synced, so a crash cannot
    /// leave a partially written state file.
    ///
    /// This writes the whole in-memory snapshot and does not merge state
    /// committed by another process; prefer [`PermissionManager::grant_permission`]
    /// and the other mutation methods, which reload under the file lock before
    /// writing.
    pub async fn save(&self) -> SecurityResult<()> {
        let _persist = self.persist_lock.lock().await;
        let _file_lock = self.acquire_file_lock().await?;
        // No in-memory mutation precedes this save, so cancellation needs no
        // rollback; the flag still records whether the rename committed.
        let committed = AtomicBool::new(false);
        self.save_snapshot(&committed).await
    }

    /// Write the current state without taking the persist lock.
    ///
    /// Callers must already hold [`PermissionManager::persist_lock`]; this
    /// keeps the mutation, the snapshot and the rollback one critical
    /// section. `committed` is set synchronously immediately after the atomic
    /// rename succeeds so a rollback guard can distinguish "nothing was
    /// written" from "the new snapshot is on disk".
    async fn save_snapshot(&self, committed: &AtomicBool) -> SecurityResult<()> {
        // Deterministic test hook (F.12): fail before any disk write.
        #[cfg(test)]
        if self.fail_next_save.swap(false, Ordering::SeqCst) {
            return Err(SecurityError::PersistenceError(
                "injected permission save failure (test hook)".to_string(),
            ));
        }

        // Deterministic test hook (F.13): pause before the rename so a test
        // can cancel the save future at a known pre-commit point.
        #[cfg(test)]
        {
            let hook = self
                .pause_before_commit
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            if let Some((entered, release)) = hook {
                entered.notify_one();
                release.notified().await;
            }
        }

        let app_permissions = self.app_permissions.read().unwrap().clone();
        let default_policies = self.default_policies.read().unwrap().clone();
        let persisted = PersistedPermissions {
            app_permissions,
            default_policies,
        };
        let data = serde_json::to_vec_pretty(&persisted).map_err(|error| {
            SecurityError::PersistenceError(format!(
                "failed to serialize permission state: {error}"
            ))
        })?;

        let path = self.path.clone();
        let parent_check_path = path.clone();
        let create_parent_dir = self.create_parent_dir;
        tokio::task::spawn_blocking(move || {
            prepare_secure_parent_dir(&parent_check_path, create_parent_dir)
        })
        .await
        .map_err(|error| {
            SecurityError::PersistenceError(format!(
                "permission directory preparation task for {} failed: {error}",
                path.display()
            ))
        })?
        .map_err(|error| {
            SecurityError::PersistenceError(format!(
                "failed to prepare secure permission directory for {}: {error}",
                path.display()
            ))
        })?;

        // Refuse to overwrite a symlink or non-regular file at the target path.
        verify_target_not_symlink(&path).await?;

        let temp_path = path.with_extension("tmp");
        {
            let mut file = tokio::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(SECURE_FILE_MODE)
                .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .open(&temp_path)
                .await
                .map_err(|error| {
                    SecurityError::PersistenceError(format!(
                        "failed to open temporary permission file {}: {error}",
                        temp_path.display()
                    ))
                })?;
            let meta = file.metadata().await.map_err(|error| {
                SecurityError::PersistenceError(format!(
                    "failed to stat temporary permission file {}: {error}",
                    temp_path.display()
                ))
            })?;
            if !meta.is_file() {
                return Err(SecurityError::PersistenceError(format!(
                    "temporary permission path {} is not a regular file",
                    temp_path.display()
                )));
            }
            file.set_permissions(std::fs::Permissions::from_mode(SECURE_FILE_MODE))
                .await
                .map_err(|error| {
                    SecurityError::PersistenceError(format!(
                        "failed to enforce 0600 permissions on temporary permission file {}: {error}",
                        temp_path.display()
                    ))
                })?;
            AsyncWriteExt::write_all(&mut file, &data)
                .await
                .map_err(|error| {
                    SecurityError::PersistenceError(format!(
                        "failed to write temporary permission file {}: {error}",
                        temp_path.display()
                    ))
                })?;
            file.sync_all().await.map_err(|error| {
                SecurityError::PersistenceError(format!(
                    "failed to sync temporary permission file {}: {error}",
                    temp_path.display()
                ))
            })?;
        }

        // Re-check right before rename so a symlink swapped in mid-write is rejected.
        verify_target_not_symlink(&path).await?;

        // Atomic rename: the commit point.
        tokio::fs::rename(&temp_path, &path)
            .await
            .map_err(|error| {
                SecurityError::PersistenceError(format!(
                    "failed to rename temporary permission file {} to {}: {error}",
                    temp_path.display(),
                    path.display()
                ))
            })?;
        committed.store(true, Ordering::SeqCst);

        // Deterministic test hook (F.13): pause after the rename so a test
        // can cancel the save future at a known post-commit point.
        #[cfg(test)]
        {
            let hook = self
                .pause_after_commit
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            if let Some((entered, release)) = hook {
                entered.notify_one();
                release.notified().await;
            }
        }

        // The rename is the commit point: the new state is visible on disk.
        // A parent-directory sync failure after this point is a distinct
        // post-commit error: the in-memory state is kept because it matches
        // disk, and callers are told durability is uncertain.
        #[cfg(test)]
        if self.fail_parent_sync.swap(false, Ordering::SeqCst) {
            return Err(SecurityError::PersistenceCommittedAfterError {
                path: path.display().to_string(),
                reason: "injected parent-directory sync failure (test hook)".to_string(),
            });
        }

        if let Some(parent) = path.parent() {
            let sync_result = match tokio::fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY | libc::O_CLOEXEC)
                .open(parent)
                .await
            {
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
            if let Err(reason) = sync_result {
                return Err(SecurityError::PersistenceCommittedAfterError {
                    path: path.display().to_string(),
                    reason,
                });
            }
        }
        Ok(())
    }

    /// Load persisted permission state from the storage path.
    ///
    /// A missing file is not an error: the manager keeps whatever state it
    /// has and defaults are seeded by [`PermissionManager::initialize`].
    pub async fn load(&self) -> SecurityResult<()> {
        let _persist = self.persist_lock.lock().await;
        self.load_snapshot().await
    }

    /// Replace the in-memory state from disk without taking the persist lock.
    ///
    /// Callers must already hold [`PermissionManager::persist_lock`].
    async fn load_snapshot(&self) -> SecurityResult<()> {
        let Some(data) = read_secure_state_file(&self.path).await? else {
            return Ok(());
        };
        let persisted: PersistedPermissions =
            serde_json::from_slice(&data).map_err(SecurityError::SerializationError)?;
        *self.app_permissions.write().unwrap() = persisted.app_permissions;
        *self.default_policies.write().unwrap() = persisted.default_policies;
        Ok(())
    }

    /// Check if an app has a permission granted
    pub async fn check_permission(
        &self,
        app_id: &str,
        permission: Permission,
    ) -> SecurityResult<bool> {
        let perms = self.app_permissions.read().unwrap();
        Ok(perms
            .get(app_id)
            .and_then(|p| p.get(&permission))
            .map(|s| s.granted)
            .unwrap_or_else(|| self.get_default_policy(permission).default_granted))
    }

    /// Grant a permission to an app
    pub async fn grant_permission(
        &self,
        app_id: &str,
        permission: Permission,
    ) -> SecurityResult<()> {
        let (_persist, _file_lock) = self.begin_mutation().await?;
        let previous = {
            let mut perms = self.app_permissions.write().unwrap();
            let entry = perms.entry(app_id.to_string()).or_default();
            let previous = entry.get(&permission).cloned();
            entry.insert(
                permission,
                PermissionState {
                    permission,
                    granted: true,
                    flags: PermissionFlags {
                        user_set: true,
                        ..Default::default()
                    },
                },
            );
            previous
        };

        let committed = AtomicBool::new(false);
        let mut guard = PermissionPersistGuard::new(
            self,
            PermissionUndo::SetAppPermission {
                app_id: app_id.to_string(),
                permission,
                previous,
            },
            &committed,
        );
        if let Err(error) = self.save_snapshot(&committed).await {
            drop(guard);
            return Err(error);
        }
        guard.disarm();
        info!("Granted permission {:?} to app {}", permission, app_id);
        Ok(())
    }

    /// Revoke a permission from an app.
    ///
    /// Revocation is recorded as an explicit per-app decision so it also
    /// takes effect for permissions that are default-granted.
    pub async fn revoke_permission(
        &self,
        app_id: &str,
        permission: Permission,
    ) -> SecurityResult<()> {
        let (_persist, _file_lock) = self.begin_mutation().await?;
        let previous = {
            let mut perms = self.app_permissions.write().unwrap();
            let entry = perms.entry(app_id.to_string()).or_default();
            let previous = entry.get(&permission).cloned();
            // Ensure an explicit per-app decision exists so revocation of a
            // default grant is recorded.
            let state = entry.entry(permission).or_insert_with(|| PermissionState {
                permission,
                granted: true,
                flags: PermissionFlags {
                    user_set: false,
                    ..Default::default()
                },
            });
            state.granted = false;
            state.flags.user_set = true;
            previous
        };

        let committed = AtomicBool::new(false);
        let mut guard = PermissionPersistGuard::new(
            self,
            PermissionUndo::SetAppPermission {
                app_id: app_id.to_string(),
                permission,
                previous,
            },
            &committed,
        );
        if let Err(error) = self.save_snapshot(&committed).await {
            drop(guard);
            return Err(error);
        }
        guard.disarm();
        info!("Revoked permission {:?} from app {}", permission, app_id);
        Ok(())
    }

    /// Get all permissions for an app
    pub async fn get_app_permissions(&self, app_id: &str) -> SecurityResult<Vec<PermissionState>> {
        let perms = self.app_permissions.read().unwrap();
        Ok(perms
            .get(app_id)
            .map(|p| p.values().cloned().collect())
            .unwrap_or_default())
    }

    /// Set permission with flags
    pub async fn set_permission(
        &self,
        app_id: &str,
        permission: Permission,
        granted: bool,
        flags: PermissionFlags,
    ) -> SecurityResult<()> {
        let (_persist, _file_lock) = self.begin_mutation().await?;
        let previous = {
            let mut perms = self.app_permissions.write().unwrap();
            let entry = perms.entry(app_id.to_string()).or_default();
            let previous = entry.get(&permission).cloned();
            entry.insert(
                permission,
                PermissionState {
                    permission,
                    granted,
                    flags,
                },
            );
            previous
        };

        let committed = AtomicBool::new(false);
        let mut guard = PermissionPersistGuard::new(
            self,
            PermissionUndo::SetAppPermission {
                app_id: app_id.to_string(),
                permission,
                previous,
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

    /// Get default policy for a permission
    fn get_default_policy(&self, permission: Permission) -> PermissionPolicy {
        self.default_policies
            .read()
            .unwrap()
            .get(&permission)
            .cloned()
            .unwrap_or_default()
    }

    /// Set policy for a permission
    pub async fn set_policy(
        &self,
        permission: Permission,
        policy: PermissionPolicy,
    ) -> SecurityResult<()> {
        let (_persist, _file_lock) = self.begin_mutation().await?;
        let previous = self
            .default_policies
            .read()
            .unwrap()
            .get(&permission)
            .cloned();
        self.default_policies
            .write()
            .unwrap()
            .insert(permission, policy);

        let committed = AtomicBool::new(false);
        let mut guard = PermissionPersistGuard::new(
            self,
            PermissionUndo::SetPolicy {
                permission,
                previous,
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

    /// Revoke all permissions for an app
    pub async fn revoke_all_permissions(&self, app_id: &str) -> SecurityResult<()> {
        let (_persist, _file_lock) = self.begin_mutation().await?;
        let removed = {
            let mut perms = self.app_permissions.write().unwrap();
            perms.remove(app_id)
        };

        let committed = AtomicBool::new(false);
        let mut guard = PermissionPersistGuard::new(
            self,
            PermissionUndo::RemoveApp {
                app_id: app_id.to_string(),
                removed,
            },
            &committed,
        );
        if let Err(error) = self.save_snapshot(&committed).await {
            drop(guard);
            return Err(error);
        }
        guard.disarm();
        info!("Revoked all permissions for app {}", app_id);
        Ok(())
    }

    /// Check if permission is granted by default
    pub fn is_granted_by_default(&self, permission: Permission) -> bool {
        self.default_policies
            .read()
            .unwrap()
            .get(&permission)
            .map(|p| p.default_granted)
            .unwrap_or(false)
    }

    /// Get permissions for an app (as strings)
    pub async fn get_permissions(&self, app_id: &str) -> SecurityResult<Vec<String>> {
        let perms = self.get_app_permissions(app_id).await?;
        Ok(perms
            .into_iter()
            .map(|p| p.permission.android_name().to_string())
            .collect())
    }

    /// Test-only hook: force the next save attempt to fail deterministically.
    #[cfg(test)]
    fn fail_next_save(&self) {
        self.fail_next_save.store(true, Ordering::SeqCst);
    }

    /// Test-only hook: force the next save to fail after the commit point.
    #[cfg(test)]
    fn fail_parent_sync_after_commit(&self) {
        self.fail_parent_sync.store(true, Ordering::SeqCst);
    }

    /// Test-only hook: pause the next save immediately before the rename.
    #[cfg(test)]
    fn pause_next_save_before_commit(
        &self,
    ) -> (Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>) {
        let entered = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        *self
            .pause_before_commit
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some((entered.clone(), release.clone()));
        (entered, release)
    }

    /// Test-only hook: pause the next save immediately after the rename.
    #[cfg(test)]
    fn pause_next_save_after_commit(&self) -> (Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>) {
        let entered = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        *self
            .pause_after_commit
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some((entered.clone(), release.clone()));
        (entered, release)
    }
}

impl Default for PermissionManager {
    fn default() -> Self {
        Self::from_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Regression test for the duplicate `Permission::Location` removal in
    /// `PermissionManager::initialize`.
    #[tokio::test]
    async fn initialize_policies_follow_is_dangerous() {
        let manager = PermissionManager::new().expect("PermissionManager::new");
        manager.initialize().await.expect("initialize");

        let all_perms = [
            Permission::Camera,
            Permission::Microphone,
            Permission::Location,
            Permission::FineLocation,
            Permission::CoarseLocation,
            Permission::ReadContacts,
            Permission::WriteContacts,
            Permission::ReadCallLog,
            Permission::WriteCallLog,
            Permission::ReadSms,
            Permission::SendSms,
            Permission::ReceiveSms,
            Permission::ReadExternalStorage,
            Permission::WriteExternalStorage,
            Permission::ReadMediaImages,
            Permission::ReadMediaVideo,
            Permission::ReadMediaAudio,
            Permission::RecordAudio,
            Permission::BodySensors,
            Permission::Phone,
            Permission::Calendar,
            Permission::Contacts,
            Permission::WaylandSurface,
            Permission::WaylandInput,
            Permission::ClipboardAccess,
            Permission::NotificationAccess,
            Permission::AudioPlayback,
            Permission::AudioCapture,
            Permission::NetworkAccess,
            Permission::BluetoothAccess,
            Permission::UsbAccess,
            Permission::VpnAccess,
        ];

        for perm in all_perms {
            let policy = manager.get_default_policy(perm);
            // Least privilege: only NetworkAccess and AudioPlayback are
            // granted by default; every other permission (dangerous or
            // host-integration) requires explicit user consent.
            let expected_default_granted =
                matches!(perm, Permission::NetworkAccess | Permission::AudioPlayback);
            assert_eq!(
                policy.default_granted, expected_default_granted,
                "{perm:?} has wrong default_granted"
            );
            assert_eq!(
                policy.requires_user_consent, !expected_default_granted,
                "{perm:?} has wrong requires_user_consent"
            );
        }
    }

    /// Permission decisions persist across a manager restart.
    #[tokio::test]
    async fn permission_state_persists_across_restart() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("permissions.json");

        // First manager: grant Camera and revoke NetworkAccess (a
        // default grant).
        let manager = PermissionManager::with_storage_path(path.clone()).expect("manager");
        manager.initialize().await.expect("initialize");
        manager
            .grant_permission("com.example.app", Permission::Camera)
            .await
            .expect("grant camera");
        manager
            .revoke_permission("com.example.app", Permission::NetworkAccess)
            .await
            .expect("revoke network");
        manager
            .revoke_permission("com.example.app", Permission::AudioPlayback)
            .await
            .expect("revoke audio playback");
        manager.save().await.expect("save");

        // Restart: a new manager loads the persisted state.
        let restarted = PermissionManager::with_storage_path(path).expect("restarted manager");
        restarted.initialize().await.expect("restarted initialize");

        let camera = restarted
            .check_permission("com.example.app", Permission::Camera)
            .await
            .expect("check camera");
        assert!(camera, "granted Camera must persist");

        let network = restarted
            .check_permission("com.example.app", Permission::NetworkAccess)
            .await
            .expect("check network");
        assert!(!network, "revoked NetworkAccess must stay revoked");

        let audio = restarted
            .check_permission("com.example.app", Permission::AudioPlayback)
            .await
            .expect("check audio playback");
        assert!(!audio, "revoked AudioPlayback must stay revoked");

        // A different app must not inherit the explicit grant.
        let other = restarted
            .check_permission("com.other.app", Permission::Camera)
            .await
            .expect("check other camera");
        assert!(!other, "Camera must not be default-granted");
    }

    #[test]
    fn permission_names_resolve_fail_closed() {
        assert_eq!(Permission::from_name("camera"), Some(Permission::Camera));
        assert_eq!(
            Permission::from_name("network"),
            Some(Permission::NetworkAccess)
        );
        assert_eq!(
            Permission::from_name("android.permission.CAMERA"),
            Some(Permission::Camera)
        );
        assert_eq!(
            Permission::from_name("org.marklinux.mai.permission.USB"),
            Some(Permission::UsbAccess)
        );

        // Invalid and unsupported names must never map to an unrelated
        // permission (pre-F.11 behavior mapped unknown names to Camera).
        for name in [
            "",
            "Camera",
            "unknown",
            "read_phone_state",
            "android.permission.NOT_A_REAL_PERMISSION",
        ] {
            assert_eq!(Permission::from_name(name), None, "{name} must not resolve");
        }
    }

    #[test]
    fn every_modeled_permission_resolves_from_its_canonical_name() {
        for permission in ALL_PERMISSIONS {
            let resolved = Permission::from_name(permission.android_name())
                .unwrap_or_else(|| panic!("{permission:?} canonical name must resolve"));
            assert_eq!(
                resolved.android_name(),
                permission.android_name(),
                "{permission:?} resolved to a permission with a different Android name"
            );
        }
    }

    #[test]
    fn aliases_resolve_to_the_same_variant_as_their_canonical_name() {
        // Aliases and canonical names must identify the same modeled
        // permission; otherwise grants/checks keyed by variant silently
        // fragment for the same Android permission.
        let pairs = [
            ("camera", "android.permission.CAMERA"),
            ("microphone", "android.permission.RECORD_AUDIO"),
            ("record_audio", "android.permission.RECORD_AUDIO"),
            ("location", "android.permission.ACCESS_FINE_LOCATION"),
            ("fine_location", "android.permission.ACCESS_FINE_LOCATION"),
            (
                "coarse_location",
                "android.permission.ACCESS_COARSE_LOCATION",
            ),
            ("read_contacts", "android.permission.READ_CONTACTS"),
            ("contacts", "android.permission.READ_CONTACTS"),
            ("write_contacts", "android.permission.WRITE_CONTACTS"),
            ("phone", "android.permission.CALL_PHONE"),
            ("calendar", "android.permission.READ_CALENDAR"),
            ("network", "android.permission.INTERNET"),
        ];
        for (alias, canonical) in pairs {
            let from_alias = Permission::from_name(alias);
            let from_canonical = Permission::from_name(canonical);
            assert!(from_alias.is_some(), "{alias} must resolve");
            assert_eq!(
                from_alias, from_canonical,
                "{alias} and {canonical} must resolve to the same variant"
            );
        }

        // Lock the formerly divergent aliases to the first modeled variant
        // for their canonical Android name.
        assert_eq!(
            Permission::from_name("fine_location"),
            Some(Permission::Location)
        );
        assert_eq!(
            Permission::from_name("record_audio"),
            Some(Permission::Microphone)
        );
        assert_eq!(
            Permission::from_name("contacts"),
            Some(Permission::ReadContacts)
        );
    }

    #[tokio::test]
    async fn save_failure_rolls_back_grant_without_touching_the_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("permissions.json");
        let manager = PermissionManager::with_storage_path(path.clone()).expect("manager");
        manager.initialize().await.expect("initialize");
        manager
            .grant_permission("com.example.app", Permission::Camera)
            .await
            .expect("grant camera");
        assert!(
            !path.with_extension("tmp").exists(),
            "successful save must leave no temporary file"
        );

        manager.fail_next_save();
        let error = manager
            .grant_permission("com.example.app", Permission::Microphone)
            .await
            .expect_err("injected save failure must surface");
        assert!(matches!(error, SecurityError::PersistenceError(_)));

        // Memory rolled back to the last persisted state.
        assert!(
            !manager
                .check_permission("com.example.app", Permission::Microphone)
                .await
                .expect("check microphone")
        );

        // The previous durable snapshot is untouched.
        let data = tokio::fs::read(&path).await.expect("read permissions");
        let persisted: PersistedPermissions =
            serde_json::from_slice(&data).expect("parse persisted permissions");
        let saved = persisted
            .app_permissions
            .get("com.example.app")
            .expect("persisted app entry");
        assert!(saved.get(&Permission::Camera).expect("camera").granted);
        assert!(!saved.contains_key(&Permission::Microphone));

        // A later successful save persists the rolled-back state plus the
        // retried mutation.
        manager
            .grant_permission("com.example.app", Permission::Microphone)
            .await
            .expect("grant microphone after failure");

        let restarted = PermissionManager::with_storage_path(path).expect("restarted manager");
        restarted.initialize().await.expect("restarted initialize");
        assert!(
            restarted
                .check_permission("com.example.app", Permission::Camera)
                .await
                .expect("check camera")
        );
        assert!(
            restarted
                .check_permission("com.example.app", Permission::Microphone)
                .await
                .expect("check microphone")
        );
    }

    #[tokio::test]
    async fn save_failure_rolls_back_revoke_of_a_default_grant() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("permissions.json");
        let manager = PermissionManager::with_storage_path(path.clone()).expect("manager");
        manager.initialize().await.expect("initialize");
        assert!(
            manager
                .check_permission("com.example.app", Permission::NetworkAccess)
                .await
                .expect("default network grant")
        );

        manager.fail_next_save();
        let error = manager
            .revoke_permission("com.example.app", Permission::NetworkAccess)
            .await
            .expect_err("injected save failure must surface");
        assert!(matches!(error, SecurityError::PersistenceError(_)));
        assert!(
            manager
                .check_permission("com.example.app", Permission::NetworkAccess)
                .await
                .expect("check network"),
            "failed revoke must not change memory"
        );

        // Restart must not observe a partially applied revocation.
        let restarted = PermissionManager::with_storage_path(path).expect("restarted manager");
        restarted.initialize().await.expect("restarted initialize");
        assert!(
            restarted
                .check_permission("com.example.app", Permission::NetworkAccess)
                .await
                .expect("restarted check network")
        );
    }

    #[tokio::test]
    async fn save_failure_rolls_back_revoke_all() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("permissions.json");
        let manager = PermissionManager::with_storage_path(path.clone()).expect("manager");
        manager.initialize().await.expect("initialize");
        manager
            .grant_permission("com.example.app", Permission::Camera)
            .await
            .expect("grant camera");
        manager
            .grant_permission("com.example.app", Permission::Microphone)
            .await
            .expect("grant microphone");

        manager.fail_next_save();
        let error = manager
            .revoke_all_permissions("com.example.app")
            .await
            .expect_err("injected save failure must surface");
        assert!(matches!(error, SecurityError::PersistenceError(_)));
        assert_eq!(
            manager
                .get_app_permissions("com.example.app")
                .await
                .expect("app permissions")
                .len(),
            2,
            "failed revoke_all must restore every permission"
        );

        let restarted = PermissionManager::with_storage_path(path).expect("restarted manager");
        restarted.initialize().await.expect("restarted initialize");
        assert!(
            restarted
                .check_permission("com.example.app", Permission::Camera)
                .await
                .expect("restarted check camera")
        );
    }

    #[tokio::test]
    async fn save_failure_rolls_back_policy_change() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("permissions.json");
        let manager = PermissionManager::with_storage_path(path.clone()).expect("manager");
        manager.initialize().await.expect("initialize");
        assert!(manager.is_granted_by_default(Permission::NetworkAccess));

        let stricter_policy = PermissionPolicy {
            default_granted: false,
            requires_user_consent: true,
            can_be_revoked: true,
            auto_revoke_timeout: None,
        };
        manager.fail_next_save();
        let error = manager
            .set_policy(Permission::NetworkAccess, stricter_policy)
            .await
            .expect_err("injected save failure must surface");
        assert!(matches!(error, SecurityError::PersistenceError(_)));
        assert!(
            manager.is_granted_by_default(Permission::NetworkAccess),
            "failed policy save must roll back the in-memory policy"
        );

        let restarted = PermissionManager::with_storage_path(path).expect("restarted manager");
        restarted.initialize().await.expect("restarted initialize");
        assert!(restarted.is_granted_by_default(Permission::NetworkAccess));
    }

    #[tokio::test]
    async fn corrupt_permission_file_is_rejected_without_mutating_memory() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("permissions.json");
        let manager = PermissionManager::with_storage_path(path.clone()).expect("manager");
        manager.initialize().await.expect("initialize");
        manager
            .grant_permission("com.example.app", Permission::Camera)
            .await
            .expect("grant camera");

        tokio::fs::write(&path, b"{ this is not valid json")
            .await
            .expect("corrupt file");

        let error = manager
            .load()
            .await
            .expect_err("corrupt file must be rejected");
        assert!(matches!(error, SecurityError::SerializationError(_)));
        assert!(
            manager
                .check_permission("com.example.app", Permission::Camera)
                .await
                .expect("check camera"),
            "failed load must not mutate in-memory state"
        );

        // A fresh manager must fail closed on the corrupt file instead of
        // silently starting from permissive defaults.
        let fresh = PermissionManager::with_storage_path(path).expect("fresh manager");
        let error = fresh
            .initialize()
            .await
            .expect_err("initialize must fail on corrupt persisted state");
        assert!(matches!(error, SecurityError::SerializationError(_)));
    }

    #[tokio::test]
    async fn cancelled_save_before_commit_rolls_back_grant() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("permissions.json");
        let manager =
            Arc::new(PermissionManager::with_storage_path(path.clone()).expect("manager"));
        manager.initialize().await.expect("initialize");
        let (entered, _release) = manager.pause_next_save_before_commit();

        let task_manager = Arc::clone(&manager);
        let task = tokio::spawn(async move {
            task_manager
                .grant_permission("com.example.app", Permission::Camera)
                .await
        });

        entered.notified().await;
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());

        assert!(
            !manager
                .check_permission("com.example.app", Permission::Camera)
                .await
                .expect("check camera"),
            "a pre-commit cancellation must roll the grant back"
        );

        let restarted = PermissionManager::with_storage_path(path).expect("restarted manager");
        restarted.initialize().await.expect("restarted initialize");
        assert!(
            !restarted
                .check_permission("com.example.app", Permission::Camera)
                .await
                .expect("restarted check camera"),
            "a pre-commit cancellation must not be visible after restart"
        );
    }

    #[tokio::test]
    async fn cancelled_save_before_commit_rolls_back_revoke_all() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("permissions.json");
        let manager =
            Arc::new(PermissionManager::with_storage_path(path.clone()).expect("manager"));
        manager.initialize().await.expect("initialize");
        manager
            .grant_permission("com.example.app", Permission::Camera)
            .await
            .expect("grant camera");

        let (entered, _release) = manager.pause_next_save_before_commit();
        let task_manager = Arc::clone(&manager);
        let task =
            tokio::spawn(
                async move { task_manager.revoke_all_permissions("com.example.app").await },
            );

        entered.notified().await;
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());

        assert_eq!(
            manager
                .get_app_permissions("com.example.app")
                .await
                .expect("app permissions")
                .len(),
            1,
            "a pre-commit cancellation must restore every revoked permission"
        );

        let restarted = PermissionManager::with_storage_path(path).expect("restarted manager");
        restarted.initialize().await.expect("restarted initialize");
        assert!(
            restarted
                .check_permission("com.example.app", Permission::Camera)
                .await
                .expect("restarted check camera")
        );
    }

    #[tokio::test]
    async fn cancelled_save_after_commit_keeps_the_grant() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("permissions.json");
        let manager =
            Arc::new(PermissionManager::with_storage_path(path.clone()).expect("manager"));
        manager.initialize().await.expect("initialize");
        let (entered, _release) = manager.pause_next_save_after_commit();

        let task_manager = Arc::clone(&manager);
        let task = tokio::spawn(async move {
            task_manager
                .grant_permission("com.example.app", Permission::Camera)
                .await
        });

        entered.notified().await;
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());

        assert!(
            manager
                .check_permission("com.example.app", Permission::Camera)
                .await
                .expect("check camera"),
            "a post-commit cancellation must keep the committed grant"
        );

        let restarted = PermissionManager::with_storage_path(path).expect("restarted manager");
        restarted.initialize().await.expect("restarted initialize");
        assert!(
            restarted
                .check_permission("com.example.app", Permission::Camera)
                .await
                .expect("restarted check camera"),
            "a post-commit cancellation must already be durable"
        );
    }

    #[tokio::test]
    async fn post_commit_durability_error_is_distinct_and_keeps_state() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("permissions.json");
        let manager = PermissionManager::with_storage_path(path.clone()).expect("manager");
        manager.initialize().await.expect("initialize");

        manager.fail_parent_sync_after_commit();
        let error = manager
            .grant_permission("com.example.app", Permission::Camera)
            .await
            .expect_err("injected post-commit failure must surface");

        match &error {
            SecurityError::PersistenceCommittedAfterError { path, reason } => {
                assert!(path.contains("permissions.json"), "path: {path}");
                assert!(reason.contains("test hook"), "reason: {reason}");
            }
            other => panic!("expected a committed-after-error, got {other:?}"),
        }

        // The rename committed, so memory and disk must both keep the grant.
        assert!(
            manager
                .check_permission("com.example.app", Permission::Camera)
                .await
                .expect("check camera")
        );
        let restarted = PermissionManager::with_storage_path(path).expect("restarted manager");
        restarted.initialize().await.expect("restarted initialize");
        assert!(
            restarted
                .check_permission("com.example.app", Permission::Camera)
                .await
                .expect("restarted check camera")
        );
    }

    #[tokio::test]
    async fn pre_commit_io_error_is_a_persistence_failure_with_context() {
        let dir = tempfile::tempdir().expect("tempdir");
        // The parent directory does not exist, so the cross-process lock file
        // cannot be opened and the mutation stops before any state change.
        let path = dir.path().join("missing").join("permissions.json");
        let manager = PermissionManager::with_storage_path(path).expect("manager");
        manager.initialize().await.expect("initialize");

        let error = manager
            .grant_permission("com.example.app", Permission::Camera)
            .await
            .expect_err("missing parent directory must fail the save");

        match &error {
            SecurityError::PersistenceError(message) => {
                assert!(
                    message.contains("could not acquire permission lock"),
                    "unexpected message: {message}"
                );
                assert!(
                    message.contains("permissions.lock"),
                    "the failing path must be preserved: {message}"
                );
            }
            other => panic!("expected a pre-commit persistence failure, got {other:?}"),
        }
        assert!(
            !manager
                .check_permission("com.example.app", Permission::Camera)
                .await
                .expect("check camera"),
            "a pre-commit I/O failure must roll the grant back"
        );
    }

    /// A stale in-memory snapshot must never overwrite a decision committed by
    /// another manager. Both mutations reload the persisted state under the
    /// cross-process lock before writing.
    #[tokio::test]
    async fn mutations_from_two_managers_do_not_lose_updates() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("permissions.json");
        let first = PermissionManager::with_storage_path(path.clone()).expect("first manager");
        let second = PermissionManager::with_storage_path(path.clone()).expect("second manager");
        first.initialize().await.expect("first initialize");
        second.initialize().await.expect("second initialize");

        let (first_result, second_result) = tokio::join!(
            first.grant_permission("com.example.one", Permission::Camera),
            second.grant_permission("com.example.two", Permission::Microphone),
        );
        first_result.expect("first grant");
        second_result.expect("second grant");

        // A manager that loads after both mutations sees both decisions; the
        // old behavior persisted only the last writer's snapshot.
        let reloaded =
            PermissionManager::with_storage_path(path.clone()).expect("reloaded manager");
        reloaded.initialize().await.expect("reloaded initialize");
        assert!(
            reloaded
                .check_permission("com.example.one", Permission::Camera)
                .await
                .expect("check camera")
        );
        assert!(
            reloaded
                .check_permission("com.example.two", Permission::Microphone)
                .await
                .expect("check microphone")
        );

        // Reads are served from each manager's cache; an explicit load
        // refreshes it to the latest committed snapshot.
        first.load().await.expect("first load");
        second.load().await.expect("second load");
        for manager in [&first, &second] {
            assert!(
                manager
                    .check_permission("com.example.one", Permission::Camera)
                    .await
                    .expect("check camera")
            );
            assert!(
                manager
                    .check_permission("com.example.two", Permission::Microphone)
                    .await
                    .expect("check microphone")
            );
        }
    }

    /// A mutation must not clobber a corrupt persisted file or apply a
    /// partial in-memory change when the reload fails.
    #[tokio::test]
    async fn corrupt_persisted_state_fails_mutation_closed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("permissions.json");
        let manager = PermissionManager::with_storage_path(path.clone()).expect("manager");
        manager.initialize().await.expect("initialize");
        manager
            .grant_permission("com.example.app", Permission::Camera)
            .await
            .expect("grant camera");

        let corrupt = b"{ this is not valid json".to_vec();
        tokio::fs::write(&path, &corrupt)
            .await
            .expect("corrupt file");

        let stale = PermissionManager::with_storage_path(path.clone()).expect("stale manager");
        let error = stale
            .grant_permission("com.example.app", Permission::Microphone)
            .await
            .expect_err("corrupt persisted state must fail the mutation");
        assert!(matches!(error, SecurityError::SerializationError(_)));
        assert!(
            !stale
                .check_permission("com.example.app", Permission::Microphone)
                .await
                .expect("check microphone"),
            "a failed reload must not leave a partial grant in memory"
        );
        assert_eq!(
            tokio::fs::read(&path).await.expect("read corrupt file"),
            corrupt,
            "a failed reload must not overwrite the corrupt file"
        );
    }

    /// Default-policy updates from two managers must also merge instead of
    /// overwriting each other's persisted policy table.
    #[tokio::test]
    async fn policy_updates_from_two_managers_do_not_lose_updates() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("permissions.json");
        let first = PermissionManager::with_storage_path(path.clone()).expect("first manager");
        let second = PermissionManager::with_storage_path(path.clone()).expect("second manager");
        first.initialize().await.expect("first initialize");
        second.initialize().await.expect("second initialize");

        let restrictive = PermissionPolicy {
            default_granted: false,
            requires_user_consent: true,
            can_be_revoked: true,
            auto_revoke_timeout: None,
        };
        let permissive = PermissionPolicy {
            default_granted: true,
            requires_user_consent: false,
            can_be_revoked: true,
            auto_revoke_timeout: None,
        };

        let (first_result, second_result) = tokio::join!(
            first.set_policy(Permission::Camera, restrictive),
            second.set_policy(Permission::Microphone, permissive),
        );
        first_result.expect("first policy");
        second_result.expect("second policy");

        let reloaded = PermissionManager::with_storage_path(path).expect("reloaded manager");
        reloaded.initialize().await.expect("reloaded initialize");
        assert!(!reloaded.is_granted_by_default(Permission::Camera));
        assert!(reloaded.is_granted_by_default(Permission::Microphone));
    }

    // -----------------------------------------------------------------------
    // Real two-process permission persistence test
    // -----------------------------------------------------------------------

    /// Child-process role for the cross-process test. The parent spawns this
    /// test binary with `--ignored --nocapture cross_process_child`; the child
    /// performs one real grant against the shared permissions file.
    #[test]
    #[ignore]
    fn cross_process_child() {
        let role = std::env::var("MAI_PERM_CHILD_ROLE").expect("role");
        let state = std::env::var("MAI_PERM_CHILD_STATE").expect("state");
        let runtime = tokio::runtime::Runtime::new().expect("runtime");
        runtime.block_on(async move {
            let path = PathBuf::from(state);
            let manager = PermissionManager::with_storage_path(path).expect("manager");
            manager.initialize().await.expect("initialize");
            match role.as_str() {
                "grant-a" => {
                    manager
                        .grant_permission("com.example.a", Permission::Camera)
                        .await
                        .expect("grant camera");
                }
                "grant-b" => {
                    manager
                        .grant_permission("com.example.b", Permission::Microphone)
                        .await
                        .expect("grant microphone");
                }
                other => panic!("unknown child role: {other}"),
            }
        });
    }

    fn wait_for_child(child: &mut std::process::Child) -> std::process::ExitStatus {
        let start = std::time::Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return status,
                Ok(None) => {
                    assert!(
                        start.elapsed() < std::time::Duration::from_secs(30),
                        "cross-process child timed out"
                    );
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(error) => panic!("try_wait failed: {error}"),
            }
        }
    }

    /// Two child processes grant different permissions against the same
    /// permissions file. Neither grant may be lost.
    #[tokio::test]
    async fn cross_process_mutations_do_not_lose_updates() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state_path = dir.path().join("permissions.json");
        let exe = std::env::current_exe().expect("current_exe");

        let mut command_a = std::process::Command::new(&exe);
        command_a
            .args(["--ignored", "--nocapture", "cross_process_child"])
            .env("MAI_PERM_CHILD_ROLE", "grant-a")
            .env(
                "MAI_PERM_CHILD_STATE",
                state_path.to_str().expect("utf8 path"),
            );
        let mut command_b = std::process::Command::new(&exe);
        command_b
            .args(["--ignored", "--nocapture", "cross_process_child"])
            .env("MAI_PERM_CHILD_ROLE", "grant-b")
            .env(
                "MAI_PERM_CHILD_STATE",
                state_path.to_str().expect("utf8 path"),
            );

        let mut child_a = command_a.spawn().expect("spawn child a");
        let mut child_b = command_b.spawn().expect("spawn child b");
        let status_a = wait_for_child(&mut child_a);
        let status_b = wait_for_child(&mut child_b);
        assert!(status_a.success(), "child a failed: {status_a}");
        assert!(status_b.success(), "child b failed: {status_b}");

        // A manager that loads the persisted state must observe both grants.
        let reloaded = PermissionManager::with_storage_path(state_path).expect("reloaded manager");
        reloaded.initialize().await.expect("initialize");
        assert!(
            reloaded
                .check_permission("com.example.a", Permission::Camera)
                .await
                .expect("check camera")
        );
        assert!(
            reloaded
                .check_permission("com.example.b", Permission::Microphone)
                .await
                .expect("check microphone")
        );
    }

    #[test]
    fn default_storage_path_fails_closed_without_valid_env_no_dot_fallback() {
        // Unset env vars must fail closed instead of falling back to `.`.
        let err = resolve_default_storage_path_from(None, None, None)
            .expect_err("unset XDG/HOME must fail closed");
        assert!(matches!(err, SecurityError::ConfigError(_)));

        // Empty or relative values must also fail closed.
        assert!(
            resolve_default_storage_path_from(
                Some(OsString::from("")),
                Some(OsString::from("relative/data")),
                Some(OsString::from(".")),
            )
            .is_err()
        );

        // Precedence: XDG_STATE_HOME > XDG_DATA_HOME > HOME/.local/state.
        assert_eq!(
            resolve_default_storage_path_from(
                Some(OsString::from("/var/state/alice")),
                Some(OsString::from("/var/data/alice")),
                Some(OsString::from("/home/alice")),
            )
            .unwrap(),
            PathBuf::from("/var/state/alice/marklinux-mai/permissions.json")
        );
        assert_eq!(
            resolve_default_storage_path_from(
                None,
                Some(OsString::from("/var/data/alice")),
                Some(OsString::from("/home/alice")),
            )
            .unwrap(),
            PathBuf::from("/var/data/alice/marklinux-mai/permissions.json")
        );
        assert_eq!(
            resolve_default_storage_path_from(None, None, Some(OsString::from("/home/alice")))
                .unwrap(),
            PathBuf::from("/home/alice/.local/state/marklinux-mai/permissions.json")
        );
    }

    #[tokio::test]
    async fn rejects_symlink_state_lock_temp_and_parent_paths() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().expect("tempdir");

        // 1. Symlink at permissions.json must be rejected on load, save, and grant.
        let target = dir.path().join("outside-target.json");
        std::fs::write(&target, b"{\"sentinel\":true}").expect("write target");
        let symlink_state = dir.path().join("permissions.json");
        symlink(&target, &symlink_state).expect("create state symlink");

        let mgr = PermissionManager::with_storage_path(symlink_state.clone()).expect("manager");
        let load_err = mgr
            .load()
            .await
            .expect_err("load must reject symlink state file");
        assert!(matches!(load_err, SecurityError::PersistenceError(_)));

        let save_err = mgr
            .save()
            .await
            .expect_err("save must reject symlink state file");
        assert!(matches!(save_err, SecurityError::PersistenceError(_)));

        let grant_err = mgr
            .grant_permission("com.example.app", Permission::Camera)
            .await
            .expect_err("grant must reject symlink state file");
        assert!(matches!(grant_err, SecurityError::PersistenceError(_)));
        assert_eq!(
            std::fs::read(&target).expect("read target"),
            b"{\"sentinel\":true}",
            "symlink target must never be modified"
        );

        // 2. Symlink at permissions.lock must be rejected.
        let lock_dir = tempfile::tempdir().expect("lock tempdir");
        let lock_target = lock_dir.path().join("victim-lock");
        std::fs::write(&lock_target, b"untouched").expect("write lock target");
        symlink(&lock_target, lock_dir.path().join("permissions.lock"))
            .expect("create lock symlink");

        let lock_mgr =
            PermissionManager::with_storage_path(lock_dir.path().join("permissions.json"))
                .expect("lock manager");
        lock_mgr.initialize().await.expect("initialize");
        let lock_err = lock_mgr
            .grant_permission("com.example.app", Permission::Camera)
            .await
            .expect_err("grant must reject symlink lock file");
        assert!(matches!(lock_err, SecurityError::PersistenceError(_)));

        // 3. Symlink at permissions.tmp must be rejected.
        let tmp_dir = tempfile::tempdir().expect("tmp tempdir");
        let tmp_target = tmp_dir.path().join("victim-tmp");
        std::fs::write(&tmp_target, b"untouched").expect("write tmp target");
        symlink(&tmp_target, tmp_dir.path().join("permissions.tmp")).expect("create tmp symlink");

        let tmp_mgr = PermissionManager::with_storage_path(tmp_dir.path().join("permissions.json"))
            .expect("tmp manager");
        tmp_mgr.initialize().await.expect("initialize");
        let tmp_err = tmp_mgr
            .grant_permission("com.example.app", Permission::Camera)
            .await
            .expect_err("grant must reject symlink temp file");
        assert!(matches!(tmp_err, SecurityError::PersistenceError(_)));
        assert_eq!(
            std::fs::read(&tmp_target).expect("read tmp target"),
            b"untouched",
            "temp symlink target must never be overwritten"
        );

        // 4. Symlink parent directory must be rejected.
        let parent_dir = tempfile::tempdir().expect("parent tempdir");
        let real_subdir = parent_dir.path().join("real-dir");
        std::fs::create_dir(&real_subdir).expect("create real dir");
        let link_subdir = parent_dir.path().join("link-dir");
        symlink(&real_subdir, &link_subdir).expect("create parent symlink");

        let parent_mgr = PermissionManager::with_storage_path(link_subdir.join("permissions.json"))
            .expect("parent manager");
        assert!(
            parent_mgr.load().await.is_err(),
            "load must reject symlink parent directory"
        );
        assert!(
            parent_mgr
                .grant_permission("com.example.app", Permission::Camera)
                .await
                .is_err(),
            "grant must reject symlink parent directory"
        );
    }

    #[tokio::test]
    async fn creates_state_and_lock_files_0600_in_0700_dir() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store_dir = dir.path().join("managed-store");
        let state_path = store_dir.join("permissions.json");
        let lock_path = state_path.with_extension("lock");

        let manager =
            PermissionManager::with_managed_storage_path(state_path.clone()).expect("manager");
        manager.initialize().await.expect("initialize");
        manager
            .grant_permission("com.example.app", Permission::Camera)
            .await
            .expect("grant camera");

        let dir_meta = std::fs::symlink_metadata(&store_dir).expect("stat store dir");
        let state_meta = std::fs::symlink_metadata(&state_path).expect("stat state file");
        let lock_meta = std::fs::symlink_metadata(&lock_path).expect("stat lock file");
        assert!(dir_meta.is_dir() && !dir_meta.file_type().is_symlink());
        assert!(state_meta.is_file() && !state_meta.file_type().is_symlink());
        assert!(lock_meta.is_file() && !lock_meta.file_type().is_symlink());

        // Probe whether the test filesystem preserves POSIX permission bits
        // (real Linux ext4/tmpfs does; WSL2 9p/DrvFs without metadata maps all
        // modes to 0777 even after chmod succeeds).
        let probe = dir.path().join("posix-mode-probe");
        std::fs::write(&probe, b"").expect("create probe");
        std::fs::set_permissions(&probe, std::fs::Permissions::from_mode(SECURE_FILE_MODE))
            .expect("chmod probe");
        let fs_enforces_posix_modes = (std::fs::metadata(&probe)
            .expect("stat probe")
            .permissions()
            .mode()
            & 0o777)
            == SECURE_FILE_MODE;

        if fs_enforces_posix_modes {
            assert_eq!(
                dir_meta.permissions().mode() & 0o777,
                SECURE_DIR_MODE,
                "permission store directory must have mode 0700"
            );
            assert_eq!(
                state_meta.permissions().mode() & 0o777,
                SECURE_FILE_MODE,
                "permission state file must have mode 0600"
            );
            assert_eq!(
                lock_meta.permissions().mode() & 0o777,
                SECURE_FILE_MODE,
                "permission lock file must have mode 0600"
            );
        }
    }
}
