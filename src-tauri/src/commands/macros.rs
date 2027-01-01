use std::sync::atomic::Ordering;

use tauri::{Emitter, State};

use crate::app_state::{AppState, UndoSnapshot};
use crate::error::{ApiError, CmdResult};
use crate::models::action::Action;
use crate::models::constants::MAX_CONDITION_DEPTH;
use crate::models::ipc::{AdvancedTriggerPatch, AppSnapshot, RecoveryInfo, SaveResult};
use crate::models::profile::{Macro, StateFile};

pub(crate) const MAX_UNDO: usize = 60;

pub(crate) fn emit_event<T: serde::Serialize + Clone>(state: &AppState, event: &str, payload: T) {
    let handle = state.app_handle.lock().ok().and_then(|guard| guard.clone());
    if let Some(app) = handle {
        let _ = app.emit(event, payload);
    }
}

pub(crate) fn emit_profiles_changed(state: &AppState) {
    let Ok(state_file) = state.state.lock() else {
        return;
    };
    let snapshot = AppSnapshot {
        state: state_file.clone(),
        dirty: state.is_dirty(),
        active_profile: state_file.active_profile.clone(),
    };
    drop(state_file);
    emit_event(state, "profiles-changed", snapshot);
}

pub(crate) fn current_snapshot(state: &AppState) -> Option<UndoSnapshot> {
    let state_file = state.state.lock().ok()?;
    if state_file.profiles.is_empty() {
        return None;
    }
    let macro_name = state
        .selected_macro
        .lock()
        .ok()
        .and_then(|selected| selected.clone());
    Some(UndoSnapshot {
        state: state_file.clone(),
        active_profile: state_file.active_profile.clone(),
        macro_name,
    })
}

pub(crate) fn push_undo(state: &AppState) {
    let Some(snapshot) = current_snapshot(state) else {
        return;
    };
    if let Ok(mut stack) = state.undo_stack.lock() {
        stack.push(snapshot);
        if stack.len() > MAX_UNDO {
            let excess = stack.len() - MAX_UNDO;
            stack.drain(0..excess);
        }
    }
    if let Ok(mut redo) = state.redo_stack.lock() {
        redo.clear();
    }
}

pub(crate) fn persist_state(state: &AppState) -> CmdResult<()> {
    let snapshot = state
        .state
        .lock()
        .map_err(|_| ApiError::other("state lock poisoned"))?
        .clone();
    crate::storage::state_store::save_state(&snapshot).map_err(ApiError::from)
}

fn restore_snapshot(state: &AppState, snapshot: &UndoSnapshot) -> CmdResult<StateFile> {
    state.runner.stop_all();
    if snapshot.state.profiles.is_empty() {
        return state
            .state
            .lock()
            .map(|value| value.clone())
            .map_err(|_| ApiError::other("state lock poisoned"));
    }
    let mut restored = snapshot.state.clone();
    if !restored
        .profiles
        .iter()
        .any(|profile| profile.name == restored.active_profile)
    {
        restored.active_profile = restored.profiles[0].name.clone();
    }
    let selected = snapshot.macro_name.clone().filter(|name| {
        restored
            .profiles
            .iter()
            .find(|profile| profile.name == restored.active_profile)
            .is_some_and(|profile| {
                profile
                    .macros
                    .iter()
                    .any(|macro_def| &macro_def.name == name)
            })
    });
    let result = restored.clone();
    *state
        .state
        .lock()
        .map_err(|_| ApiError::other("state lock poisoned"))? = restored;
    if let Ok(mut selected_guard) = state.selected_macro.lock() {
        *selected_guard = selected;
    }
    state.set_dirty(true);
    emit_profiles_changed(state);
    Ok(result)
}

pub(crate) fn find_profile_index(state_file: &StateFile, name: &str) -> Option<usize> {
    state_file
        .profiles
        .iter()
        .position(|profile| profile.name == name)
}

