//! Linux Capabilities management for MAI Security Manager

use crate::{SecurityError, SecurityResult};
use caps::{CapSet, Capability, CapsHashSet};
use std::collections::HashSet;
use tracing::{debug, info, warn};

/// Capability manager for process capability manipulation
pub struct CapabilityManager {
    /// Cached capability sets for processes
    process_caps: std::sync::RwLock<std::collections::HashMap<u32, HashSet<Capability>>>,
}

impl CapabilityManager {
    pub fn new() -> SecurityResult<Self> {
        // Verify we can read capabilities
        let _ = caps::read(None, CapSet::Effective).map_err(|e| {
            SecurityError::CapabilityError(format!("Failed to read capabilities: {}", e))
        })?;

        Ok(Self {
            process_caps: std::sync::RwLock::new(std::collections::HashMap::new()),
        })
    }

    pub async fn initialize(&self) -> SecurityResult<()> {
        info!("Capability manager initialized");
        Ok(())
    }

    /// Get effective capabilities for a process
    pub fn get_process_caps(&self, pid: u32) -> SecurityResult<HashSet<Capability>> {
        // Check cache first
        if let Some(caps) = self.process_caps.read().unwrap().get(&pid) {
            return Ok(caps.clone());
        }

        // Read from /proc/<pid>/status
        let caps = self.read_process_caps(pid)?;
        self.process_caps.write().unwrap().insert(pid, caps.clone());
        Ok(caps)
    }

    fn read_process_caps(&self, pid: u32) -> SecurityResult<HashSet<Capability>> {
        let status_path = format!("/proc/{}/status", pid);
        let content = std::fs::read_to_string(&status_path).map_err(|e| {
            SecurityError::CapabilityError(format!("Failed to read {}: {}", status_path, e))
        })?;

        let mut caps = HashSet::new();
        for line in content.lines() {
            if line.starts_with("CapEff:")
                || line.starts_with("CapPrm:")
                || line.starts_with("CapInh:")
            {
                let hex_str = line.split(':').nth(1).unwrap_or("").trim();
                if let Ok(bitmap) = u64::from_str_radix(hex_str, 16) {
                    for i in 0..64 {
                        if bitmap & (1 << i) != 0 {
                            if let Some(cap) = Self::capability_from_value(i) {
                                caps.insert(cap);
                            }
                        }
                    }
                }
            }
        }
        Ok(caps)
    }

    /// Convert capability value to Capability enum
    fn capability_from_value(value: u32) -> Option<Capability> {
        match value {
            0 => Some(Capability::CAP_CHOWN),
            1 => Some(Capability::CAP_DAC_OVERRIDE),
            2 => Some(Capability::CAP_DAC_READ_SEARCH),
            3 => Some(Capability::CAP_FOWNER),
            4 => Some(Capability::CAP_FSETID),
            5 => Some(Capability::CAP_KILL),
            6 => Some(Capability::CAP_SETGID),
            7 => Some(Capability::CAP_SETUID),
            8 => Some(Capability::CAP_SETPCAP),
            9 => Some(Capability::CAP_LINUX_IMMUTABLE),
            10 => Some(Capability::CAP_NET_BIND_SERVICE),
            11 => Some(Capability::CAP_NET_BROADCAST),
            12 => Some(Capability::CAP_NET_ADMIN),
            13 => Some(Capability::CAP_NET_RAW),
            14 => Some(Capability::CAP_IPC_LOCK),
            15 => Some(Capability::CAP_IPC_OWNER),
            16 => Some(Capability::CAP_SYS_MODULE),
            17 => Some(Capability::CAP_SYS_CHROOT),
            18 => Some(Capability::CAP_SYS_PTRACE),
            19 => Some(Capability::CAP_SYS_PACCT),
            20 => Some(Capability::CAP_SYS_ADMIN),
            21 => Some(Capability::CAP_SYS_BOOT),
            22 => Some(Capability::CAP_SYS_NICE),
            23 => Some(Capability::CAP_SYS_RESOURCE),
            24 => Some(Capability::CAP_SYS_TIME),
            25 => Some(Capability::CAP_SYS_TTY_CONFIG),
            26 => Some(Capability::CAP_MKNOD),
            27 => Some(Capability::CAP_LEASE),
            28 => Some(Capability::CAP_AUDIT_WRITE),
            29 => Some(Capability::CAP_AUDIT_CONTROL),
            30 => Some(Capability::CAP_SETFCAP),
            31 => Some(Capability::CAP_MAC_OVERRIDE),
            32 => Some(Capability::CAP_MAC_ADMIN),
            33 => Some(Capability::CAP_SYSLOG),
            34 => Some(Capability::CAP_WAKE_ALARM),
            35 => Some(Capability::CAP_BLOCK_SUSPEND),
            36 => Some(Capability::CAP_AUDIT_READ),
            37 => Some(Capability::CAP_PERFMON),
            38 => Some(Capability::CAP_BPF),
            39 => Some(Capability::CAP_CHECKPOINT_RESTORE),
            _ => None,
        }
    }

