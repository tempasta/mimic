use std::sync::Mutex;

use crate::app_state::AppState;
use crate::error::ApiError;
use crate::models::ipc::{RunnerSnapshot, StartAllPlan, StartAllResult, UpdaterState};

pub mod actions;
pub mod conditions;
pub mod hotkeys;
pub mod manager;
pub mod system_actions;
pub mod updater;
pub mod webhook;
pub mod worker;

pub struct RunnerManager {
    pub snapshot: Mutex<RunnerSnapshot>,
}

impl Default for RunnerManager {
    fn default() -> Self {
        Self {
            snapshot: Mutex::new(RunnerSnapshot::default()),
        }
    }
}

impl RunnerManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&self) -> RunnerSnapshot {
        self.snapshot
            .lock()
            .map(|value| value.clone())
            .unwrap_or_default()
    }

    pub fn stop_all(&self) {}

    pub fn stop_macro(&self, _profile_name: &str, _macro_name: &str) {}

    pub fn start_macro(
        &self,
        _state: &AppState,
        _profile_name: &str,
        _macro_name: &str,
    ) -> Result<RunnerSnapshot, ApiError> {
        Ok(self.snapshot())
    }

    pub fn toggle_macro(
        &self,
        _state: &AppState,
        _profile_name: &str,
        _macro_name: &str,
    ) -> Result<RunnerSnapshot, ApiError> {
        Ok(self.snapshot())
    }

    pub fn run_once(
        &self,
        _state: &AppState,
        _profile_name: &str,
        _macro_name: &str,
    ) -> Result<RunnerSnapshot, ApiError> {
        Ok(self.snapshot())
    }

    pub fn prepare_start_all(&self, _state: &AppState, _profile_name: &str) -> StartAllPlan {
        StartAllPlan {
            blocked: Vec::new(),
            runnable: Vec::new(),
            health_issues: Vec::new(),
        }
    }

    pub fn start_all(
        &self,
        _state: &AppState,
        _profile_name: &str,
        _proceed_with_issues: bool,
    ) -> Result<StartAllResult, ApiError> {
        Ok(StartAllResult {
            started: 0,
            enabled_count: 0,
            snapshot: self.snapshot(),
        })
    }

    pub fn set_pause_all(&self, paused: bool) -> RunnerSnapshot {
        if let Ok(mut snapshot) = self.snapshot.lock() {
            snapshot.paused = paused;
        }
        self.snapshot()
    }

    pub fn toggle_pause_all(&self) -> RunnerSnapshot {
        let paused = !self.snapshot().paused;
        self.set_pause_all(paused)
    }
}

pub struct HotkeyManager;

impl HotkeyManager {
    pub fn new() -> Self {
        Self
    }

    pub fn start(&self, _app: tauri::AppHandle) {}

    pub fn stop(&self) {}
}

impl Default for HotkeyManager {
    fn default() -> Self {
        Self::new()
    }
}

pub fn default_updater_state() -> UpdaterState {
    UpdaterState::default()
}
