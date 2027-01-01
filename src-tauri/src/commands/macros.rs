use tauri::State;

use crate::app_state::AppState;
use crate::error::{ApiError, CmdResult};
use crate::models::action::Action;
use crate::models::ipc::{AdvancedTriggerPatch, RecoveryInfo, SaveResult};
use crate::models::profile::{Macro, StateFile};

#[tauri::command(rename_all = "snake_case")]
pub fn create_macro(
    _state: State<'_, AppState>,
    _profile_name: String,
    name: String,
) -> CmdResult<Macro> {
    Ok(Macro::default_enabled(name))
}

#[tauri::command(rename_all = "snake_case")]
pub fn duplicate_macro(
    _state: State<'_, AppState>,
    _profile_name: String,
    macro_name: String,
) -> CmdResult<Macro> {
    Ok(Macro::default_enabled(format!("{} (2)", macro_name)))
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_macro(
    _state: State<'_, AppState>,
    _profile_name: String,
    _macro_name: String,
) -> CmdResult<()> {
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn rename_macro(
    _state: State<'_, AppState>,
    _profile_name: String,
    _old_name: String,
    new_name: String,
) -> CmdResult<Macro> {
    Ok(Macro::default_enabled(new_name))
}

#[tauri::command(rename_all = "snake_case")]
pub fn update_macro(
    _state: State<'_, AppState>,
    _profile_name: String,
    macro_def: Macro,
) -> CmdResult<Macro> {
    Ok(macro_def)
}

#[tauri::command(rename_all = "snake_case")]
pub fn set_macro_enabled(
    _state: State<'_, AppState>,
    _profile_name: String,
    macro_name: String,
    enabled: bool,
) -> CmdResult<Macro> {
    let mut macro_def = Macro::default_enabled(macro_name);
    macro_def.enabled = enabled;
    Ok(macro_def)
}

#[tauri::command(rename_all = "snake_case")]
pub fn reorder_macros(
    _state: State<'_, AppState>,
    _profile_name: String,
    macro_names: Vec<String>,
) -> CmdResult<Vec<Macro>> {
    Ok(macro_names
        .into_iter()
        .map(Macro::default_enabled)
        .collect())
}

#[tauri::command(rename_all = "snake_case")]
pub fn update_macro_advanced(
    _state: State<'_, AppState>,
    _profile_name: String,
    macro_name: String,
    _patch: AdvancedTriggerPatch,
) -> CmdResult<Macro> {
    Ok(Macro::default_enabled(macro_name))
}

#[tauri::command(rename_all = "snake_case")]
pub fn clear_trigger_image(
    _state: State<'_, AppState>,
    _profile_name: String,
    macro_name: String,
) -> CmdResult<Macro> {
    Ok(Macro::default_enabled(macro_name))
}

#[tauri::command(rename_all = "snake_case")]
pub fn normalize_action(action: Action, _depth: u32) -> CmdResult<Action> {
    Ok(action)
}

#[tauri::command(rename_all = "snake_case")]
pub fn validate_hotkey(_spec: String) -> CmdResult<bool> {
    Ok(true)
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_all(state: State<'_, AppState>) -> CmdResult<SaveResult> {
    let state_file = state
        .state
        .lock()
        .map_err(|_| ApiError::other("state lock poisoned"))?;
    let profile = state_file
        .profiles
        .iter()
        .find(|profile| profile.name == state_file.active_profile)
        .or_else(|| state_file.profiles.first());
    let macro_count = profile.map(|value| value.macros.len()).unwrap_or(0);
    Ok(SaveResult {
        profile_count: state_file.profiles.len(),
        active_profile: state_file.active_profile.clone(),
        macro_count,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn undo(state: State<'_, AppState>) -> CmdResult<StateFile> {
    state
        .state
        .lock()
        .map(|value| value.clone())
        .map_err(|_| ApiError::other("state lock poisoned"))
}

#[tauri::command(rename_all = "snake_case")]
pub fn redo(state: State<'_, AppState>) -> CmdResult<StateFile> {
    state
        .state
        .lock()
        .map(|value| value.clone())
        .map_err(|_| ApiError::other("state lock poisoned"))
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_recovery_info(state: State<'_, AppState>) -> CmdResult<RecoveryInfo> {
    Ok(state.recovery_info())
}

#[tauri::command(rename_all = "snake_case")]
pub fn recover_unsaved(state: State<'_, AppState>) -> CmdResult<StateFile> {
    state
        .state
        .lock()
        .map(|value| value.clone())
        .map_err(|_| ApiError::other("state lock poisoned"))
}

#[tauri::command(rename_all = "snake_case")]
pub fn discard_recovery() -> CmdResult<()> {
    crate::storage::recovery::clear_recovery().map_err(ApiError::from)
}
