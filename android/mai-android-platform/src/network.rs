//! Network management for Android containers

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{RwLock, mpsc};
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use super::{
    AndroidPlatformConfig, AndroidPlatformError, BridgeConfig, IptablesRule, NetworkConfig,
    NetworkMode, PortMapping, Protocol,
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
            .args(["-w", &format!("net.bridge.bridge-nf-call-iptables=1")])
            .output()
            .await;

        let _ = tokio::process::Command::new("sysctl")
            .args(["-w", &format!("net.bridge.bridge-nf-call-ip6tables=1")])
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
