//! Application state management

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

/// Application state machine with validation
pub struct AppStateMachine {
    current_state: AppState,
    previous_state: Option<AppState>,
    transition_history: Vec<(AppState, SystemTime)>,
}

impl AppStateMachine {
    pub fn new() -> Self {
        Self {
            current_state: AppState::Stopped,
            previous_state: None,
            transition_history: Vec::new(),
        }
    }

    pub fn current(&self) -> AppState {
        self.current_state
    }

    pub fn previous(&self) -> Option<AppState> {
        self.previous_state
    }

    pub fn history(&self) -> &[(AppState, SystemTime)] {
        &self.transition_history
    }

    /// Attempt to transition to a new state
    pub fn transition(&mut self, new_state: AppState) -> Result<(), super::MaiError> {
        if !self.current_state.can_transition_to(new_state) {
            return Err(super::MaiError::InvalidStateTransition(
                format!("{:?}", self.current_state),
                format!("{:?}", new_state),
            ));
        }

        self.previous_state = Some(self.current_state);
        self.current_state = new_state;
        self.transition_history.push((new_state, SystemTime::now()));
        Ok(())
    }

    /// Force transition (bypass validation - use with caution)
    pub fn force_transition(&mut self, new_state: AppState) {
        self.previous_state = Some(self.current_state);
        self.current_state = new_state;
        self.transition_history.push((new_state, SystemTime::now()));
    }

    /// Reset to initial state
    pub fn reset(&mut self) {
        self.current_state = AppState::Stopped;
        self.previous_state = None;
        self.transition_history.clear();
    }

    /// Get valid next states
    pub fn valid_next_states(&self) -> Vec<super::AppState> {
        self.current_state.valid_next_states()
    }

    /// Check if in a running state
    pub fn is_running(&self) -> bool {
        self.current_state.is_running()
    }

    /// Get time in current state
    pub fn time_in_current_state(&self) -> Option<std::time::Duration> {
        self.transition_history
            .last()
            .map(|(_, time)| SystemTime::now().duration_since(*time).unwrap_or_default())
    }
}

impl Default for AppStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for AppStateMachine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppStateMachine")
            .field("current_state", &self.current_state)
            .field("previous_state", &self.previous_state)
            .field("transition_count", &self.transition_history.len())
            .finish()
    }
}
