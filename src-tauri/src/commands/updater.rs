use tauri::{AppHandle, State};

use crate::app_state::AppState;
use crate::error::{ApiError, CmdResult};
use crate::models::constants::STATE_VERSION;
use crate::models::ipc::UpdaterState;
use crate::models::profile::StateFile;
use crate::runner::updater;

#[tauri::command(rename_all = "snake_case")]
pub fn get_updater_state(state: State<'_, AppState>) -> CmdResult<UpdaterState> {
    state
        .updater
        .lock()
        .map(|value| value.clone())
        .map_err(|_| ApiError::other("updater lock poisoned"))
}

#[tauri::command(rename_all = "snake_case")]
pub fn start_update(app: AppHandle) -> CmdResult<UpdaterState> {
    Ok(updater::begin_update(&app))
}

#[tauri::command(rename_all = "snake_case")]
pub fn skip_update(app: AppHandle) -> CmdResult<()> {
    let _ = updater::skip_update(&app);
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn restart_app(state: State<'_, AppState>, app: AppHandle) -> CmdResult<()> {
    if state.is_dirty() {
        if let Ok(state_file) = state.state.lock() {
            if !state_file.profiles.is_empty() {
                let snapshot = StateFile {
                    version: STATE_VERSION,
                    active_profile: state_file.active_profile.clone(),
                    profiles: state_file.profiles.clone(),
                };
                let _ = crate::storage::recovery::write_recovery(&snapshot);
            }
        }
    }
    state.shutdown();
    if let Ok(mut listener) = state.single_instance.lock() {
        *listener = None;
    }
    app.restart()
}
