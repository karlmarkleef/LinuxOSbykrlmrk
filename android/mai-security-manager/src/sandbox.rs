//! Sandbox management for MAI Security Manager

use crate::{SecurityError, SecurityResult};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::RwLock;
use std::time::SystemTime;
use tracing::{debug, info, warn};

/// Sandbox state
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SandboxState {
    /// Sandbox not yet configured
    Unconfigured,
    /// Sandbox is being configured
    Configuring,
    /// Sandbox is active and enforcing
    Active,
    /// Sandbox failed to start
    Failed(String),
    /// Sandbox is not supported on this platform
    Unsupported,
    /// Sandbox is being destroyed
    Destroying,
}

/// Sandbox configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxConfig {
    pub profile: String,
    pub mount_namespace: bool,
    pub network_namespace: bool,
    pub pid_namespace: bool,
    pub user_namespace: bool,
    pub ipc_namespace: bool,
    pub uts_namespace: bool,
    pub cgroup_namespace: bool,
    pub seccomp_profile: Option<String>,
    pub selinux_context: Option<String>,
    pub capabilities: Vec<String>,
    pub dropped_capabilities: Vec<String>,
    pub read_only_rootfs: bool,
    pub no_new_privs: bool,
    pub max_processes: Option<u32>,
    pub max_memory_mb: Option<u64>,
    pub cpu_shares: Option<u64>,
    pub bind_mounts: Vec<BindMount>,
    pub environment: HashMap<String, String>,
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self {
            profile: "default".to_string(),
            mount_namespace: true,
            network_namespace: true,
            pid_namespace: true,
            user_namespace: true,
            ipc_namespace: true,
            uts_namespace: true,
            cgroup_namespace: true,
            seccomp_profile: Some("default".to_string()),
            selinux_context: None,
            capabilities: vec![],
            dropped_capabilities: vec![],
            read_only_rootfs: false,
            no_new_privs: true,
            max_processes: Some(1000),
            max_memory_mb: Some(2048),
            cpu_shares: Some(1024),
            bind_mounts: vec![],
            environment: HashMap::new(),
        }
    }
}

/// Bind mount configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BindMount {
    pub source: PathBuf,
    pub target: PathBuf,
    pub read_only: bool,
    pub recursive: bool,
}

/// Sandbox runtime information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxInfo {
    pub sandbox_id: String,
    pub profile: String,
    pub state: SandboxState,
    pub pid: Option<u32>,
    pub created_at: SystemTime,
    pub started_at: Option<SystemTime>,
    pub namespaces: NamespaceInfo,
    pub seccomp_filter: Option<String>,
    pub selinux_context: Option<String>,
    pub capabilities: Vec<String>,
    pub dropped_capabilities: Vec<String>,
    pub resource_limits: ResourceLimits,
}

/// Namespace information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamespaceInfo {
    pub mount: bool,
    pub network: bool,
    pub pid: bool,
    pub user: bool,
    pub ipc: bool,
    pub uts: bool,
    pub cgroup: bool,
}

/// Resource limits for sandbox
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceLimits {
    pub max_processes: Option<u32>,
    pub max_memory_mb: Option<u64>,
    pub cpu_shares: Option<u64>,
    pub cgroup_path: Option<PathBuf>,
}

/// Build `SandboxInfo` from a sandbox handle.
fn sandbox_handle_to_info(handle: &SandboxHandle) -> SandboxInfo {
    let state = handle.state.read().unwrap().clone();
    let pid = *handle.pid.read().unwrap();
    let started_at = *handle.started_at.read().unwrap();

    SandboxInfo {
        sandbox_id: handle.sandbox_id.clone(),
        profile: handle.config.profile.clone(),
        state,
        pid,
        created_at: handle.created_at,
        started_at,
        namespaces: NamespaceInfo {
            mount: handle.config.mount_namespace,
            network: handle.config.network_namespace,
            pid: handle.config.pid_namespace,
            user: handle.config.user_namespace,
            ipc: handle.config.ipc_namespace,
            uts: handle.config.uts_namespace,
            cgroup: handle.config.cgroup_namespace,
        },
        seccomp_filter: handle.config.seccomp_profile.clone(),
        selinux_context: handle.config.selinux_context.clone(),
        capabilities: handle.config.capabilities.clone(),
        dropped_capabilities: handle.config.dropped_capabilities.clone(),
        resource_limits: ResourceLimits {
            max_processes: handle.config.max_processes,
            max_memory_mb: handle.config.max_memory_mb,
            cpu_shares: handle.config.cpu_shares,
            cgroup_path: None,
        },
    }
}

