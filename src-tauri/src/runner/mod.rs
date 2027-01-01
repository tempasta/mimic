use tauri::Emitter;

use crate::app_state::AppState;
use crate::models::ipc::{LogEntry, UpdaterState};

pub mod actions;
pub mod conditions;
pub mod hotkeys;
pub mod manager;
pub mod system_actions;
pub mod updater;
pub mod webhook;
pub mod worker;

pub use hotkeys::HotkeyManager;
pub use manager::RunnerManager;

/// Append a line to the shared log buffer and notify the frontend.
pub fn log_state(
    state: &AppState,
    message: impl Into<String>,
    macro_name: Option<String>,
) -> LogEntry {
    let entry = crate::logging::log(state, message, macro_name);
    if let Ok(guard) = state.app_handle.lock() {
        if let Some(app) = guard.as_ref() {
            let _ = app.emit("log-entry", &entry);
        }
    }
    entry
}

pub fn default_updater_state() -> UpdaterState {
    UpdaterState::default()
}
