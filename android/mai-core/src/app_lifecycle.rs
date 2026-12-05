//! Application lifecycle management

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{RwLock, mpsc};
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use super::{AppConfig, AppHandle, AppId, AppRuntimeInfo, AppState, MaiError, MaiResult, WindowId};

/// Application lifecycle manager
pub struct AppLifecycleManager {
    apps: Arc<RwLock<HashMap<AppId, Arc<AppHandle>>>>,
    next_window_id: AtomicU64,
}

impl AppLifecycleManager {
    pub fn new() -> Self {
        Self {
            apps: Arc::new(RwLock::new(HashMap::new())),
            next_window_id: AtomicU64::new(1),
        }
    }

    /// Create a new application handle
    pub async fn create_app(
        &self,
        config: super::AppConfig,
    ) -> Result<Arc<AppHandle>, super::MaiError> {
        let app_id = config.app_id.clone();

        // Check if app already exists
        if self.apps.read().await.contains_key(&config.app_id) {
            return Err(super::MaiError::AppAlreadyRunning(config.app_id.0));
        }

        let handle = Arc::new(AppHandle::new(config.app_id.clone(), config.clone()));

        self.apps
            .write()
            .await
            .insert(config.app_id.clone(), handle.clone());
        Ok(handle)
    }

    /// Get an application handle by ID
    pub async fn get_app(&self, app_id: &AppId) -> Option<Arc<AppHandle>> {
        self.apps.read().await.get(app_id).cloned()
    }

    /// Remove an application
    pub async fn remove_app(&self, app_id: &AppId) -> bool {
        self.apps.write().await.remove(app_id).is_some()
    }

    /// List all registered applications
    pub async fn list_apps(&self) -> Vec<AppId> {
        self.apps.read().await.keys().cloned().collect()
    }

    /// Get next window ID
    pub fn next_window_id(&self) -> WindowId {
        WindowId(self.next_window_id.fetch_add(1, Ordering::Relaxed))
    }

    /// Get application count
    pub async fn app_count(&self) -> usize {
        self.apps.read().await.len()
    }
}

impl Default for AppLifecycleManager {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for AppLifecycleManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Use try_read to avoid async in Debug impl
        let count = self.apps.try_read().map(|apps| apps.len()).unwrap_or(0);
        f.debug_struct("AppLifecycleManager")
            .field("app_count", &count)
            .finish()
    }
}

use std::collections::hash_map::Entry;
