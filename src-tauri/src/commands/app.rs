use std::sync::atomic::Ordering;

use tauri::{AppHandle, Emitter, Manager, State};

use crate::app_state::AppState;
use crate::error::{ApiError, CmdResult};
use crate::models::constants::{ACTION_INFO, APP_VERSION, INPUT_METHODS, TRIGGER_MODES};
use crate::models::ipc::{ActionTypeInfo, BootstrapState, CloseAction, LabeledKey};
use crate::models::settings::AppSettings;
use crate::models::theme::ThemeDefinition;

#[tauri::command(rename_all = "snake_case")]
pub fn get_bootstrap_state(state: State<'_, AppState>) -> CmdResult<BootstrapState> {
    let state_file = state
        .state
        .lock()
        .map_err(|_| ApiError::other("state lock poisoned"))?
        .clone();
    let settings = state
        .settings
        .lock()
        .map_err(|_| ApiError::other("settings lock poisoned"))?
        .clone();
    let active_theme = state
        .active_theme
        .lock()
        .map_err(|_| ApiError::other("theme lock poisoned"))?
        .clone();
    let logs = state
        .logs
        .lock()
        .map_err(|_| ApiError::other("log lock poisoned"))?
        .entries();
    let stats = state
        .stats
        .lock()
        .map_err(|_| ApiError::other("stats lock poisoned"))?
        .clone();
    let updater = state
        .updater
        .lock()
        .map_err(|_| ApiError::other("updater lock poisoned"))?
        .clone();
    let trigger_modes = TRIGGER_MODES
        .iter()
        .map(|(key, label)| LabeledKey {
            key: (*key).to_string(),
            label: (*label).to_string(),
        })
        .collect();
    let input_methods = INPUT_METHODS
        .iter()
        .map(|(key, label)| LabeledKey {
            key: (*key).to_string(),
            label: (*label).to_string(),
        })
        .collect();
    Ok(BootstrapState {
        state: state_file,
        settings,
        themes: state.themes.clone(),
        active_theme,
        logs,
        stats,
        dirty: state.is_dirty(),
        recovery_available: state.recovery_available.load(Ordering::SeqCst),
        app_version: APP_VERSION.to_string(),
        trigger_modes,
        input_methods,
        updater,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_settings(state: State<'_, AppState>) -> CmdResult<AppSettings> {
    state
        .settings
        .lock()
        .map(|value| value.clone())
        .map_err(|_| ApiError::other("settings lock poisoned"))
}

#[tauri::command(rename_all = "snake_case")]
pub fn update_settings(
    state: State<'_, AppState>,
    app: AppHandle,
    settings: AppSettings,
) -> CmdResult<AppSettings> {
    let updated = settings.clone();
    *state
        .settings
        .lock()
        .map_err(|_| ApiError::other("settings lock poisoned"))? = settings;
    let theme = crate::models::theme::get_theme(
        &state
            .settings
            .lock()
            .map_err(|_| ApiError::other("settings lock poisoned"))?
            .theme,
    );
    if let Ok(mut active) = state.active_theme.lock() {
        *active = theme.clone();
    }
    let _ = app.emit("settings-changed", &updated);
    let _ = app.emit("theme-changed", &theme);
    Ok(updated)
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_themes(state: State<'_, AppState>) -> CmdResult<Vec<ThemeDefinition>> {
    Ok(state.themes.clone())
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_active_theme(state: State<'_, AppState>) -> CmdResult<ThemeDefinition> {
    state
        .active_theme
        .lock()
        .map(|value| value.clone())
        .map_err(|_| ApiError::other("theme lock poisoned"))
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_action_catalog() -> CmdResult<Vec<ActionTypeInfo>> {
    Ok(ACTION_INFO
        .iter()
        .map(|(key, label, icon, token)| ActionTypeInfo {
            action_type: (*key).to_string(),
            label: (*label).to_string(),
            icon_name: (*icon).to_string(),
            color_token: (*token).to_string(),
        })
        .collect())
}

#[tauri::command(rename_all = "snake_case")]
pub fn read_text_file(path: String) -> CmdResult<String> {
    std::fs::read_to_string(path).map_err(ApiError::from)
}

#[tauri::command(rename_all = "snake_case")]
pub fn write_text_file(path: String, content: String) -> CmdResult<()> {
    std::fs::write(path, content).map_err(ApiError::from)
}

#[tauri::command(rename_all = "snake_case")]
pub fn window_minimize(app: AppHandle) -> CmdResult<()> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| ApiError::not_found("main window not found"))?;
    window
        .minimize()
        .map_err(|error| ApiError::other(error.to_string()))
}

#[tauri::command(rename_all = "snake_case")]
pub fn window_toggle_maximize(app: AppHandle) -> CmdResult<bool> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| ApiError::not_found("main window not found"))?;
    let maximized = window
        .is_maximized()
        .map_err(|error| ApiError::other(error.to_string()))?;
    if maximized {
        window
            .unmaximize()
            .map_err(|error| ApiError::other(error.to_string()))?;
    } else {
        window
            .maximize()
            .map_err(|error| ApiError::other(error.to_string()))?;
    }
    Ok(!maximized)
}

#[tauri::command(rename_all = "snake_case")]
pub fn request_close(state: State<'_, AppState>, app: AppHandle) -> CmdResult<()> {
    let dirty = state.is_dirty();
    if dirty {
        let _ = app.emit("app-close-requested", serde_json::json!({ "dirty": true }));
    } else {
        app.exit(0);
    }
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn resolve_close(
    state: State<'_, AppState>,
    app: AppHandle,
    action: CloseAction,
) -> CmdResult<()> {
    match action {
        CloseAction::Save => {
            let _ = crate::commands::macros::save_all(state.clone())?;
            app.exit(0);
        }
        CloseAction::Discard => {
            let _ = crate::storage::recovery::clear_recovery();
            app.exit(0);
        }
        CloseAction::Cancel => {}
    }
    Ok(())
}