pub(crate) fn find_profile<'a>(
    state_file: &'a StateFile,
    name: &str,
) -> Option<&'a crate::models::profile::Profile> {
    state_file
        .profiles
        .iter()
        .find(|profile| profile.name == name)
}

pub(crate) fn set_selected(state: &AppState, macro_name: Option<String>) {
    if let Ok(mut selected) = state.selected_macro.lock() {
        *selected = macro_name;
    }
}

fn ensure_macro_exists(state: &AppState, profile_name: &str, macro_name: &str) -> CmdResult<()> {
    let state_file = state
        .state
        .lock()
        .map_err(|_| ApiError::other("state lock poisoned"))?;
    let profile = find_profile(&state_file, profile_name)
        .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?;
    if !profile
        .macros
        .iter()
        .any(|macro_def| macro_def.name == macro_name)
    {
        return Err(ApiError::not_found(format!(
            "Macro '{macro_name}' not found."
        )));
    }
    Ok(())
}

fn default_macro_from_settings(state: &AppState, name: String) -> Macro {
    let settings = state
        .settings
        .lock()
        .ok()
        .map(|value| value.clone())
        .unwrap_or_default();
    let mut macro_def = Macro::default_enabled(name);
    macro_def.trigger.confidence = settings.default_confidence;
    macro_def.trigger.cooldown_seconds = settings.default_cooldown;
    macro_def.trigger.loop_delay = settings.default_loop_delay;
    macro_def.trigger.input_method = settings.default_input_method;
    macro_def
}

#[tauri::command(rename_all = "snake_case")]
pub fn create_macro(
    state: State<'_, AppState>,
    profile_name: String,
    name: String,
) -> CmdResult<Macro> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(ApiError::validation("Macro name cannot be empty."));
    }
    let macro_def = default_macro_from_settings(&state, name.clone());
    {
        let state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        if find_profile_index(&state_file, &profile_name).is_none() {
            return Err(ApiError::not_found(format!(
                "Profile '{profile_name}' not found."
            )));
        }
    }
    push_undo(&state);
    {
        let mut state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let index = find_profile_index(&state_file, &profile_name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?;
        state_file.profiles[index].macros.push(macro_def.clone());
    }
    set_selected(&state, Some(name));
    state.set_dirty(true);
    emit_profiles_changed(&state);
    Ok(macro_def)
}

