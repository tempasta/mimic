use tauri::State;

use crate::app_state::AppState;
use crate::commands::macros::{
    emit_profiles_changed, find_profile, find_profile_index, persist_state, push_undo, set_selected,
};
use crate::error::{ApiError, CmdResult};
use crate::models::ipc::{CleanPreview, CleanResult, ExportResult, ImportPreview, ImportResult};
use crate::models::profile::{Profile, StateFile};

#[tauri::command(rename_all = "snake_case")]
pub fn create_profile(state: State<'_, AppState>, name: String) -> CmdResult<Profile> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(ApiError::validation("Profile name cannot be empty."));
    }
    {
        let state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        if state_file
            .profiles
            .iter()
            .any(|profile| profile.name == name)
        {
            return Err(ApiError::validation(format!(
                "A profile named '{name}' already exists."
            )));
        }
    }
    push_undo(&state);
    let profile = Profile::new(name.clone());
    {
        let mut state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        state_file.profiles.push(profile.clone());
        state_file.active_profile = name.clone();
    }
    persist_state(&state)?;
    set_selected(&state, None);
    state.set_dirty(true);
    emit_profiles_changed(&state);
    crate::logging::log(&state, format!("Created profile '{name}'."), None);
    Ok(profile)
}

#[tauri::command(rename_all = "snake_case")]
pub fn rename_profile(
    state: State<'_, AppState>,
    old_name: String,
    new_name: String,
) -> CmdResult<Profile> {
    let new_name = new_name.trim().to_string();
    if new_name.is_empty() {
        return Err(ApiError::validation("Profile name cannot be empty."));
    }
    let updated = {
        let state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let profile = find_profile(&state_file, &old_name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{old_name}' not found.")))?;
        if new_name != old_name
            && state_file
                .profiles
                .iter()
                .any(|profile| profile.name == new_name)
        {
            return Err(ApiError::validation(format!(
                "A profile named '{new_name}' already exists."
            )));
        }
        if new_name == old_name {
            return Ok(profile.clone());
        }
        profile.clone()
    };
    push_undo(&state);
    {
        let mut state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let index = find_profile_index(&state_file, &old_name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{old_name}' not found.")))?;
        state_file.profiles[index].name = new_name.clone();
        if state_file.active_profile == old_name {
            state_file.active_profile = new_name.clone();
        }
    }
    {
        let mut stats = state
            .stats
            .lock()
            .map_err(|_| ApiError::other("stats lock poisoned"))?;
        crate::storage::stats_store::rename_profile(&mut stats, &old_name, &new_name);
        let _ = crate::storage::stats_store::save_stats(&stats);
    }
    persist_state(&state)?;
    let mut renamed = updated;
    renamed.name = new_name.clone();
    state.set_dirty(true);
    emit_profiles_changed(&state);
    crate::logging::log(
        &state,
        format!("Renamed profile '{old_name}' -> '{new_name}'."),
        None,
    );
    Ok(renamed)
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_profile(state: State<'_, AppState>, name: String) -> CmdResult<()> {
    {
        let state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        if find_profile_index(&state_file, &name).is_none() {
            return Err(ApiError::not_found(format!("Profile '{name}' not found.")));
        }
    }
    push_undo(&state);
    state.runner.stop_all();
    {
        let mut stats = state
            .stats
            .lock()
            .map_err(|_| ApiError::other("stats lock poisoned"))?;
        crate::storage::stats_store::forget_profile(&mut stats, &name);
        let _ = crate::storage::stats_store::save_stats(&stats);
    }
    let next_selected = {
        let mut state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let index = find_profile_index(&state_file, &name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{name}' not found.")))?;
        state_file.profiles.remove(index);
        if state_file.profiles.is_empty() {
            state_file.profiles.push(Profile::new("Default"));
        }
        state_file.active_profile = state_file.profiles[0].name.clone();
        state_file.profiles[0]
            .macros
            .first()
            .map(|macro_def| macro_def.name.clone())
    };
    persist_state(&state)?;
    set_selected(&state, next_selected);
    state.set_dirty(true);
    emit_profiles_changed(&state);
    crate::logging::log(&state, format!("Deleted profile '{name}'."), None);
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn select_profile(state: State<'_, AppState>, name: String) -> CmdResult<StateFile> {
    state.runner.stop_all();
    let (result, first_macro) = {
        let mut state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let index = find_profile_index(&state_file, &name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{name}' not found.")))?;
        state_file.active_profile = name;
        let first_macro = state_file.profiles[index]
            .macros
            .first()
            .map(|macro_def| macro_def.name.clone());
        (state_file.clone(), first_macro)
    };
    set_selected(&state, first_macro);
    state.set_dirty(true);
    emit_profiles_changed(&state);
    Ok(result)
}

#[tauri::command(rename_all = "snake_case")]
pub fn export_profile(state: State<'_, AppState>, profile_name: String) -> CmdResult<ExportResult> {
    let profile = {
        let state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        find_profile(&state_file, &profile_name)
            .cloned()
            .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?
    };
    let encoded =
        crate::storage::import_export::export_profile_b64(&profile).map_err(ApiError::from)?;
    crate::logging::log(
        &state,
        format!("Exported profile '{}'.", profile.name),
        None,
    );
    Ok(ExportResult {
        kind: "profile".to_string(),
        name: profile.name,
        encoded,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn export_macro(
    state: State<'_, AppState>,
    profile_name: String,
    macro_name: String,
) -> CmdResult<ExportResult> {
    let macro_def = {
        let state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let profile = find_profile(&state_file, &profile_name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?;
        profile
            .macros
            .iter()
            .find(|macro_def| macro_def.name == macro_name)
            .cloned()
            .ok_or_else(|| ApiError::not_found(format!("Macro '{macro_name}' not found.")))?
    };
    let encoded =
        crate::storage::import_export::export_macro_b64(&macro_def).map_err(ApiError::from)?;
    crate::logging::log(
        &state,
        format!("Exported macro '{}'.", macro_def.name),
        Some(macro_def.name.clone()),
    );
    Ok(ExportResult {
        kind: "macro".to_string(),
        name: macro_def.name,
        encoded,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn preview_import(encoded: String) -> CmdResult<ImportPreview> {
    crate::storage::import_export::preview_import(&encoded).map_err(ApiError::from)
}

#[tauri::command(rename_all = "snake_case")]
pub fn apply_import(state: State<'_, AppState>, encoded: String) -> CmdResult<ImportResult> {
    let payload = crate::storage::import_export::decode_import(&encoded).map_err(ApiError::from)?;
    push_undo(&state);
    let (result, state_snapshot) = {
        let mut state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let result = crate::storage::import_export::apply_decoded_import(&payload, &mut state_file)
            .map_err(ApiError::from)?;
        (result, state_file.clone())
    };
    crate::storage::state_store::save_state(&state_snapshot).map_err(ApiError::from)?;
    if result.kind == "macro" {
        let selected = state
            .selected_macro
            .lock()
            .ok()
            .and_then(|value| value.clone());
        if selected.is_none() {
            set_selected(&state, result.macro_names.first().cloned());
        }
    } else {
        set_selected(&state, None);
    }
    state.set_dirty(true);
    emit_profiles_changed(&state);
    let message = if result.kind == "profile" {
        format!(
            "Imported profile '{}' ({} macro(s)).",
            result.profile_name, result.imported_count
        )
    } else {
        format!(
            "Imported {} macro(s) into profile '{}'.",
            result.imported_count, result.profile_name
        )
    };
    crate::logging::log(&state, message, None);
    Ok(result)
}

#[tauri::command(rename_all = "snake_case")]
pub fn preview_clean_unused_images(
    state: State<'_, AppState>,
    profile_name: String,
) -> CmdResult<CleanPreview> {
    let profile = {
        let state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        find_profile(&state_file, &profile_name)
            .cloned()
            .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?
    };
    crate::storage::assets::preview_unused_images(&profile_name, &profile.macros)
        .map_err(ApiError::from)
}

#[tauri::command(rename_all = "snake_case")]
pub fn clean_unused_images(
    state: State<'_, AppState>,
    profile_name: String,
) -> CmdResult<CleanResult> {
    let profile = {
        let state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        find_profile(&state_file, &profile_name)
            .cloned()
            .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?
    };
    let result = crate::storage::assets::clean_unused_images(&profile_name, &profile.macros)
        .map_err(ApiError::from)?;
    crate::logging::log(
        &state,
        format!(
            "Removed {} unused image(s) from '{}'.",
            result.removed, profile_name
        ),
        None,
    );
    Ok(result)
}
