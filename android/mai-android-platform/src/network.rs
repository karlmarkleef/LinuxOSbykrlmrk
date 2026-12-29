//! Network management for Android containers

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;
use tracing::{info, warn};

use super::{
    AndroidPlatformConfig, AndroidPlatformError, BridgeConfig, IptablesRule, NetworkConfig,
    NetworkMode,
};

/// Network manager for Android containers
pub struct NetworkManager {
    config: AndroidPlatformConfig,
    bridges: Arc<RwLock<HashMap<String, BridgeConfig>>>,
    iptables_rules: Arc<RwLock<Vec<IptablesRule>>>,
    container_networks: Arc<RwLock<HashMap<String, NetworkConfig>>>,
    running: Arc<AtomicBool>,
}

impl NetworkManager {
    pub fn new(config: &AndroidPlatformConfig) -> Result<Self, AndroidPlatformError> {
        Ok(Self {
            config: config.clone(),
            bridges: Arc::new(RwLock::new(HashMap::new())),
            iptables_rules: Arc::new(RwLock::new(Vec::new())),
            container_networks: Arc::new(RwLock::new(HashMap::new())),
            running: Arc::new(AtomicBool::new(false)),
        })
    }

    pub async fn initialize(&self) -> Result<(), AndroidPlatformError> {
        info!("Initializing Network Manager");

        // Create default bridge
        self.create_bridge("mai-bridge", "10.0.0.1/24").await?;

        // Enable IP forwarding
        self.enable_ip_forwarding().await?;

        // Setup default iptables rules
        self.setup_iptables().await?;

        self.running.store(true, Ordering::Relaxed);
        info!("Network Manager initialized");
        Ok(())
    }

    /// Create a network bridge
    async fn create_bridge(&self, name: &str, subnet: &str) -> Result<(), AndroidPlatformError> {
        let output = tokio::process::Command::new("ip")
            .args(["link", "add", name, "type", "bridge"])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::NetworkError(e.to_string()))?;

