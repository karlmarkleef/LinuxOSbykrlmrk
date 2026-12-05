//! Notification manager for MAI Notification Bridge

use crate::{
    AndroidNotification, NotificationBridgeError, NotificationConfig, NotificationPriority,
    Visibility,
};
use std::collections::HashMap;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};

/// Notification manager
pub struct NotificationManager {
    android_listener: Arc<crate::android_listener::AndroidNotificationListener>,
    wayland_notifier: Arc<crate::wayland_notifications::WaylandNotifier>,
    config: NotificationConfig,
    pending_notifications: Arc<RwLock<HashMap<String, AndroidNotification>>>,
    history: Arc<RwLock<VecDeque<AndroidNotification>>>,
    running: Arc<AtomicBool>,
}

impl NotificationManager {
    pub fn new(config: NotificationConfig) -> Result<Self, NotificationBridgeError> {
        Ok(Self {
            android_listener: Arc::new(crate::android_listener::AndroidNotificationListener::new()?),
            wayland_notifier: Arc::new(crate::wayland_notifications::WaylandNotifier::new()?),
            config,
            pending_notifications: Arc::new(RwLock::new(HashMap::new())),
            history: Arc::new(RwLock::new(VecDeque::with_capacity(1000))),
            running: Arc::new(AtomicBool::new(false)),
        })
    }

    pub async fn start(&self) -> Result<(), NotificationBridgeError> {
        info!("Starting Notification Bridge");

        // Start Android listener
        self.android_listener.start().await?;

        // Start Wayland notifier
        self.wayland_notifier.start().await?;

        // Start processing loop
        let pending = self.pending_notifications.clone();
        let running = self.running.clone();
        tokio::spawn(async move {
            Self::process_loop(pending, running).await;
        });

        self.running.store(true, Ordering::Relaxed);
        info!("Notification Bridge started");
        Ok(())
    }

    pub async fn stop(&self) -> Result<(), NotificationBridgeError> {
        info!("Stopping Notification Bridge");
        self.running.store(false, Ordering::Relaxed);
        self.android_listener.stop().await?;
        self.wayland_notifier.stop().await?;
        Ok(())
    }

    async fn process_loop(
        pending: Arc<RwLock<HashMap<String, AndroidNotification>>>,
        running: Arc<AtomicBool>,
    ) {
        let mut interval = tokio::time::interval(Duration::from_millis(100));

        while running.load(Ordering::Relaxed) {
            interval.tick().await;

            let notifications = {
                let mut pending = pending.write().await;
                pending.drain().collect::<Vec<_>>()
            };

            for notification in notifications {
                // Forward to Wayland - notification is (key, value) tuple from drain()
                if let Err(e) = Self::forward_to_wayland(&notification.1).await {
                    error!("Failed to forward notification: {}", e);
                }
            }
        }
    }

    async fn forward_to_wayland(
        notification: &AndroidNotification,
    ) -> Result<(), NotificationBridgeError> {
        // Send via D-Bus to Wayland notification daemon
        // This would use the freedesktop.org notification spec
        Ok(())
    }

    /// Send a notification from Android to Wayland
    pub async fn send_notification(
        &self,
        notification: AndroidNotification,
    ) -> Result<(), NotificationBridgeError> {
        // Add to history
        self.history.write().await.push_back(notification.clone());
        if self.history.read().await.len() > 1000 {
            self.history.write().await.pop_front();
        }

        // Queue for delivery
        self.pending_notifications
            .write()
            .await
            .insert(notification.key.clone(), notification.clone());

        Ok(())
    }

    /// Dismiss a notification
    pub async fn dismiss_notification(&self, key: &str) -> Result<(), NotificationBridgeError> {
        self.pending_notifications.write().await.remove(key);

        // Also dismiss on Wayland side
        // Would send D-Bus CloseNotification
        Ok(())
    }

    /// Get notification history
    pub async fn get_history(&self, limit: usize) -> Vec<AndroidNotification> {
        self.history
            .read()
            .await
            .iter()
            .rev()
            .take(limit)
            .cloned()
            .collect()
    }
}

impl Default for NotificationManager {
    fn default() -> Self {
        Self::new(NotificationConfig::default()).unwrap()
    }
}
