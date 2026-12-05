//! Permission management for MAI Security Manager

use crate::{SecurityError, SecurityResult};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::RwLock;
use tracing::{debug, info, warn};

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
            Permission::NotificationAccess => {
                "android.permission.BIND_NOTIFICATION_LISTENER_SERVICE"
            }
            Permission::AudioPlayback => "org.marklinux.mai.permission.AUDIO_PLAYBACK",
            Permission::AudioCapture => "org.marklinux.mai.permission.AUDIO_CAPTURE",
            Permission::NetworkAccess => "android.permission.INTERNET",
            Permission::BluetoothAccess => "android.permission.BLUETOOTH",
            Permission::UsbAccess => "android.permission.USB_PERMISSION",
            Permission::VpnAccess => "android.permission.BIND_VPN_SERVICE",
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
                | Permission::RecordAudio
                | Permission::BodySensors
                | Permission::Phone
                | Permission::Calendar
                | Permission::Contacts
        )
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

/// Permission manager
pub struct PermissionManager {
    app_permissions: Arc<RwLock<HashMap<String, HashMap<Permission, PermissionState>>>>,
    default_policies: Arc<RwLock<HashMap<Permission, PermissionPolicy>>>,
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

impl PermissionManager {
    pub fn new() -> SecurityResult<Self> {
        Ok(Self {
            app_permissions: Arc::new(RwLock::new(HashMap::new())),
            default_policies: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    pub async fn initialize(&self) -> SecurityResult<()> {
        // Set default policies for dangerous permissions
        let mut policies = self.default_policies.write().unwrap();
        for perm in [
            Permission::Camera,
            Permission::Microphone,
            Permission::Location,
            Permission::FineLocation,
            Permission::CoarseLocation,
            Permission::ReadContacts,
            Permission::WriteContacts,
            Permission::RecordAudio,
            Permission::Location,
        ] {
            policies.insert(
                perm,
                PermissionPolicy {
                    default_granted: false,
                    requires_user_consent: true,
                    can_be_revoked: true,
                    auto_revoke_timeout: Some(std::time::Duration::from_secs(90 * 24 * 60 * 60)), // 90 days
                },
            );
        }

        // Non-dangerous permissions default to granted
        for perm in [
            Permission::NetworkAccess,
            Permission::WaylandSurface,
            Permission::WaylandInput,
            Permission::ClipboardAccess,
            Permission::NotificationAccess,
        ] {
            policies.insert(
                perm,
                PermissionPolicy {
                    default_granted: true,
                    requires_user_consent: false,
                    can_be_revoked: true,
                    auto_revoke_timeout: None,
                },
            );
        }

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
        let mut perms = self.app_permissions.write().unwrap();
        let app_perms = perms.entry(app_id.to_string()).or_default();
        app_perms.insert(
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
        info!("Granted permission {:?} to app {}", permission, app_id);
        Ok(())
    }

    /// Revoke a permission from an app
    pub async fn revoke_permission(
        &self,
        app_id: &str,
        permission: Permission,
    ) -> SecurityResult<()> {
        let mut perms = self.app_permissions.write().unwrap();
        if let Some(app_perms) = perms.get_mut(app_id) {
            if let Some(state) = app_perms.get_mut(&permission) {
                state.granted = false;
                state.flags.user_set = true;
                info!("Revoked permission {:?} from app {}", permission, app_id);
            }
        }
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
        let mut perms = self.app_permissions.write().unwrap();
        let app_perms = perms.entry(app_id.to_string()).or_default();
        app_perms.insert(
            permission,
            PermissionState {
                permission,
                granted,
                flags,
            },
        );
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
        self.default_policies
            .write()
            .unwrap()
            .insert(permission, policy);
        Ok(())
    }

    /// Revoke all permissions for an app
    pub async fn revoke_all_permissions(&self, app_id: &str) -> SecurityResult<()> {
        self.app_permissions.write().unwrap().remove(app_id);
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
}

impl Default for PermissionManager {
    fn default() -> Self {
        Self::new().unwrap_or_else(|_| Self {
            app_permissions: Arc::new(RwLock::new(HashMap::new())),
            default_policies: Arc::new(RwLock::new(HashMap::new())),
        })
    }
}
