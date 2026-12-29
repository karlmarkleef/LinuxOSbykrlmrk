//! SELinux management for MAI Security Manager

use crate::{SecurityError, SecurityResult};
use std::path::Path;
use std::process::Command;
use tracing::{debug, info, warn};

/// SELinux enforcement state
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelinuxState {
    /// SELinux is enforcing policies
    Enforcing,
    /// SELinux is permissive (logs but doesn't enforce)
    Permissive,
    /// SELinux is disabled
    Disabled,
    /// SELinux is not available on this system
    Unavailable,
}

/// SELinux context
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelinuxContext {
    pub user: String,
    pub role: String,
    pub type_: String,
    pub level: String,
}

impl SelinuxContext {
    pub fn new(user: String, role: String, type_: String, level: String) -> Self {
        Self {
            user,
            role,
            type_,
            level,
        }
    }

    pub fn as_string(&self) -> String {
        format!("{}:{}:{}:{}", self.user, self.role, self.type_, self.level)
    }

    /// Create a SelinuxContext from a string like "u:r:untrusted_app:s0:c512,c768"
    pub fn from_string(s: &str) -> Self {
        let parts: Vec<&str> = s.split(':').collect();
        if parts.len() >= 4 {
            Self {
                user: parts[0].to_string(),
                role: parts[1].to_string(),
                type_: parts[2].to_string(),
                level: parts[3..].join(":"),
            }
        } else {
            Self::default()
        }
    }
}

impl Default for SelinuxContext {
    fn default() -> Self {
        Self {
            user: "u".to_string(),
            role: "r".to_string(),
            type_: "untrusted_app".to_string(),
            level: "s0".to_string(),
        }
    }
}

/// SELinux manager
pub struct SelinuxManager {
    available: bool,
    state: SelinuxState,
}

impl SelinuxManager {
    pub fn new() -> SecurityResult<Self> {
        let (available, state) = Self::detect_selinux();
        info!("SELinux status: available={}, state={:?}", available, state);
        Ok(Self { available, state })
    }

    /// Detect SELinux availability and enforcement state
    fn detect_selinux() -> (bool, SelinuxState) {
        // Check if SELinux filesystem is mounted
        if !Path::new("/sys/fs/selinux").exists() {
            return (false, SelinuxState::Unavailable);
        }

        // Read enforcement state
        let enforce_path = Path::new("/sys/fs/selinux/enforce");
        if let Ok(content) = std::fs::read_to_string(enforce_path) {
            let state = match content.trim() {
                "1" => SelinuxState::Enforcing,
                "0" => SelinuxState::Permissive,
                _ => SelinuxState::Unavailable,
            };
            return (true, state);
        }

        // Fallback: check sestatus command
        if let Ok(output) = Command::new("sestatus").output() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if stdout.contains("SELinux status:                 enabled") {
                if stdout.contains("Current mode:                 enforcing") {
                    return (true, SelinuxState::Enforcing);
                } else if stdout.contains("Current mode:                 permissive") {
                    return (true, SelinuxState::Permissive);
                }
            }
        }

        (true, SelinuxState::Unavailable)
    }

    pub async fn initialize(&self) -> SecurityResult<()> {
        if !self.available {
            warn!("SELinux not available, security policies will not be enforced");
            return Ok(());
        }

        match self.state {
            SelinuxState::Enforcing => info!("SELinux is enforcing"),
            SelinuxState::Permissive => {
                warn!("SELinux is permissive - policies will be logged but not enforced")
            }
            SelinuxState::Disabled => warn!("SELinux is disabled"),
            SelinuxState::Unavailable => warn!("SELinux state unknown"),
        }
        Ok(())
    }

    pub fn is_available(&self) -> bool {
        self.available
    }

    pub fn get_state(&self) -> SelinuxState {
        self.state
    }

    /// Get the current process's SELinux context
    pub fn get_context(&self, pid: u32) -> SecurityResult<SelinuxContext> {
        if !self.available {
            return Err(SecurityError::SelinuxError(
                "SELinux not available".to_string(),
            ));
        }

        let proc_path = format!("/proc/{}/attr/current", pid);
        let content = std::fs::read_to_string(proc_path).map_err(|e| {
            SecurityError::SelinuxContextError(format!("Failed to read context: {}", e))
        })?;

        let parts: Vec<&str> = content.trim().split(':').collect();
        if parts.len() >= 4 {
            Ok(SelinuxContext::new(
                parts[0].to_string(),
                parts[1].to_string(),
                parts[2].to_string(),
                parts[3..].join(":"),
            ))
        } else {
            Err(SecurityError::SelinuxContextError(
                "Invalid context format".to_string(),
            ))
        }
    }

    /// Set SELinux context for a process (requires CAP_MAC_ADMIN)
    pub fn set_context(&self, pid: u32, context: &SelinuxContext) -> SecurityResult<()> {
        if !self.available {
            return Err(SecurityError::SelinuxError(
                "SELinux not available".to_string(),
            ));
        }

        if self.state != SelinuxState::Enforcing && self.state != SelinuxState::Permissive {
            return Err(SecurityError::SelinuxError(
                "SELinux not in enforcing or permissive mode".to_string(),
            ));
        }

        let proc_path = format!("/proc/{}/attr/current", pid);
        let context_str = context.as_string();

        std::fs::write(&proc_path, &context_str).map_err(|e| {
            SecurityError::SelinuxContextError(format!("Failed to write context: {}", e))
        })?;

        debug!("Set SELinux context for PID {} to {}", pid, context_str);
        Ok(())
    }

    /// Check if SELinux is in enforcing mode
    pub fn is_enforcing(&self) -> bool {
        self.state == SelinuxState::Enforcing
    }

    /// Get SELinux context for an app.
    ///
    /// SELinux contexts are PID-scoped; when SELinux is unavailable on the host
    /// or no per-app context registry exists, report `"unavailable"` / `"unknown"`
    /// rather than fabricating an active Android SELinux label.
    pub async fn get_context_for_app(&self, app_id: &str) -> SecurityResult<String> {
        if !self.available {
            debug!(
                "SELinux unavailable while querying context for app {}",
                app_id
            );
            return Ok("unavailable".to_string());
        }
        debug!("No per-app SELinux context recorded for app {}", app_id);
        Ok("unknown".to_string())
    }
}

impl Default for SelinuxManager {
    fn default() -> Self {
        Self::new().unwrap_or(Self {
            available: false,
            state: SelinuxState::Unavailable,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selinux_context_preserves_mcs_categories() {
        let ctx = SelinuxContext::from_string("u:r:untrusted_app:s0:c512,c768");
        assert_eq!(ctx.level, "s0:c512,c768");
        assert_eq!(ctx.as_string(), "u:r:untrusted_app:s0:c512,c768");
    }

    #[tokio::test]
    async fn unavailable_selinux_does_not_fabricate_android_context() {
        let mgr = SelinuxManager {
            available: false,
            state: SelinuxState::Unavailable,
        };
        assert_eq!(
            mgr.get_context_for_app("org.example.app").await.unwrap(),
            "unavailable"
        );
    }
}
