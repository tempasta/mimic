use tauri::State;

use crate::app_state::AppState;
use crate::error::{ApiError, CmdResult};
use crate::models::ipc::{CleanPreview, CleanResult, ExportResult, ImportPreview, ImportResult};
use crate::models::profile::{Profile, StateFile};

#[tauri::command(rename_all = "snake_case")]
pub fn create_profile(_state: State<'_, AppState>, name: String) -> CmdResult<Profile> {
    Ok(Profile::new(name))
}

#[tauri::command(rename_all = "snake_case")]
pub fn rename_profile(
    _state: State<'_, AppState>,
    _old_name: String,
    new_name: String,
) -> CmdResult<Profile> {
    Ok(Profile::new(new_name))
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_profile(_state: State<'_, AppState>, _name: String) -> CmdResult<()> {
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn select_profile(state: State<'_, AppState>, _name: String) -> CmdResult<StateFile> {
    state
        .state
        .lock()
        .map(|value| value.clone())
        .map_err(|_| ApiError::other("state lock poisoned"))
}

#[tauri::command(rename_all = "snake_case")]
pub fn export_profile(
    _state: State<'_, AppState>,
    profile_name: String,
) -> CmdResult<ExportResult> {
    Ok(ExportResult {
        kind: "profile".to_string(),
        name: profile_name,
        encoded: String::new(),
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn export_macro(
    _state: State<'_, AppState>,
    _profile_name: String,
    macro_name: String,
) -> CmdResult<ExportResult> {
    Ok(ExportResult {
        kind: "macro".to_string(),
        name: macro_name,
        encoded: String::new(),
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn preview_import(_encoded: String) -> CmdResult<ImportPreview> {
    Err(ApiError::not_implemented(
        "preview_import is implemented by the storage track",
    ))
}

#[tauri::command(rename_all = "snake_case")]
pub fn apply_import(_state: State<'_, AppState>, _encoded: String) -> CmdResult<ImportResult> {
    Err(ApiError::not_implemented(
        "apply_import is implemented by the storage track",
    ))
}

#[tauri::command(rename_all = "snake_case")]
pub fn preview_clean_unused_images(
    _state: State<'_, AppState>,
    _profile_name: String,
) -> CmdResult<CleanPreview> {
    Ok(CleanPreview {
        unused_count: 0,
        paths: Vec::new(),
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn clean_unused_images(
    _state: State<'_, AppState>,
    _profile_name: String,
) -> CmdResult<CleanResult> {
    Ok(CleanResult { removed: 0 })
}
