//! MAI Security Manager - Process isolation and permission management for Android apps
//!
//! This crate provides security management for Android applications running
// in the Mark Linux environment, including SELinux policies, capabilities,
// seccomp filters, and permission management.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tracing::{error, info};

mod capabilities;
mod permissions;
mod sandbox;
mod seccomp;
mod selinux;

pub use capabilities::CapabilityManager;
pub use permissions::{
    Permission, PermissionFlags, PermissionManager, PermissionPolicy, PermissionState,
};
pub use sandbox::{
    BindMount, NamespaceInfo, ResourceLimits, SandboxConfig, SandboxHandle, SandboxManager,
    SandboxState,
};
pub use seccomp::{
    AUDIT_ARCH_AARCH64, AUDIT_ARCH_I386, AUDIT_ARCH_X86_64, DANGEROUS_SYSCALLS, SeccompAction,
    SeccompArg, SeccompArgOp, SeccompFilter, SeccompManager, SeccompRule,
    default_blocked_syscall_numbers, is_valid_seccomp_syscall, native_audit_arch,
    profiles as seccomp_profiles, resolve_syscall_name,
};
pub use selinux::{SelinuxContext, SelinuxManager, SelinuxState};

/// Result type for security manager operations
pub type SecurityResult<T> = Result<T, SecurityError>;

/// Security Manager specific errors
#[derive(Error, Debug)]
pub enum SecurityError {
    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    #[error("Policy violation: {0}")]
    PolicyViolation(String),

    #[error("Capability not available: {0}")]
    CapabilityNotAvailable(String),

    #[error("SELinux error: {0}")]
    SelinuxError(String),

    #[error("Seccomp error: {0}")]
    SeccompError(String),

    #[error("Capability error: {0}")]
    CapabilityError(String),

    #[error("Sandbox error: {0}")]
    SandboxError(String),

    #[error("Invalid policy: {0}")]
    InvalidPolicy(String),

    #[error("SELinux context error: {0}")]
    SelinuxContextError(String),

    #[error("Seccomp filter error: {0}")]
    SeccompFilterError(String),

    #[error("IPC error: {0}")]
    IpcError(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),

    #[error("Persistence error: {0}")]
    PersistenceError(String),

    /// The permission snapshot was committed (atomic rename completed) but a
    /// subsequent durability step (parent-directory sync) failed. The new
    /// state is on disk and kept in memory; callers must not treat this as
    /// "nothing was written".
    #[error("Permission state committed to {path}, but durability is uncertain: {reason}")]
    PersistenceCommittedAfterError { path: String, reason: String },

    #[error("Configuration error: {0}")]
    ConfigError(String),

    #[error("Access denied: {0}")]
    AccessDenied(String),
}

/// Security Manager main entry point
pub struct SecurityManager {
    selinux: Arc<selinux::SelinuxManager>,
    capabilities: Arc<capabilities::CapabilityManager>,
    seccomp: Arc<seccomp::SeccompManager>,
    permissions: Arc<permissions::PermissionManager>,
    sandbox: Arc<sandbox::SandboxManager>,
    config: SecurityConfig,
    running: Arc<std::sync::atomic::AtomicBool>,
}

impl SecurityManager {
    pub fn new(config: SecurityConfig) -> Result<Self, SecurityError> {
        Ok(Self {
            selinux: Arc::new(selinux::SelinuxManager::new()?),
            capabilities: Arc::new(capabilities::CapabilityManager::new()?),
            seccomp: Arc::new(seccomp::SeccompManager::new()?),
            permissions: Arc::new(permissions::PermissionManager::new()?),
            sandbox: Arc::new(sandbox::SandboxManager::new()?),
            config,
            running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        })
    }

    pub async fn start(&self) -> Result<(), SecurityError> {
        info!("Starting Security Manager");

        self.selinux.initialize().await?;
        self.capabilities.initialize().await?;
        self.seccomp.initialize().await?;
        self.permissions.initialize().await?;
        self.sandbox.initialize().await?;

        self.running.store(true, Ordering::Relaxed);
        info!("Security Manager started");
        Ok(())
    }

    pub async fn stop(&self) -> Result<(), SecurityError> {
        info!("Stopping Security Manager");
        self.running.store(false, Ordering::Relaxed);
        Ok(())
    }

    /// Return the active security configuration.
    pub fn config(&self) -> &SecurityConfig {
        &self.config
    }

