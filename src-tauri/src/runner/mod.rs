use std::sync::Mutex;

use crate::models::ipc::{RunnerSnapshot, UpdaterState};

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
}

pub struct HotkeyManager;

impl HotkeyManager {
    pub fn new() -> Self {
        Self
    }

    pub fn start(&self) {}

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