/// Sandbox handle for managing lifecycle
#[derive(Debug, Clone)]
pub struct SandboxHandle {
    pub sandbox_id: String,
    pub config: SandboxConfig,
    pub state: Arc<RwLock<SandboxState>>,
    pub pid: Arc<RwLock<Option<u32>>>,
    pub created_at: SystemTime,
    pub started_at: Arc<RwLock<Option<SystemTime>>>,
}

/// Sandbox manager
pub struct SandboxManager {
    sandboxes: Arc<RwLock<HashMap<String, SandboxHandle>>>,
    profiles: Arc<RwLock<HashMap<String, SandboxConfig>>>,
    next_id: Arc<std::sync::atomic::AtomicU64>,
}

impl SandboxManager {
    pub fn new() -> SecurityResult<Self> {
        let mut profiles = HashMap::new();

        // Default profile
        profiles.insert("default".to_string(), SandboxConfig::default());

        // Strict profile
        let strict = SandboxConfig {
            profile: "strict".to_string(),
            read_only_rootfs: true,
            no_new_privs: true,
            max_processes: Some(100),
            max_memory_mb: Some(512),
            ..Default::default()
        };
        profiles.insert("strict".to_string(), strict);

        // Minimal profile
        let minimal = SandboxConfig {
            profile: "minimal".to_string(),
            network_namespace: false,
            capabilities: vec![],
            // Drop every capability the container does not need. The list must
            // stay duplicate-free: a repeated entry is a maintenance bug that
            // hides which capabilities are actually dropped (regression test:
            // `minimal_profile_dropped_capabilities_have_no_duplicates`).
            dropped_capabilities: vec![
                "CAP_SYS_ADMIN".to_string(),
                "CAP_SYS_RESOURCE".to_string(),
                "CAP_SYS_RAWIO".to_string(),
                "CAP_DAC_OVERRIDE".to_string(),
                "CAP_DAC_READ_SEARCH".to_string(),
                "CAP_FOWNER".to_string(),
                "CAP_FSETID".to_string(),
                "CAP_KILL".to_string(),
                "CAP_SETGID".to_string(),
                "CAP_SETUID".to_string(),
                "CAP_SETPCAP".to_string(),
                "CAP_LINUX_IMMUTABLE".to_string(),
                "CAP_NET_BIND_SERVICE".to_string(),
                "CAP_NET_BROADCAST".to_string(),
                "CAP_NET_ADMIN".to_string(),
                "CAP_NET_RAW".to_string(),
                "CAP_IPC_LOCK".to_string(),
                "CAP_IPC_OWNER".to_string(),
                "CAP_SYS_MODULE".to_string(),
                "CAP_SYS_CHROOT".to_string(),
                "CAP_SYS_PTRACE".to_string(),
                "CAP_SYS_PACCT".to_string(),
                "CAP_SYS_BOOT".to_string(),
                "CAP_SYS_NICE".to_string(),
                "CAP_SYS_TIME".to_string(),
                "CAP_SYS_TTY_CONFIG".to_string(),
                "CAP_MKNOD".to_string(),
                "CAP_LEASE".to_string(),
                "CAP_AUDIT_WRITE".to_string(),
                "CAP_AUDIT_CONTROL".to_string(),
                "CAP_SETFCAP".to_string(),
                "CAP_MAC_OVERRIDE".to_string(),
                "CAP_MAC_ADMIN".to_string(),
                "CAP_SYSLOG".to_string(),
                "CAP_WAKE_ALARM".to_string(),
                "CAP_BLOCK_SUSPEND".to_string(),
                "CAP_AUDIT_READ".to_string(),
                "CAP_PERFMON".to_string(),
                "CAP_BPF".to_string(),
                "CAP_CHECKPOINT_RESTORE".to_string(),
            ],
            ..Default::default()
        };
        profiles.insert("minimal".to_string(), minimal);

        Ok(Self {
            sandboxes: Arc::new(RwLock::new(HashMap::new())),
            profiles: Arc::new(RwLock::new(profiles)),
            next_id: Arc::new(std::sync::atomic::AtomicU64::new(1)),
        })
    }