        if !output.status.success() {
            return Err(AndroidPlatformError::NetworkError(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }

        // Set IP address
        let output = tokio::process::Command::new("ip")
            .args(["addr", "add", subnet, "dev", name])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::NetworkError(e.to_string()))?;

        if !output.status.success() {
            return Err(AndroidPlatformError::NetworkError(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }

        // Bring up the bridge
        let output = tokio::process::Command::new("ip")
            .args(["link", "set", name, "up"])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::NetworkError(e.to_string()))?;

        if !output.status.success() {
            return Err(AndroidPlatformError::NetworkError(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }

        // Configure bridge settings
        let _ = tokio::process::Command::new("sysctl")
            .args(["-w", "net.bridge.bridge-nf-call-iptables=1"])
            .output()
            .await;

        let _ = tokio::process::Command::new("sysctl")
            .args(["-w", "net.bridge.bridge-nf-call-ip6tables=1"])
            .output()
            .await;

        self.bridges.write().await.insert(
            name.to_string(),
            BridgeConfig {
                name: name.to_string(),
                subnet: subnet.to_string(),
                gateway: subnet.replace("/24", ".1"),
                dns_servers: vec!["8.8.8.8".to_string(), "1.1.1.1".to_string()],
            },
        );

        Ok(())
    }

    /// Enable IP forwarding
    async fn enable_ip_forwarding(&self) -> Result<(), AndroidPlatformError> {
        let output = tokio::process::Command::new("sysctl")
            .args(["-w", "net.ipv4.ip_forward=1"])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::NetworkError(e.to_string()))?;

        if !output.status.success() {
            return Err(AndroidPlatformError::NetworkError(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }

        let output = tokio::process::Command::new("sysctl")
            .args(["-w", "net.ipv6.conf.all.forwarding=1"])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::NetworkError(e.to_string()))?;

        if !output.status.success() {
            return Err(AndroidPlatformError::NetworkError(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }

        // Make persistent
        let _ = tokio::fs::write(
            "/etc/sysctl.d/99-mai-forwarding.conf",
            "net.ipv4.ip_forward=1\nnet.ipv6.conf.all.forwarding=1\n",
        )
        .await;

        Ok(())
    }

    /// Setup iptables rules
    async fn setup_iptables(&self) -> Result<(), AndroidPlatformError> {
        let rules = vec![
            // NAT for container traffic
            IptablesRule {
                table: "nat".to_string(),
                chain: "POSTROUTING".to_string(),
                rule: "-s 10.0.0.0/24 ! -o mai-bridge -j MASQUERADE".to_string(),
            },
            // Allow forwarded traffic
            IptablesRule {
                table: "filter".to_string(),
                chain: "FORWARD".to_string(),
                rule: "-i mai-bridge -j ACCEPT".to_string(),
            },
            IptablesRule {
                table: "filter".to_string(),
                chain: "FORWARD".to_string(),
                rule: "-o mai-bridge -j ACCEPT".to_string(),
            },
            // Allow established/related
            IptablesRule {
                table: "filter".to_string(),
                chain: "FORWARD".to_string(),
                rule: "-m state --state ESTABLISHED,RELATED -j ACCEPT".to_string(),
            },
        ];

        for rule in &rules {
            let output = tokio::process::Command::new("iptables")
                .args(["-t", &rule.table, "-A", &rule.chain])
                .args(rule.rule.split_whitespace())
                .output()
                .await
                .map_err(|e| AndroidPlatformError::NetworkError(e.to_string()))?;

            if !output.status.success() {
                warn!(
                    "Failed to add iptables rule: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }

            self.iptables_rules.write().await.push(rule.clone());
        }

        Ok(())
    }

    /// Create container network namespace
    pub async fn create_container_network(
        &self,
        container_id: &str,
    ) -> Result<NetworkConfig, AndroidPlatformError> {
        let veth_host = format!("veth{}h", &container_id[..8.min(container_id.len())]);
        let veth_container = format!("veth{}c", &container_id[..8.min(container_id.len())]);

        // Create veth pair
        let output = tokio::process::Command::new("ip")
            .args([
                "link",
                "add",
                &veth_host,
                "type",
                "veth",
                "peer",
                "name",
                &veth_container,
            ])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::NetworkError(e.to_string()))?;

        if !output.status.success() {
            return Err(AndroidPlatformError::NetworkError(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }

        // Add host veth to bridge
        let output = tokio::process::Command::new("ip")
            .args(["link", "set", &veth_host, "master", "mai-bridge"])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::NetworkError(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AndroidPlatformError::NetworkError(stderr.to_string()));
        }

        // Bring up host veth
        let _ = tokio::process::Command::new("ip")
            .args(["link", "set", &veth_host, "up"])
            .output()
            .await;

        // Move container veth to container namespace
        // This will be done in the container context via lxc-attach

        // Generate IP address for container
        let ip_octet = rand::random::<u8>() + 2; // 2-255
        let ip_addr = format!("10.0.0.{}/24", ip_octet);
        let gateway = "10.0.0.1".to_string();

        let net_config = NetworkConfig {
            mode: NetworkMode::Bridge,
            ipv4_address: Some(ip_addr),
            ipv4_gateway: Some(gateway),
            ipv4_subnet: Some("10.0.0.0/24".to_string()),
            ipv6_address: None,
            ipv6_gateway: None,
            ipv6_subnet: None,
            mac_address: Some(format!(
                "02:00:00:{:02x}:{:02x}:{:02x}",
                rand::random::<u8>(),
                rand::random::<u8>(),
                rand::random::<u8>()
            )),
            dns_servers: vec!["8.8.8.8".to_string(), "1.1.1.1".to_string()],
            mtu: 1500,
        };

        self.container_networks
            .write()
            .await
            .insert(container_id.to_string(), net_config.clone());

        Ok(net_config)
    }

    /// Setup container network inside container namespace
    pub async fn setup_container_network(
        &self,
        container_id: &str,
    ) -> Result<(), AndroidPlatformError> {
        let networks = self.container_networks.read().await;
        let net_config = networks
            .get(container_id)
            .ok_or(AndroidPlatformError::ConfigError(format!(
                "No network config for container {}",
                container_id
            )))?
            .clone();

        let veth_container = format!("veth{}c", &container_id[..8.min(container_id.len())]);

        // Configure interface inside container
        let commands = vec![
            vec!["ip", "link", "set", "dev", "eth0", "name", "eth0"],
            vec![
                "ip",
                "addr",
                "add",
                &net_config.ipv4_address.as_ref().unwrap(),
                "dev",
                "eth0",
            ],
            vec!["ip", "link", "set", "dev", "eth0", "up"],
            vec![
                "ip",
                "route",
                "add",
                "default",
                "via",
                &net_config.ipv4_gateway.as_ref().unwrap(),
                "dev",
                "eth0",
            ],
        ];

        for cmd_args in commands {
            let output = tokio::process::Command::new("lxc-attach")
                .args(["-n", container_id, "--"])
                .args(cmd_args)
                .output()
                .await
                .map_err(|e| AndroidPlatformError::LxcError(e.to_string()))?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(AndroidPlatformError::NetworkError(stderr.to_string()));
            }
        }

        Ok(())
    }

    /// Cleanup container network
    pub async fn cleanup_container_network(
        &self,
        container_id: &str,
    ) -> Result<(), AndroidPlatformError> {
        let mut networks = self.container_networks.write().await;
        if let Some(net_config) = networks.remove(container_id) {
            let veth_host = format!("veth{}h", &container_id[..8.min(container_id.len())]);

            // Delete veth pair
            let _ = tokio::process::Command::new("ip")
                .args(["link", "del", &veth_host])
                .output()
                .await;
        }

        Ok(())
    }
}

impl NetworkManager {
    /// Inspect host network availability and capabilities
    pub async fn inspect_host_network(&self) -> Result<HostNetworkInfo, AndroidPlatformError> {
        let mut info = HostNetworkInfo::default();

        // Check if bridge already exists
        let output = tokio::process::Command::new("ip")
            .args(["link", "show", "mai-bridge"])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::NetworkError(e.to_string()))?;

        info.bridge_exists = output.status.success();

        // Check IP forwarding
        let output = tokio::process::Command::new("sysctl")
            .args(["net.ipv4.ip_forward"])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::NetworkError(e.to_string()))?;

        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            info.ipv4_forwarding = stdout.contains("= 1");
        }

        // Check iptables availability
        let output = tokio::process::Command::new("iptables")
            .args(["-L"])
            .output()
            .await;
        info.iptables_available = output.is_ok() && output.unwrap().status.success();

        // Check bridge kernel module
        let output = tokio::process::Command::new("lsmod")
            .args(["bridge"])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::NetworkError(e.to_string()))?;
        info.bridge_module_loaded = output.status.success() && !output.stdout.is_empty();

        // Check veth support
        let output = tokio::process::Command::new("ip")
            .args(["link", "help"])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::NetworkError(e.to_string()))?;
        info.veth_supported = output.status.success();

        // Get available network interfaces
        let output = tokio::process::Command::new("ip")
            .args(["-j", "link", "show"])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::NetworkError(e.to_string()))?;

        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if let Ok(interfaces) = serde_json::from_str::<serde_json::Value>(&stdout)
                && let Some(arr) = interfaces.as_array()
            {
                for iface in arr {
                    if let Some(name) = iface.get("ifname").and_then(|v| v.as_str()) {
                        info.available_interfaces.push(name.to_string());
                    }
                }
            }
        }