    /// Check if an operation is allowed for an app
    pub async fn check_permission(
        &self,
        app_id: &str,
        permission: &str,
    ) -> Result<bool, SecurityError> {
        // Convert string to Permission enum. Unknown permission names must
        // fail closed rather than silently mapping to an unrelated
        // permission.
        let perm = Self::str_to_permission(permission).ok_or_else(|| {
            SecurityError::PolicyViolation(format!(
                "unknown or unsupported permission: {permission}"
            ))
        })?;
        self.permissions.check_permission(app_id, perm).await
    }

    /// Grant permission to an app
    pub async fn grant_permission(
        &self,
        app_id: &str,
        permission: &str,
    ) -> Result<(), SecurityError> {
        let perm = Self::str_to_permission(permission).ok_or_else(|| {
            SecurityError::PolicyViolation(format!(
                "unknown or unsupported permission: {permission}"
            ))
        })?;
        self.permissions.grant_permission(app_id, perm).await
    }

    /// Revoke permission from an app
    pub async fn revoke_permission(
        &self,
        app_id: &str,
        permission: &str,
    ) -> Result<(), SecurityError> {
        let perm = Self::str_to_permission(permission).ok_or_else(|| {
            SecurityError::PolicyViolation(format!(
                "unknown or unsupported permission: {permission}"
            ))
        })?;
        self.permissions.revoke_permission(app_id, perm).await
    }

    /// Convert string to Permission enum.
    ///
    /// Unknown or unsupported names return `None`; callers must fail closed.
    fn str_to_permission(s: &str) -> Option<permissions::Permission> {
        permissions::Permission::from_name(s)
    }

    /// Apply SELinux context to a process
    pub async fn apply_selinux_context(
        &self,
        pid: u32,
        context: &str,
    ) -> Result<(), SecurityError> {
        let ctx = selinux::SelinuxContext::from_string(context);
        self.selinux.set_context(pid, &ctx)
    }

    /// Apply seccomp filter to a process
    pub async fn apply_seccomp_filter(
        &self,
        pid: u32,
        filter_name: &str,
    ) -> Result<(), SecurityError> {
        self.seccomp.apply_filter(pid, filter_name).await
    }

    /// Set process capabilities
    pub async fn set_capabilities(
        &self,
        pid: u32,
        capabilities: &[Capability],
    ) -> Result<(), SecurityError> {
        let caps = Self::capability_to_crate(capabilities);
        self.capabilities.set_process_capabilities(pid, &caps)
    }

    /// Drop capabilities
    pub async fn drop_capabilities(
        &self,
        pid: u32,
        capabilities: &[Capability],
    ) -> Result<(), SecurityError> {
        let caps = Self::capability_to_crate(capabilities);
        self.capabilities.drop_capabilities(pid, &caps)
    }