    pub async fn initialize(&self) -> SecurityResult<()> {
        // Verify sandboxing capabilities
        self.check_capabilities().await?;
        info!("Sandbox manager initialized");
        Ok(())
    }

    async fn check_capabilities(&self) -> SecurityResult<()> {
        // Check for required kernel features
        let features = [
            ("user namespace", "/proc/sys/user/max_user_namespaces"),
            ("pid namespace", "/proc/sys/kernel/pid_max"),
            ("cgroup v2", "/sys/fs/cgroup/cgroup.controllers"),
        ];

        for (name, path) in features {
            if std::path::Path::new(path).exists() {
                debug!("{} available", name);
            } else {
                warn!("{} not available", name);
            }
        }

        // Check if running as root or with CAP_SYS_ADMIN
        let has_admin = caps::read(None, caps::CapSet::Effective)
            .map(|caps| caps.contains(&caps::Capability::CAP_SYS_ADMIN))
            .unwrap_or(false);

        if !has_admin {
            warn!("Not running with CAP_SYS_ADMIN - some sandbox features may not work");
        }

        Ok(())
    }

    /// Create a new sandbox
    pub async fn create_sandbox(&self, config: SandboxConfig) -> SecurityResult<SandboxHandle> {
        let sandbox_id = format!(
            "sandbox-{}",
            self.next_id
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );

        let handle = SandboxHandle {
            sandbox_id: sandbox_id.clone(),
            config,
            state: Arc::new(RwLock::new(SandboxState::Configuring)),
            pid: Arc::new(RwLock::new(None)),
            created_at: SystemTime::now(),
            started_at: Arc::new(RwLock::new(None)),
        };

        self.sandboxes
            .write()
            .unwrap()
            .insert(sandbox_id.clone(), handle.clone());
        info!("Created sandbox: {}", sandbox_id);
        Ok(handle)
    }

    /// Create sandbox from profile
    pub async fn create_from_profile(
        &self,
        profile: &str,
        overrides: Option<SandboxConfig>,
    ) -> SecurityResult<SandboxHandle> {
        let mut config = self
            .profiles
            .read()
            .unwrap()
            .get(profile)
            .ok_or_else(|| SecurityError::SandboxError(format!("Profile '{}' not found", profile)))?
            .clone();

        if let Some(overrides) = overrides {
            config = overrides;
        }

        self.create_sandbox(config).await
    }

    /// Start a sandbox
    pub async fn start_sandbox(&self, sandbox_id: &str) -> SecurityResult<()> {
        let handle = self
            .sandboxes
            .read()
            .unwrap()
            .get(sandbox_id)
            .ok_or_else(|| {
                SecurityError::SandboxError(format!("Sandbox '{}' not found", sandbox_id))
            })?
            .clone();

        *handle.state.write().unwrap() = SandboxState::Configuring;

        // Host-side standalone process sandboxing is not implemented here;
        // Waydroid owns the LXC container lifecycle and isolation boundary.
        // Fail closed instead of returning the current PID as an active sandbox.
        *handle.state.write().unwrap() = SandboxState::Unsupported;
        Err(SecurityError::SandboxError(
            "host process sandbox execution is not implemented; Waydroid owns LXC container isolation"
                .to_string(),
        ))
    }

    /// Stop a sandbox
    pub async fn stop_sandbox(&self, sandbox_id: &str) -> SecurityResult<()> {
        let handle = self
            .sandboxes
            .write()
            .unwrap()
            .remove(sandbox_id)
            .ok_or_else(|| {
                SecurityError::SandboxError(format!("Sandbox '{}' not found", sandbox_id))
            })?;

        *handle.state.write().unwrap() = SandboxState::Destroying;

        // In a real implementation:
        // - Kill all processes in the sandbox's PID namespace
        // - Unmount filesystems
        // - Destroy namespaces
        // - Clean up cgroups
        // - Remove seccomp filters

        info!("Stopped sandbox: {}", sandbox_id);
        Ok(())
    }

    /// Get sandbox state
    pub async fn get_state(&self, sandbox_id: &str) -> SecurityResult<SandboxState> {
        let handle = self
            .sandboxes
            .read()
            .unwrap()
            .get(sandbox_id)
            .ok_or_else(|| {
                SecurityError::SandboxError(format!("Sandbox '{}' not found", sandbox_id))
            })?
            .clone();

        Ok(handle.state.read().unwrap().clone())
    }

