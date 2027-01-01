use tauri::State;

use crate::app_state::AppState;
use crate::error::{ApiError, CmdResult};
use crate::models::ipc::LogEntry;

#[tauri::command(rename_all = "snake_case")]
pub fn get_log_entries(state: State<'_, AppState>) -> CmdResult<Vec<LogEntry>> {
    state
        .logs
        .lock()
        .map(|value| value.entries())
        .map_err(|_| ApiError::other("log lock poisoned"))
}

#[tauri::command(rename_all = "snake_case")]
pub fn clear_log(state: State<'_, AppState>) -> CmdResult<()> {
    state
        .logs
        .lock()
        .map_err(|_| ApiError::other("log lock poisoned"))?
        .clear();
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_log(state: State<'_, AppState>, path: String) -> CmdResult<()> {
    let lines = state
        .logs
        .lock()
        .map_err(|_| ApiError::other("log lock poisoned"))?
        .entries()
        .into_iter()
        .map(|entry| entry.line)
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&path, lines).map_err(ApiError::from)?;
    let basename = std::path::Path::new(&path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path.as_str());
    crate::logging::log(&state, format!("Saved log to {basename}."), None);
    Ok(())
}