        // Check DNS resolution
        info.dns_working = self.check_dns().await;

        Ok(info)
    }

    /// Check DNS resolution capability
    async fn check_dns(&self) -> bool {
        let output = tokio::process::Command::new("getent")
            .args(["hosts", "google.com"])
            .output()
            .await;
        output.is_ok_and(|o| o.status.success())
    }

    /// Validate network configuration for Android runtime
    pub async fn validate_android_network_config(
        &self,
        config: &NetworkConfig,
    ) -> Result<NetworkValidationResult, AndroidPlatformError> {
        let mut result = NetworkValidationResult::default();

        // Validate IP address format
        if let Some(ip) = &config.ipv4_address {
            result.ip_valid = Self::validate_cidr(ip);
        }

        // Validate gateway reachable (basic check)
        if let Some(gw) = &config.ipv4_gateway {
            result.gateway_valid = Self::validate_ip(gw);
        }

        // Validate DNS servers
        for dns in &config.dns_servers {
            if Self::validate_ip(dns) {
                result.valid_dns_servers.push(dns.clone());
            }
        }

        // Check if bridge exists for bridge mode
        if config.mode == NetworkMode::Bridge {
            let output = tokio::process::Command::new("ip")
                .args(["link", "show", "mai-bridge"])
                .output()
                .await
                .map_err(|e| AndroidPlatformError::NetworkError(e.to_string()))?;
            result.bridge_ready = output.status.success();
        }

        // Check MTU
        if config.mtu >= 576 && config.mtu <= 9000 {
            result.mtu_valid = true;
        }

        result.overall_valid = result.ip_valid
            && result.gateway_valid
            && !result.valid_dns_servers.is_empty()
            && result.bridge_ready
            && result.mtu_valid;

        Ok(result)
    }

    /// Validate CIDR notation
    fn validate_cidr(cidr: &str) -> bool {
        let parts: Vec<&str> = cidr.split('/').collect();
        if parts.len() != 2 {
            return false;
        }
        Self::validate_ip(parts[0]) && parts[1].parse::<u8>().is_ok_and(|p| p <= 32)
    }

    /// Validate IP address
    fn validate_ip(ip: &str) -> bool {
        ip.parse::<std::net::IpAddr>().is_ok()
    }

    /// Get network capabilities report
    pub async fn get_capabilities(&self) -> HostNetworkCapabilities {
        let mut caps = HostNetworkCapabilities::default();

        // Check kernel modules
        let modules = ["bridge", "veth", "vhost_net", "vhost_vsock", "br_netfilter"];
        for module in modules {
            let output = tokio::process::Command::new("lsmod")
                .args([module])
                .output()
                .await;
            if let Ok(o) = output
                && o.status.success()
                && !o.stdout.is_empty()
            {
                caps.kernel_modules.push(module.to_string());
            }
        }

        // Check tools
        let tools = ["ip", "iptables", "bridge", "tc", "ethtool"];
        for tool in tools {
            let output = tokio::process::Command::new("which")
                .arg(tool)
                .output()
                .await;
            if let Ok(o) = output
                && o.status.success()
            {
                caps.available_tools.push(tool.to_string());
            }
        }

        // Check sysctl parameters
        let params = [
            ("net.ipv4.ip_forward", "IPv4 forwarding"),
            ("net.ipv6.conf.all.forwarding", "IPv6 forwarding"),
            ("net.bridge.bridge-nf-call-iptables", "Bridge iptables"),
            ("net.bridge.bridge-nf-call-ip6tables", "Bridge ip6tables"),
        ];
        for (param, desc) in params {
            let output = tokio::process::Command::new("sysctl")
                .args([param])
                .output()
                .await;
            if let Ok(o) = output
                && o.status.success()
                && String::from_utf8_lossy(&o.stdout).contains("= 1")
            {
                caps.sysctl_enabled.push(desc.to_string());
            }
        }

        caps
    }
}

/// Host network information
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HostNetworkInfo {
    pub bridge_exists: bool,
    pub ipv4_forwarding: bool,
    pub iptables_available: bool,
    pub bridge_module_loaded: bool,
    pub veth_supported: bool,
    pub available_interfaces: Vec<String>,
    pub dns_working: bool,
}

/// Network validation result
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NetworkValidationResult {
    pub ip_valid: bool,
    pub gateway_valid: bool,
    pub valid_dns_servers: Vec<String>,
    pub bridge_ready: bool,
    pub mtu_valid: bool,
    pub overall_valid: bool,
}

/// Host network capabilities
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HostNetworkCapabilities {
    pub kernel_modules: Vec<String>,
    pub available_tools: Vec<String>,
    pub sysctl_enabled: Vec<String>,
}

impl Default for NetworkManager {
    fn default() -> Self {
        Self {
            config: AndroidPlatformConfig::default(),
            bridges: Arc::new(RwLock::new(HashMap::new())),
            iptables_rules: Arc::new(RwLock::new(Vec::new())),
            container_networks: Arc::new(RwLock::new(HashMap::new())),
            running: Arc::new(AtomicBool::new(false)),
        }
    }
}