#[tauri::command(rename_all = "snake_case")]
pub fn duplicate_macro(
    state: State<'_, AppState>,
    profile_name: String,
    macro_name: String,
) -> CmdResult<Macro> {
    let copy = {
        let state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let profile = find_profile(&state_file, &profile_name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?;
        let index = profile
            .macros
            .iter()
            .position(|macro_def| macro_def.name == macro_name)
            .ok_or_else(|| ApiError::not_found(format!("Macro '{macro_name}' not found.")))?;
        let existing: Vec<String> = profile
            .macros
            .iter()
            .map(|macro_def| macro_def.name.clone())
            .collect();
        let mut copy = profile.macros[index].clone();
        copy.name = crate::storage::import_export::unique_macro_name(&copy.name, &existing);
        (index, copy)
    };
    push_undo(&state);
    let (index, copy) = copy;
    {
        let mut state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let profile_index = find_profile_index(&state_file, &profile_name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?;
        let insert_at = (index + 1).min(state_file.profiles[profile_index].macros.len());
        state_file.profiles[profile_index]
            .macros
            .insert(insert_at, copy.clone());
    }
    set_selected(&state, Some(copy.name.clone()));
    state.set_dirty(true);
    emit_profiles_changed(&state);
    crate::logging::log(
        &state,
        format!("Duplicated macro as '{}'.", copy.name),
        Some(copy.name.clone()),
    );
    Ok(copy)
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_macro(
    state: State<'_, AppState>,
    profile_name: String,
    macro_name: String,
) -> CmdResult<()> {
    ensure_macro_exists(&state, &profile_name, &macro_name)?;
    push_undo(&state);
    state.runner.stop_macro(&profile_name, &macro_name);
    let next_selected = {
        let mut state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let profile_index = find_profile_index(&state_file, &profile_name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?;
        let macro_index = state_file.profiles[profile_index]
            .macros
            .iter()
            .position(|macro_def| macro_def.name == macro_name)
            .ok_or_else(|| ApiError::not_found(format!("Macro '{macro_name}' not found.")))?;
        state_file.profiles[profile_index]
            .macros
            .remove(macro_index);
        state_file.profiles[profile_index]
            .macros
            .first()
            .map(|macro_def| macro_def.name.clone())
    };
    {
        let mut stats = state
            .stats
            .lock()
            .map_err(|_| ApiError::other("stats lock poisoned"))?;
        crate::storage::stats_store::forget_macro(&mut stats, &profile_name, &macro_name);
        let _ = crate::storage::stats_store::save_stats(&stats);
    }
    set_selected(&state, next_selected);
    state.set_dirty(true);
    emit_profiles_changed(&state);
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn rename_macro(
    state: State<'_, AppState>,
    profile_name: String,
    old_name: String,
    new_name: String,
) -> CmdResult<Macro> {
    let new_name = new_name.trim().to_string();
    let target = if new_name.is_empty() {
        old_name.clone()
    } else {
        new_name
    };
    let updated = {
        let mut state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let profile_index = find_profile_index(&state_file, &profile_name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?;
        let macro_index = state_file.profiles[profile_index]
            .macros
            .iter()
            .position(|macro_def| macro_def.name == old_name)
            .ok_or_else(|| ApiError::not_found(format!("Macro '{old_name}' not found.")))?;
        state_file.profiles[profile_index].macros[macro_index].name = target.clone();
        state_file.profiles[profile_index].macros[macro_index].clone()
    };
    if target != old_name {
        if let Ok(mut stats) = state.stats.lock() {
            crate::storage::stats_store::rename_macro(
                &mut stats,
                &profile_name,
                &old_name,
                &target,
            );
            let _ = crate::storage::stats_store::save_stats(&stats);
        }
    }
    let selected = state
        .selected_macro
        .lock()
        .ok()
        .and_then(|value| value.clone());
    if selected.as_deref() == Some(old_name.as_str()) {
        set_selected(&state, Some(target));
    }
    state.set_dirty(true);
    emit_profiles_changed(&state);
    Ok(updated)
}

#[tauri::command(rename_all = "snake_case")]
pub fn update_macro(
    state: State<'_, AppState>,
    profile_name: String,
    r#macro: Macro,
) -> CmdResult<Macro> {
    let selected = state
        .selected_macro
        .lock()
        .ok()
        .and_then(|value| value.clone());
    let mut renamed_from: Option<String> = None;
    let updated = {
        let mut state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let profile_index = find_profile_index(&state_file, &profile_name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?;
        let macros = &mut state_file.profiles[profile_index].macros;
        let index = if let Some(index) = macros
            .iter()
            .position(|existing| existing.name == r#macro.name)
        {
            index
        } else if let Some(old_name) = selected.as_deref() {
            let index = macros
                .iter()
                .position(|existing| existing.name == old_name)
                .ok_or_else(|| {
                    ApiError::not_found(format!("Macro '{}' not found.", r#macro.name))
                })?;
            renamed_from = Some(old_name.to_string());
            index
        } else {
            return Err(ApiError::not_found(format!(
                "Macro '{}' not found.",
                r#macro.name
            )));
        };
        macros[index] = r#macro.clone();
        r#macro.clone()
    };
    if let Some(old_name) = renamed_from {
        if let Ok(mut stats) = state.stats.lock() {
            crate::storage::stats_store::rename_macro(
                &mut stats,
                &profile_name,
                &old_name,
                &updated.name,
            );
            let _ = crate::storage::stats_store::save_stats(&stats);
        }
    }
    set_selected(&state, Some(updated.name.clone()));
    state.set_dirty(true);
    emit_profiles_changed(&state);
    Ok(updated)
}

#[tauri::command(rename_all = "snake_case")]
pub fn set_macro_enabled(
    state: State<'_, AppState>,
    profile_name: String,
    macro_name: String,
    enabled: bool,
) -> CmdResult<Macro> {
    let updated = {
        let mut state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let profile_index = find_profile_index(&state_file, &profile_name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?;
        let macro_def = state_file.profiles[profile_index]
            .macros
            .iter_mut()
            .find(|macro_def| macro_def.name == macro_name)
            .ok_or_else(|| ApiError::not_found(format!("Macro '{macro_name}' not found.")))?;
        macro_def.enabled = enabled;
        macro_def.clone()
    };
    state.set_dirty(true);
    emit_profiles_changed(&state);
    Ok(updated)
}

#[tauri::command(rename_all = "snake_case")]
pub fn reorder_macros(
    state: State<'_, AppState>,
    profile_name: String,
    macro_names: Vec<String>,
) -> CmdResult<Vec<Macro>> {
    let reordered = {
        let mut state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let profile_index = find_profile_index(&state_file, &profile_name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?;
        let existing = state_file.profiles[profile_index].macros.clone();
        let mut ordered = Vec::with_capacity(existing.len());
        for name in &macro_names {
            if let Some(macro_def) = existing.iter().find(|macro_def| &macro_def.name == name) {
                if !ordered
                    .iter()
                    .any(|item: &Macro| item.name == macro_def.name)
                {
                    ordered.push(macro_def.clone());
                }
            }
        }
        for macro_def in &existing {
            if !ordered.iter().any(|item| item.name == macro_def.name) {
                ordered.push(macro_def.clone());
            }
        }
        state_file.profiles[profile_index].macros = ordered.clone();
        ordered
    };
    state.set_dirty(true);
    emit_profiles_changed(&state);
    Ok(reordered)
}

#[tauri::command(rename_all = "snake_case")]
pub fn update_macro_advanced(
    state: State<'_, AppState>,
    profile_name: String,
    macro_name: String,
    patch: AdvancedTriggerPatch,
) -> CmdResult<Macro> {
    ensure_macro_exists(&state, &profile_name, &macro_name)?;
    push_undo(&state);
    let updated = {
        let mut state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let profile_index = find_profile_index(&state_file, &profile_name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?;
        let macro_def = state_file.profiles[profile_index]
            .macros
            .iter_mut()
            .find(|macro_def| macro_def.name == macro_name)
            .ok_or_else(|| ApiError::not_found(format!("Macro '{macro_name}' not found.")))?;
        let trigger = &mut macro_def.trigger;
        if !patch.mode.trim().is_empty() {
            trigger.mode = patch.mode.trim().to_string();
        }
        if !patch.match_mode.trim().is_empty() {
            trigger.match_mode = patch.match_mode.trim().to_string();
        }
        trigger.regex = patch.regex;
        trigger.fire_once = patch.fire_once;
        trigger.template_paths = patch.template_paths;
        trigger.max_cycles = patch.max_cycles;
        trigger.stop_after_seconds = if patch.stop_after_seconds.is_finite() {
            patch.stop_after_seconds.max(0.0)
        } else {
            0.0
        };
        trigger.action_delay = if patch.action_delay.is_finite() {
            patch.action_delay.max(0.0)
        } else {
            0.0
        };
        macro_def.hotkey = patch.hotkey.trim().to_string();
        macro_def.clone()
    };
    state.set_dirty(true);
    emit_profiles_changed(&state);
    crate::logging::log(
        &state,
        format!("Updated advanced trigger for '{}'.", updated.name),
        Some(updated.name.clone()),
    );
    Ok(updated)
}

#[tauri::command(rename_all = "snake_case")]
pub fn clear_trigger_image(
    state: State<'_, AppState>,
    profile_name: String,
    macro_name: String,
) -> CmdResult<Macro> {
    ensure_macro_exists(&state, &profile_name, &macro_name)?;
    push_undo(&state);
    let updated = {
        let mut state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let profile_index = find_profile_index(&state_file, &profile_name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?;
        let macro_def = state_file.profiles[profile_index]
            .macros
            .iter_mut()
            .find(|macro_def| macro_def.name == macro_name)
            .ok_or_else(|| ApiError::not_found(format!("Macro '{macro_name}' not found.")))?;
        macro_def.trigger.region = None;
        macro_def.trigger.template_path = String::new();
        macro_def.clone()
    };
    state.set_dirty(true);
    emit_profiles_changed(&state);
    Ok(updated)
}

#[tauri::command(rename_all = "snake_case")]
pub fn normalize_action(action: Action, depth: u32) -> CmdResult<Action> {
    normalize_action_inner(action, depth)
}

fn normalize_action_inner(mut action: Action, depth: u32) -> CmdResult<Action> {
    if action.action_type != "condition" {
        return Ok(action);
    }
    let raw_check = match action.params.get("check") {
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    };
    let lower = raw_check.to_lowercase();
    let check = if lower == "text" || lower == "ocr" {
        "text"
    } else {
        "image"
    };
    action.params.insert(
        "check".to_string(),
        serde_json::Value::String(check.to_string()),
    );
    let confidence = match action.params.get("confidence") {
        Some(serde_json::Value::Number(number)) => number.as_f64(),
        Some(serde_json::Value::String(text)) => text.trim().parse::<f64>().ok(),
        _ => None,
    }
    .filter(|value| value.is_finite())
    .unwrap_or(0.85)
    .clamp(0.0, 1.0);
    action
        .params
        .insert("confidence".to_string(), serde_json::json!(confidence));
    if depth < MAX_CONDITION_DEPTH {
        for branch in ["then", "else"] {
            let Some(serde_json::Value::Array(items)) = action.params.get(branch).cloned() else {
                continue;
            };
            let mut normalized = Vec::new();
            for item in items {
                let Ok(sub) = serde_json::from_value::<Action>(item) else {
                    continue;
                };
                let sub = normalize_action_inner(sub, depth + 1)?;
                normalized.push(serde_json::to_value(sub).map_err(ApiError::from)?);
            }
            action
                .params
                .insert(branch.to_string(), serde_json::Value::Array(normalized));
        }
    }
    Ok(action)
}

fn parse_hotkey(spec: &str) -> bool {
    let parts: Vec<String> = spec
        .split('+')
        .map(|part| part.trim().to_lowercase())
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        return false;
    }
    let mut has_key = false;
    for part in parts {
        match part.as_str() {
            "ctrl" | "control" | "alt" | "shift" | "win" => {}
            "space" | "tab" | "enter" | "return" | "esc" | "escape" | "backspace" | "delete"
            | "insert" | "home" | "end" | "pageup" | "pagedown" | "up" | "down" | "left"
            | "right" | "pause" => has_key = true,
            other => {
                if let Some(rest) = other.strip_prefix('f') {
                    if let Ok(number) = rest.parse::<u32>() {
                        if (1..=24).contains(&number) {
                            has_key = true;
                            continue;
                        }
                    }
                }
                let mut chars = other.chars();
                match (chars.next(), chars.next()) {
                    (Some(ch), None) if ch.is_alphanumeric() => has_key = true,
                    _ => return false,
                }
            }
        }
    }
    has_key
}

#[tauri::command(rename_all = "snake_case")]
pub fn validate_hotkey(spec: String) -> CmdResult<bool> {
    Ok(parse_hotkey(&spec))
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_all(state: State<'_, AppState>) -> CmdResult<SaveResult> {
    save_all_state(&state)
}

pub(crate) fn save_all_state(state: &AppState) -> CmdResult<SaveResult> {
    let (state_file, profile_count, active_profile, macro_count) = {
        let state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?
            .clone();
        let active_profile = state_file.active_profile.clone();
        let macro_count = state_file
            .profiles
            .iter()
            .find(|profile| profile.name == active_profile)
            .or_else(|| state_file.profiles.first())
            .map(|profile| profile.macros.len())
            .unwrap_or(0);
        let profile_count = state_file.profiles.len();
        (state_file, profile_count, active_profile, macro_count)
    };
    crate::storage::state_store::save_state(&state_file).map_err(ApiError::from)?;
    let _ = crate::storage::recovery::clear_recovery();
    state.recovery_available.store(false, Ordering::SeqCst);
    state.set_dirty(false);
    let active_label = if active_profile.is_empty() {
        "-"
    } else {
        active_profile.as_str()
    };
    crate::logging::log(
        state,
        format!(
            "Saved {} profile(s), active '{}'.",
            profile_count, active_label
        ),
        None,
    );
    emit_event(
        state,
        "recovery-changed",
        serde_json::json!({ "available": false }),
    );
    emit_profiles_changed(state);
    Ok(SaveResult {
        profile_count,
        active_profile,
        macro_count,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn undo(state: State<'_, AppState>) -> CmdResult<StateFile> {
    let snapshot = {
        let mut stack = state
            .undo_stack
            .lock()
            .map_err(|_| ApiError::other("undo lock poisoned"))?;
        stack.pop()
    };
    let Some(snapshot) = snapshot else {
        crate::logging::log(&state, "Nothing to undo.", None);
        return state
            .state
            .lock()
            .map(|value| value.clone())
            .map_err(|_| ApiError::other("state lock poisoned"));
    };
    if let Some(current) = current_snapshot(&state) {
        if let Ok(mut redo) = state.redo_stack.lock() {
            redo.push(current);
            if redo.len() > MAX_UNDO {
                let excess = redo.len() - MAX_UNDO;
                redo.drain(0..excess);
            }
        }
    }
    let restored = restore_snapshot(&state, &snapshot)?;
    crate::logging::log(&state, "Undo.", None);
    Ok(restored)
}

#[tauri::command(rename_all = "snake_case")]
pub fn redo(state: State<'_, AppState>) -> CmdResult<StateFile> {
    let snapshot = {
        let mut stack = state
            .redo_stack
            .lock()
            .map_err(|_| ApiError::other("redo lock poisoned"))?;
        stack.pop()
    };
    let Some(snapshot) = snapshot else {
        crate::logging::log(&state, "Nothing to redo.", None);
        return state
            .state
            .lock()
            .map(|value| value.clone())
            .map_err(|_| ApiError::other("state lock poisoned"));
    };
    if let Some(current) = current_snapshot(&state) {
        if let Ok(mut undo_stack) = state.undo_stack.lock() {
            undo_stack.push(current);
            if undo_stack.len() > MAX_UNDO {
                let excess = undo_stack.len() - MAX_UNDO;
                undo_stack.drain(0..excess);
            }
        }
    }
    let restored = restore_snapshot(&state, &snapshot)?;
    crate::logging::log(&state, "Redo.", None);
    Ok(restored)
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_recovery_info(state: State<'_, AppState>) -> CmdResult<RecoveryInfo> {
    Ok(state.recovery_info())
}

#[tauri::command(rename_all = "snake_case")]
pub fn recover_unsaved(state: State<'_, AppState>) -> CmdResult<StateFile> {
    let recovered = crate::storage::recovery::load_recovery().map_err(ApiError::from)?;
    let Some(mut recovered) = recovered else {
        return state
            .state
            .lock()
            .map(|value| value.clone())
            .map_err(|_| ApiError::other("state lock poisoned"));
    };
    if !recovered
        .profiles
        .iter()
        .any(|profile| profile.name == recovered.active_profile)
    {
        if let Some(first) = recovered.profiles.first() {
            recovered.active_profile = first.name.clone();
        }
    }
    let result = recovered.clone();
    *state
        .state
        .lock()
        .map_err(|_| ApiError::other("state lock poisoned"))? = recovered;
    let first_macro = result
        .profiles
        .iter()
        .find(|profile| profile.name == result.active_profile)
        .and_then(|profile| profile.macros.first())
        .map(|macro_def| macro_def.name.clone());
    set_selected(&state, first_macro);
    state.set_dirty(true);
    state.recovery_available.store(false, Ordering::SeqCst);
    emit_event(
        &state,
        "recovery-changed",
        serde_json::json!({ "available": false }),
    );
    emit_profiles_changed(&state);
    Ok(result)
}

#[tauri::command(rename_all = "snake_case")]
pub fn discard_recovery(state: State<'_, AppState>) -> CmdResult<()> {
    crate::storage::recovery::clear_recovery().map_err(ApiError::from)?;
    state.recovery_available.store(false, Ordering::SeqCst);
    emit_event(
        &state,
        "recovery-changed",
        serde_json::json!({ "available": false }),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Map;

    #[test]
    fn validate_hotkey_matches_python_rules() {
        assert!(parse_hotkey("f9"));
        assert!(parse_hotkey("ctrl+shift+f8"));
        assert!(parse_hotkey("Control + Alt + Delete"));
        assert!(parse_hotkey("win+space"));
        assert!(parse_hotkey("a"));
        assert!(parse_hotkey("ctrl+f24"));
        assert!(!parse_hotkey(""));
        assert!(!parse_hotkey("ctrl"));
        assert!(!parse_hotkey("ctrl+shift"));
        assert!(!parse_hotkey("ctrl+notakey"));
        assert!(!parse_hotkey("f25"));
        assert!(!parse_hotkey("ctrl+ab"));
    }

    #[test]
    fn normalize_condition_check_and_confidence() {
        let mut params = Map::new();
        params.insert("check".to_string(), serde_json::json!("OCR"));
        params.insert("confidence".to_string(), serde_json::json!(2.5));
        let action = Action::new("condition", params);
        let normalized = normalize_action_inner(action, 0).expect("normalize");
        assert_eq!(normalized.params["check"], serde_json::json!("text"));
        assert_eq!(normalized.params["confidence"], serde_json::json!(1.0));
    }

    #[test]
    fn normalize_condition_recurses_and_stops_at_depth_limit() {
        let mut inner_params = Map::new();
        inner_params.insert("check".to_string(), serde_json::json!("text"));
        let inner = Action::new("condition", inner_params);
        let mut params = Map::new();
        params.insert("check".to_string(), serde_json::json!("nonsense"));
        params.insert(
            "then".to_string(),
            serde_json::json!([serde_json::to_value(&inner).expect("value")]),
        );
        let action = Action::new("condition", params);
        let normalized = normalize_action_inner(action, 0).expect("normalize");
        assert_eq!(normalized.params["check"], serde_json::json!("image"));
        let nested = normalized.params["then"].as_array().expect("then");
        assert_eq!(nested[0]["params"]["check"], serde_json::json!("text"));
        assert_eq!(normalized.params["confidence"], serde_json::json!(0.85));
    }

    #[test]
    fn normalize_leaves_unknown_actions_untouched() {
        let mut params = Map::new();
        params.insert("custom".to_string(), serde_json::json!(1));
        let action = Action::new("mystery", params.clone());
        let normalized = normalize_action_inner(action, 0).expect("normalize");
        assert_eq!(normalized.action_type, "mystery");
        assert_eq!(normalized.params, params);
    }
}
