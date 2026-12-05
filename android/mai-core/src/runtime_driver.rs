//! Android runtime driver trait.
//!
//! This trait defines the process-lifecycle contract between `mai-core`'s
//! application state machine and a concrete Android runtime (e.g.
//! `mai-android-runtime::AndroidRuntime`). By defining the trait here, `mai-core`
//! stays free of input/audio bridge dependencies, and `mai-android-runtime` can
//! implement the trait without creating a circular dependency.

use super::{AppId, AppState, MaiError, MaiResult};

/// Contract for launching and stopping Android applications.
///
/// Implementors bind `MaiRuntime` start/stop commands to real Android processes
/// (e.g. `am start` / `am force-stop` inside a Waydroid/LXC container).
#[async_trait::async_trait]
pub trait AndroidRuntimeDriver: Send + Sync {
    /// Launch an Android application. Returns the process PID on success.
    async fn launch_app(&self, app_id: &AppId) -> MaiResult<u32>;

    /// Stop an Android application.
    async fn stop_app(&self, app_id: &AppId) -> MaiResult<()>;

    /// Pause an Android application.
    async fn pause_app(&self, app_id: &AppId) -> MaiResult<()>;

    /// Resume an Android application.
    async fn resume_app(&self, app_id: &AppId) -> MaiResult<()>;

    /// Get the PID of a running application, if known.
    async fn app_pid(&self, app_id: &AppId) -> MaiResult<Option<u32>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    // A no-op driver to confirm the trait is object-safe and constructible.
    struct NoopDriver;

    #[async_trait::async_trait]
    impl AndroidRuntimeDriver for NoopDriver {
        async fn launch_app(&self, _app_id: &AppId) -> MaiResult<u32> {
            Err(MaiError::ResourceUnavailable("no container".to_string()))
        }
        async fn stop_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Err(MaiError::ResourceUnavailable("no container".to_string()))
        }
        async fn pause_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Err(MaiError::ResourceUnavailable("no container".to_string()))
        }
        async fn resume_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Err(MaiError::ResourceUnavailable("no container".to_string()))
        }
        async fn app_pid(&self, _app_id: &AppId) -> MaiResult<Option<u32>> {
            Ok(None)
        }
    }

    #[test]
    fn noop_driver_is_object_safe() {
        let _driver: Box<dyn AndroidRuntimeDriver> = Box::new(NoopDriver);
    }
}
