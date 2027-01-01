use tauri::{AppHandle, State};

use crate::app_state::AppState;
use crate::error::{ApiError, CmdResult};
use crate::models::ipc::UpdaterState;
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