    /// Convert local Capability to caps crate Capability
    fn capability_to_crate(caps: &[Capability]) -> Vec<caps::Capability> {
        caps.iter()
            .map(|c| match c {
                Capability::NetBindService => caps::Capability::CAP_NET_BIND_SERVICE,
                Capability::SysResource => caps::Capability::CAP_SYS_RESOURCE,
                Capability::SysAdmin => caps::Capability::CAP_SYS_ADMIN,
                Capability::NetAdmin => caps::Capability::CAP_NET_ADMIN,
                Capability::SysRawio => caps::Capability::CAP_SYS_RAWIO,
                Capability::DacOverride => caps::Capability::CAP_DAC_OVERRIDE,
                Capability::SetPcap => caps::Capability::CAP_SETPCAP,
                Capability::SysChroot => caps::Capability::CAP_SYS_CHROOT,
                Capability::SysModule => caps::Capability::CAP_SYS_MODULE,
                Capability::SysPtrace => caps::Capability::CAP_SYS_PTRACE,
                Capability::Mknod => caps::Capability::CAP_MKNOD,
                Capability::AuditWrite => caps::Capability::CAP_AUDIT_WRITE,
                Capability::AuditControl => caps::Capability::CAP_AUDIT_CONTROL,
                Capability::SetFcap => caps::Capability::CAP_SETFCAP,
                Capability::MacAdmin => caps::Capability::CAP_MAC_ADMIN,
                Capability::Syslog => caps::Capability::CAP_SYSLOG,
                Capability::Bpf => caps::Capability::CAP_BPF,
                Capability::Perfmon => caps::Capability::CAP_PERFMON,
                Capability::WakeAlarm => caps::Capability::CAP_WAKE_ALARM,
                Capability::BlockSuspend => caps::Capability::CAP_BLOCK_SUSPEND,
                Capability::AuditRead => caps::Capability::CAP_AUDIT_READ,
                Capability::CheckpointRestore => caps::Capability::CAP_CHECKPOINT_RESTORE,
                Capability::NetBroadcast => caps::Capability::CAP_NET_BROADCAST,
                Capability::NetRaw => caps::Capability::CAP_NET_RAW,
                Capability::IpLock => caps::Capability::CAP_IPC_LOCK,
                Capability::SysBoot => caps::Capability::CAP_SYS_BOOT,
                Capability::SysNice => caps::Capability::CAP_SYS_NICE,
                Capability::SysTime => caps::Capability::CAP_SYS_TIME,
                Capability::SysTtyConfig => caps::Capability::CAP_SYS_TTY_CONFIG,
                Capability::Lease => caps::Capability::CAP_LEASE,
                Capability::Chown => caps::Capability::CAP_CHOWN,
                Capability::DacReadSearch => caps::Capability::CAP_DAC_READ_SEARCH,
                Capability::FOwner => caps::Capability::CAP_FOWNER,
                Capability::FSetId => caps::Capability::CAP_FSETID,
                Capability::Kill => caps::Capability::CAP_KILL,
                Capability::SetGid => caps::Capability::CAP_SETGID,
                Capability::SetUid => caps::Capability::CAP_SETUID,
                Capability::LinuxImmutable => caps::Capability::CAP_LINUX_IMMUTABLE,
                Capability::MacOverride => caps::Capability::CAP_MAC_OVERRIDE,
                Capability::IpcOwner => caps::Capability::CAP_IPC_OWNER,
                Capability::SysPacct => caps::Capability::CAP_SYS_PACCT,
            })
            .collect()
    }

    /// Create sandbox for application
    pub async fn create_sandbox(
        &self,
        config: SandboxConfig,
    ) -> Result<SandboxHandle, SecurityError> {
        self.sandbox.create_sandbox(config).await
    }

    /// Get security status for an app
    pub async fn get_security_status(&self, app_id: &str) -> Result<SecurityStatus, SecurityError> {
        let selinux = self.selinux.get_context_for_app(app_id).await?;
        let caps_strings = self.capabilities.get_app_capabilities(app_id).await?;
        let seccomp_opt = self.seccomp.get_filter_for_app(app_id).await?;
        let permissions = self.permissions.get_permissions(app_id).await?;
        let sandbox_opt = self.sandbox.get_sandbox_info(app_id).await?;

        // Convert capabilities strings to Capability enum
        let capabilities = caps_strings
            .into_iter()
            .filter_map(|s| Self::capability_from_str(&s))
            .collect();

        // Convert seccomp filter to string
        let seccomp_filter = seccomp_opt.map(|f| f.name);

        // Convert sandbox info
        let sandbox_info = sandbox_opt.map(|s| SandboxInfo {
            profile: s.profile,
            mount_namespace: s.namespaces.mount,
            network_namespace: s.namespaces.network,
            pid_namespace: s.namespaces.pid,
            user_namespace: s.namespaces.user,
            ipc_namespace: s.namespaces.ipc,
            uts_namespace: s.namespaces.uts,
            cgroup_namespace: s.namespaces.cgroup,
            seccomp_filter: s.seccomp_filter,
            capabilities: s
                .capabilities
                .into_iter()
                .filter_map(|c| Self::capability_from_str(&c))
                .collect(),
            dropped_capabilities: s
                .dropped_capabilities
                .into_iter()
                .filter_map(|c| Self::capability_from_str(&c))
                .collect(),
        });

        Ok(SecurityStatus {
            app_id: app_id.to_string(),
            selinux_context: selinux,
            capabilities,
            seccomp_filter,
            permissions,
            sandbox_info,
        })
    }