    /// Set effective capabilities for a process (requires CAP_SETPCAP)
    pub fn set_process_capabilities(&self, pid: u32, caps: &[Capability]) -> SecurityResult<()> {
        let mut cap_set = CapsHashSet::new();
        for cap in caps {
            cap_set.insert(*cap);
        }

        caps::set(None, CapSet::Effective, &cap_set).map_err(|e| {
            SecurityError::CapabilityError(format!("Failed to set capabilities: {}", e))
        })?;

        // Update cache
        let mut caps_set = HashSet::new();
        for cap in caps {
            caps_set.insert(*cap);
        }
        self.process_caps.write().unwrap().insert(pid, caps_set);

        Ok(())
    }

    /// Drop capabilities from a process
    pub fn drop_capabilities(&self, pid: u32, caps: &[Capability]) -> SecurityResult<()> {
        let mut current = self.get_process_caps(pid)?;
        for cap in caps {
            current.remove(cap);
        }

        let mut cap_set = CapsHashSet::new();
        for cap in &current {
            cap_set.insert(*cap);
        }

        caps::set(None, CapSet::Effective, &cap_set).map_err(|e| {
            SecurityError::CapabilityError(format!("Failed to drop capabilities: {}", e))
        })?;

        self.process_caps.write().unwrap().insert(pid, current);
        Ok(())
    }

    /// Check if a process has a specific capability
    pub fn has_capability(&self, pid: u32, cap: Capability) -> SecurityResult<bool> {
        let caps = self.get_process_caps(pid)?;
        Ok(caps.contains(&cap))
    }

    /// Get all capabilities for the current process
    pub fn get_current_caps(&self) -> SecurityResult<HashSet<Capability>> {
        let caps = caps::read(None, CapSet::Effective).map_err(|e| {
            SecurityError::CapabilityError(format!("Failed to read capabilities: {}", e))
        })?;

        let mut set = HashSet::new();
        for cap in caps.iter() {
            set.insert(*cap);
        }
        Ok(set)
    }

    /// Check if current process has a capability
    pub fn current_has_cap(&self, cap: Capability) -> SecurityResult<bool> {
        let caps = self.get_current_caps()?;
        Ok(caps.contains(&cap))
    }

    /// Drop all capabilities except those in the keep list
    pub fn drop_all_except(&self, pid: u32, keep: &[Capability]) -> SecurityResult<()> {
        let current = self.get_process_caps(pid)?;
        let keep_set: HashSet<_> = keep.iter().cloned().collect();
        let to_drop: Vec<_> = current.difference(&keep_set).cloned().collect();
        self.drop_capabilities(pid, &to_drop)
    }

    /// Clear cache for a process
    pub fn clear_cache(&self, pid: u32) {
        self.process_caps.write().unwrap().remove(&pid);
    }

    /// Clear all caches
    pub fn clear_all_caches(&self) {
        self.process_caps.write().unwrap().clear();
    }

    /// Get capabilities for an app
    pub async fn get_app_capabilities(&self, app_id: &str) -> SecurityResult<Vec<String>> {
        // In a real implementation, this would query the app's capabilities
        // For now, return a default set
        Ok(vec![
            "CAP_NET_BIND_SERVICE".to_string(),
            "CAP_SYS_RESOURCE".to_string(),
        ])
    }
}

impl Default for CapabilityManager {
    fn default() -> Self {
        Self::new().unwrap_or_else(|_| Self {
            process_caps: std::sync::RwLock::new(std::collections::HashMap::new()),
        })
    }
}
