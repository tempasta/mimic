use tauri::State;

use crate::app_state::AppState;
use crate::error::{ApiError, CmdResult};
use crate::models::ipc::UpdaterState;

#[tauri::command(rename_all = "snake_case")]
pub fn get_updater_state(state: State<'_, AppState>) -> CmdResult<UpdaterState> {
    state
        .updater
        .lock()
        .map(|value| value.clone())
        .map_err(|_| ApiError::other("updater lock poisoned"))
}

#[tauri::command(rename_all = "snake_case")]
pub fn start_update(state: State<'_, AppState>) -> CmdResult<UpdaterState> {
    state
        .updater
        .lock()
        .map(|value| value.clone())
        .map_err(|_| ApiError::other("updater lock poisoned"))
}

#[tauri::command(rename_all = "snake_case")]
pub fn skip_update(_state: State<'_, AppState>) -> CmdResult<()> {
    Ok(())
}