    /// Convert capability string to Capability enum
    fn capability_from_str(s: &str) -> Option<Capability> {
        match s {
            "CAP_CHOWN" => Some(Capability::Chown),
            "CAP_DAC_OVERRIDE" => Some(Capability::DacOverride),
            "CAP_DAC_READ_SEARCH" => Some(Capability::DacReadSearch),
            "CAP_FOWNER" => Some(Capability::FOwner),
            "CAP_FSETID" => Some(Capability::FSetId),
            "CAP_KILL" => Some(Capability::Kill),
            "CAP_SETGID" => Some(Capability::SetGid),
            "CAP_SETUID" => Some(Capability::SetUid),
            "CAP_SETPCAP" => Some(Capability::SetPcap),
            "CAP_LINUX_IMMUTABLE" => Some(Capability::LinuxImmutable),
            "CAP_NET_BIND_SERVICE" => Some(Capability::NetBindService),
            "CAP_NET_BROADCAST" => Some(Capability::NetBroadcast),
            "CAP_NET_ADMIN" => Some(Capability::NetAdmin),
            "CAP_NET_RAW" => Some(Capability::NetRaw),
            "CAP_IPC_LOCK" => Some(Capability::IpLock),
            "CAP_IPC_OWNER" => Some(Capability::IpcOwner),
            "CAP_SYS_MODULE" => Some(Capability::SysModule),
            "CAP_SYS_RAWIO" => Some(Capability::SysRawio),
            "CAP_SYS_CHROOT" => Some(Capability::SysChroot),
            "CAP_SYS_PTRACE" => Some(Capability::SysPtrace),
            "CAP_SYS_PACCT" => Some(Capability::SysPacct),
            "CAP_SYS_ADMIN" => Some(Capability::SysAdmin),
            "CAP_SYS_BOOT" => Some(Capability::SysBoot),
            "CAP_SYS_NICE" => Some(Capability::SysNice),
            "CAP_SYS_RESOURCE" => Some(Capability::SysResource),
            "CAP_SYS_TIME" => Some(Capability::SysTime),
            "CAP_SYS_TTY_CONFIG" => Some(Capability::SysTtyConfig),
            "CAP_MKNOD" => Some(Capability::Mknod),
            "CAP_LEASE" => Some(Capability::Lease),
            "CAP_AUDIT_WRITE" => Some(Capability::AuditWrite),
            "CAP_AUDIT_CONTROL" => Some(Capability::AuditControl),
            "CAP_SETFCAP" => Some(Capability::SetFcap),
            "CAP_MAC_OVERRIDE" => Some(Capability::MacOverride),
            "CAP_MAC_ADMIN" => Some(Capability::MacAdmin),
            "CAP_SYSLOG" => Some(Capability::Syslog),
            "CAP_WAKE_ALARM" => Some(Capability::WakeAlarm),
            "CAP_BLOCK_SUSPEND" => Some(Capability::BlockSuspend),
            "CAP_AUDIT_READ" => Some(Capability::AuditRead),
            "CAP_PERFMON" => Some(Capability::Perfmon),
            "CAP_BPF" => Some(Capability::Bpf),
            "CAP_CHECKPOINT_RESTORE" => Some(Capability::CheckpointRestore),
            _ => None,
        }
    }
}

/// Security configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityConfig {
    pub enforce_selinux: bool,
    pub enforce_seccomp: bool,
    pub enforce_capabilities: bool,
    pub default_sandbox_profile: String,
    pub default_capabilities: Vec<Capability>,
    pub blocked_syscalls: Vec<i64>,
    pub audit_enabled: bool,
    pub audit_log_path: PathBuf,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            enforce_selinux: true,
            enforce_seccomp: true,
            enforce_capabilities: true,
            default_sandbox_profile: "default".to_string(),
            default_capabilities: vec![Capability::NetBindService, Capability::SysResource],
            blocked_syscalls: seccomp::default_blocked_syscall_numbers(),
            audit_enabled: true,
            audit_log_path: PathBuf::from("/var/log/mai/security-audit.log"),
        }
    }
}

/// Linux capability
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Capability {
    Chown,
    DacOverride,
    DacReadSearch,
    FOwner,
    FSetId,
    Kill,
    SetGid,
    SetUid,
    SetPcap,
    LinuxImmutable,
    NetBindService,
    NetBroadcast,
    NetAdmin,
    NetRaw,
    IpLock,
    IpcOwner,
    SysModule,
    SysRawio,
    SysChroot,
    SysPtrace,
    SysPacct,
    SysAdmin,
    SysBoot,
    SysNice,
    SysResource,
    SysTime,
    SysTtyConfig,
    Mknod,
    Lease,
    AuditWrite,
    AuditControl,
    SetFcap,
    MacOverride,
    MacAdmin,
    Syslog,
    WakeAlarm,
    BlockSuspend,
    AuditRead,
    Perfmon,
    Bpf,
    CheckpointRestore,
}