    /// Get sandbox info
    pub async fn get_info(&self, sandbox_id: &str) -> SecurityResult<SandboxInfo> {
        let handle = self
            .sandboxes
            .read()
            .unwrap()
            .get(sandbox_id)
            .ok_or_else(|| {
                SecurityError::SandboxError(format!("Sandbox '{}' not found", sandbox_id))
            })?
            .clone();

        Ok(sandbox_handle_to_info(&handle))
    }

    /// List all sandboxes
    pub async fn list_sandboxes(&self) -> Vec<String> {
        self.sandboxes.read().unwrap().keys().cloned().collect()
    }

    /// Get sandbox profile
    pub fn get_profile(&self, name: &str) -> Option<SandboxConfig> {
        self.profiles.read().unwrap().get(name).cloned()
    }

    /// Add or update a profile
    pub fn set_profile(&self, name: String, config: SandboxConfig) {
        self.profiles.write().unwrap().insert(name, config);
    }

    /// List all profiles
    pub fn list_profiles(&self) -> Vec<String> {
        self.profiles.read().unwrap().keys().cloned().collect()
    }

    /// Get sandbox info for an app
    pub async fn get_sandbox_info(&self, app_id: &str) -> SecurityResult<Option<SandboxInfo>> {
        // Look up the sandbox scoped to this app. An unknown app ID has
        // no sandbox (fail closed) instead of inheriting a default.
        let sandboxes = self.sandboxes.read().unwrap();
        match sandboxes.get(app_id) {
            Some(handle) => Ok(Some(sandbox_handle_to_info(handle))),
            None => Ok(None),
        }
    }
}

impl Default for SandboxManager {
    fn default() -> Self {
        Self::new().unwrap_or_else(|_| Self {
            sandboxes: Arc::new(RwLock::new(HashMap::new())),
            profiles: Arc::new(RwLock::new(HashMap::new())),
            next_id: Arc::new(std::sync::atomic::AtomicU64::new(1)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_profile_dropped_capabilities_have_no_duplicates() {
        let manager = SandboxManager::new().expect("SandboxManager::new");
        let minimal = manager
            .get_profile("minimal")
            .expect("minimal profile must be registered");

        let mut seen = std::collections::HashSet::new();
        for cap in &minimal.dropped_capabilities {
            assert!(
                seen.insert(cap.clone()),
                "duplicate dropped capability in minimal profile: {cap}"
            );
        }
    }

    #[test]
    fn minimal_profile_still_drops_security_critical_capabilities() {
        let manager = SandboxManager::new().expect("SandboxManager::new");
        let minimal = manager
            .get_profile("minimal")
            .expect("minimal profile must be registered");

        let dropped: std::collections::HashSet<&str> = minimal
            .dropped_capabilities
            .iter()
            .map(|s| s.as_str())
            .collect();

        // Capabilities that must never survive into the Android container.
        for required in [
            "CAP_SYS_ADMIN",
            "CAP_SYS_MODULE",
            "CAP_SYS_RAWIO",
            "CAP_SYS_PTRACE",
            "CAP_SYS_BOOT",
            "CAP_BPF",
            "CAP_MAC_ADMIN",
        ] {
            assert!(
                dropped.contains(required),
                "{required} must be in minimal.dropped_capabilities"
            );
        }
    }

    #[test]
    fn minimal_profile_disables_network_namespace() {
        let manager = SandboxManager::new().expect("SandboxManager::new");
        let minimal = manager
            .get_profile("minimal")
            .expect("minimal profile must be registered");

        assert!(!minimal.network_namespace);
        assert!(minimal.capabilities.is_empty());
    }

    #[tokio::test]
    async fn start_sandbox_fails_closed_instead_of_simulating_active_state() {
        let manager = SandboxManager::new().expect("SandboxManager::new");
        let handle = manager
            .create_sandbox(SandboxConfig::default())
            .await
            .expect("create sandbox record");
        let error = manager
            .start_sandbox(&handle.sandbox_id)
            .await
            .expect_err("unimplemented host sandbox must fail closed");
        assert!(error.to_string().contains("not implemented"));
        assert_eq!(
            manager.get_state(&handle.sandbox_id).await.unwrap(),
            SandboxState::Unsupported
        );
    }
}
