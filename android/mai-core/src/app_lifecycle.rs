//! Application lifecycle management

use std::collections::{HashMap, hash_map::Entry};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;
use tokio::sync::RwLock;

use super::{AppHandle, AppId, WindowId};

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

        let handle = Arc::new(AppHandle::new(config.app_id.clone(), config.clone()));
        let mut apps = self.apps.write().await;
        match apps.entry(app_id.clone()) {
            Entry::Occupied(_) => {
                return Err(super::MaiError::AppAlreadyRunning(app_id.0));
            }
            Entry::Vacant(entry) => {
                entry.insert(handle.clone());
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppConfig;

    #[tokio::test]
    async fn concurrent_create_app_rejects_duplicate_without_overwriting() {
        let manager = AppLifecycleManager::new();
        let config = AppConfig::default();

        let (first, second) = tokio::join!(
            manager.create_app(config.clone()),
            manager.create_app(config),
        );

        assert_ne!(first.is_ok(), second.is_ok());
        let winner = first
            .as_ref()
            .ok()
            .or_else(|| second.as_ref().ok())
            .unwrap();
        let stored = manager.get_app(&winner.app_id).await.unwrap();
        assert!(Arc::ptr_eq(winner, &stored));
        assert_eq!(manager.app_count().await, 1);
    }
}