impl Capability {
    pub fn as_str(&self) -> &'static str {
        match self {
            Capability::Chown => "CAP_CHOWN",
            Capability::DacOverride => "CAP_DAC_OVERRIDE",
            Capability::DacReadSearch => "CAP_DAC_READ_SEARCH",
            Capability::FOwner => "CAP_FOWNER",
            Capability::FSetId => "CAP_FSETID",
            Capability::Kill => "CAP_KILL",
            Capability::SetGid => "CAP_SETGID",
            Capability::SetUid => "CAP_SETUID",
            Capability::SetPcap => "CAP_SETPCAP",
            Capability::LinuxImmutable => "CAP_LINUX_IMMUTABLE",
            Capability::NetBindService => "CAP_NET_BIND_SERVICE",
            Capability::NetBroadcast => "CAP_NET_BROADCAST",
            Capability::NetAdmin => "CAP_NET_ADMIN",
            Capability::NetRaw => "CAP_NET_RAW",
            Capability::IpLock => "CAP_IPC_LOCK",
            Capability::IpcOwner => "CAP_IPC_OWNER",
            Capability::SysModule => "CAP_SYS_MODULE",
            Capability::SysRawio => "CAP_SYS_RAWIO",
            Capability::SysChroot => "CAP_SYS_CHROOT",
            Capability::SysPtrace => "CAP_SYS_PTRACE",
            Capability::SysPacct => "CAP_SYS_PACCT",
            Capability::SysAdmin => "CAP_SYS_ADMIN",
            Capability::SysBoot => "CAP_SYS_BOOT",
            Capability::SysNice => "CAP_SYS_NICE",
            Capability::SysResource => "CAP_SYS_RESOURCE",
            Capability::SysTime => "CAP_SYS_TIME",
            Capability::SysTtyConfig => "CAP_SYS_TTY_CONFIG",
            Capability::Mknod => "CAP_MKNOD",
            Capability::Lease => "CAP_LEASE",
            Capability::AuditWrite => "CAP_AUDIT_WRITE",
            Capability::AuditControl => "CAP_AUDIT_CONTROL",
            Capability::SetFcap => "CAP_SETFCAP",
            Capability::MacOverride => "CAP_MAC_OVERRIDE",
            Capability::MacAdmin => "CAP_MAC_ADMIN",
            Capability::Syslog => "CAP_SYSLOG",
            Capability::WakeAlarm => "CAP_WAKE_ALARM",
            Capability::BlockSuspend => "CAP_BLOCK_SUSPEND",
            Capability::AuditRead => "CAP_AUDIT_READ",
            Capability::Perfmon => "CAP_PERFMON",
            Capability::Bpf => "CAP_BPF",
            Capability::CheckpointRestore => "CAP_CHECKPOINT_RESTORE",
        }
    }

    /// Linux capability number, per `include/uapi/linux/capability.h`.
    /// These must match the kernel bit positions used in the `/proc/<pid>/status`
    /// `CapEff`/`CapPrm`/`CapInh` bitmaps.
    pub fn value(&self) -> u32 {
        match self {
            Capability::Chown => 0,
            Capability::DacOverride => 1,
            Capability::DacReadSearch => 2,
            Capability::FOwner => 3,
            Capability::FSetId => 4,
            Capability::Kill => 5,
            Capability::SetGid => 6,
            Capability::SetUid => 7,
            Capability::SetPcap => 8,
            Capability::LinuxImmutable => 9,
            Capability::NetBindService => 10,
            Capability::NetBroadcast => 11,
            Capability::NetAdmin => 12,
            Capability::NetRaw => 13,
            Capability::IpLock => 14,
            Capability::IpcOwner => 15,
            Capability::SysModule => 16,
            Capability::SysRawio => 17,
            Capability::SysChroot => 18,
            Capability::SysPtrace => 19,
            Capability::SysPacct => 20,
            Capability::SysAdmin => 21,
            Capability::SysBoot => 22,
            Capability::SysNice => 23,
            Capability::SysResource => 24,
            Capability::SysTime => 25,
            Capability::SysTtyConfig => 26,
            Capability::Mknod => 27,
            Capability::Lease => 28,
            Capability::AuditWrite => 29,
            Capability::AuditControl => 30,
            Capability::SetFcap => 31,
            Capability::MacOverride => 32,
            Capability::MacAdmin => 33,
            Capability::Syslog => 34,
            Capability::WakeAlarm => 35,
            Capability::BlockSuspend => 36,
            Capability::AuditRead => 37,
            Capability::Perfmon => 38,
            Capability::Bpf => 39,
            Capability::CheckpointRestore => 40,
        }
    }
}

