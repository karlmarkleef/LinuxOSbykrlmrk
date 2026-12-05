//! Android NotificationListenerService wrapper

use crate::{AndroidNotification, NotificationBridgeError};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::{Mutex, mpsc};
use tracing::{debug, error, info, warn};

/// Android NotificationListenerService wrapper
pub struct AndroidNotificationListener {
    connection: Mutex<Option<tokio::process::Child>>,
    running: Arc<AtomicBool>,
    notification_tx: Mutex<Option<mpsc::UnboundedSender<AndroidNotification>>>,
}

impl AndroidNotificationListener {
    pub fn new() -> Result<Self, NotificationBridgeError> {
        Ok(Self {
            connection: Mutex::new(None),
            running: Arc::new(AtomicBool::new(false)),
            notification_tx: Mutex::new(None),
        })
    }

    pub async fn set_notification_sender(&self, tx: mpsc::UnboundedSender<AndroidNotification>) {
        let mut lock = self.notification_tx.lock().await;
        *lock = Some(tx);
    }

    pub async fn start(&self) -> Result<(), NotificationBridgeError> {
        // Start the Android notification listener service
        // This would typically be an Android service running in the container
        self.running.store(true, Ordering::Relaxed);
        info!("Android Notification Listener started");
        Ok(())
    }

    pub async fn stop(&self) -> Result<(), NotificationBridgeError> {
        self.running.store(false, Ordering::Relaxed);
        let mut conn = self.connection.lock().await;
        if let Some(mut child) = conn.take() {
            child.kill().await?;
        }
        info!("Android Notification Listener stopped");
        Ok(())
    }
}