/// Security status for an application
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityStatus {
    pub app_id: String,
    pub selinux_context: String,
    pub capabilities: Vec<Capability>,
    pub seccomp_filter: Option<String>,
    pub permissions: Vec<String>,
    pub sandbox_info: Option<SandboxInfo>,
}

/// Sandbox info
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxInfo {
    pub profile: String,
    pub mount_namespace: bool,
    pub network_namespace: bool,
    pub pid_namespace: bool,
    pub user_namespace: bool,
    pub ipc_namespace: bool,
    pub uts_namespace: bool,
    pub cgroup_namespace: bool,
    pub seccomp_filter: Option<String>,
    pub capabilities: Vec<Capability>,
    pub dropped_capabilities: Vec<Capability>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_or_unsupported_permission_strings_fail_closed() {
        // "read_phone_state" is a real Android permission name that MAI does
        // not model: unsupported and invalid names are both rejected, and
        // neither is allowed to alias another permission.
        for name in [
            "",
            "Camera",
            "unknown",
            "read_phone_state",
            "android.permission.NOT_A_REAL_PERMISSION",
        ] {
            assert!(
                SecurityManager::str_to_permission(name).is_none(),
                "{name:?} must not resolve to a permission"
            );
        }
    }

    #[test]
    fn known_permission_strings_resolve_to_the_same_permission() {
        assert!(matches!(
            SecurityManager::str_to_permission("camera"),
            Some(permissions::Permission::Camera)
        ));
        assert!(matches!(
            SecurityManager::str_to_permission("network"),
            Some(permissions::Permission::NetworkAccess)
        ));
        assert!(matches!(
            SecurityManager::str_to_permission("android.permission.CAMERA"),
            Some(permissions::Permission::Camera)
        ));
    }

    #[test]
    fn ip_lock_capability_string_roundtrips() {
        assert_eq!(Capability::IpLock.as_str(), "CAP_IPC_LOCK");
        assert_eq!(
            SecurityManager::capability_from_str(Capability::IpLock.as_str()),
            Some(Capability::IpLock)
        );
    }

    #[test]
    fn ipc_owner_capability_maps_accurately_and_bogus_ip_mroute_is_rejected() {
        assert_eq!(Capability::IpcOwner.as_str(), "CAP_IPC_OWNER");
        assert_eq!(Capability::IpcOwner.value(), 15);
        assert_eq!(
            SecurityManager::capability_from_str("CAP_IPC_OWNER"),
            Some(Capability::IpcOwner)
        );
        assert_eq!(
            SecurityManager::capability_to_crate(&[Capability::IpcOwner]),
            vec![caps::Capability::CAP_IPC_OWNER]
        );
        assert_eq!(SecurityManager::capability_from_str("CAP_IP_MROUTE"), None);
    }

    #[test]
    fn default_security_config_blocks_accurate_dangerous_syscalls() {
        let cfg = SecurityConfig::default();
        for name in [
            "mount",
            "umount2",
            "chroot",
            "pivot_root",
            "reboot",
            "init_module",
            "finit_module",
            "delete_module",
            "kexec_load",
            "ptrace",
            "setuid",
            "setgid",
            "capset",
            "iopl",
            "ioperm",
            "swapon",
            "swapoff",
            "bpf",
            "keyctl",
            "open_by_handle_at",
            "setuid32",
            "setgid32",
            "setresuid32",
            "setresgid32",
            "fchown32",
            "chown32",
        ] {
            let nr = seccomp::resolve_syscall_name(name).expect("resolve syscall");
            assert!(
                cfg.blocked_syscalls.contains(&nr),
                "SecurityConfig::default().blocked_syscalls must contain '{name}' (nr={nr})"
            );
        }

        // Regression check: x86_64 syscall 314 is `sched_setattr`, which was
        // previously mislabeled as `delete_module`.
        let sched_setattr_nr =
            seccomp::resolve_syscall_name("sched_setattr").expect("resolve sched_setattr");
        assert!(
            !cfg.blocked_syscalls.contains(&sched_setattr_nr),
            "SecurityConfig::default().blocked_syscalls must not mis-block sched_setattr ({sched_setattr_nr})"
        );
    }
}
