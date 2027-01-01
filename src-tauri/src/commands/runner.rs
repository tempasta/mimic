use tauri::{AppHandle, Manager, State};

use crate::app_state::AppState;
use crate::error::{ApiError, CmdResult};
use crate::models::ipc::{RunnerSnapshot, StartAllPlan, StartAllResult};

#[tauri::command(rename_all = "snake_case")]
pub async fn prepare_start_all(app: AppHandle, profile_name: String) -> CmdResult<StartAllPlan> {
    // PORT NOTE: health checks read template files and query windows, so the
    // work runs off the UI thread.
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        Ok(state.runner.prepare_start_all(&state, &profile_name))
    })
    .await
    .map_err(|error| ApiError::other(error.to_string()))?
}

#[tauri::command(rename_all = "snake_case")]
pub fn start_macro(
    state: State<'_, AppState>,
    profile_name: String,
    macro_name: String,
) -> CmdResult<RunnerSnapshot> {
    state.runner.start_macro(&state, &profile_name, &macro_name)
}

#[tauri::command(rename_all = "snake_case")]
pub fn stop_macro(
    state: State<'_, AppState>,
    profile_name: String,
    macro_name: String,
) -> CmdResult<RunnerSnapshot> {
    state.runner.stop_macro(&profile_name, &macro_name);
    Ok(state.runner.snapshot())
}

#[tauri::command(rename_all = "snake_case")]
pub fn toggle_macro(
    state: State<'_, AppState>,
    profile_name: String,
    macro_name: String,
) -> CmdResult<RunnerSnapshot> {
    state
        .runner
        .toggle_macro(&state, &profile_name, &macro_name)
}

#[tauri::command(rename_all = "snake_case")]
pub fn run_once(
    state: State<'_, AppState>,
    profile_name: String,
    macro_name: String,
) -> CmdResult<RunnerSnapshot> {
    state.runner.run_once(&state, &profile_name, &macro_name)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn start_all(
    app: AppHandle,
    profile_name: String,
    proceed_with_issues: bool,
) -> CmdResult<StartAllResult> {
    // PORT NOTE: start-all re-checks targets and health off the UI thread.
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state
            .runner
            .start_all(&state, &profile_name, proceed_with_issues)
    })
    .await
    .map_err(|error| ApiError::other(error.to_string()))?
}

#[tauri::command(rename_all = "snake_case")]
pub fn stop_all(state: State<'_, AppState>) -> CmdResult<RunnerSnapshot> {
    state.runner.stop_all();
    Ok(state.runner.snapshot())
}

#[tauri::command(rename_all = "snake_case")]
pub fn set_pause_all(state: State<'_, AppState>, paused: bool) -> CmdResult<RunnerSnapshot> {
    Ok(state.runner.set_pause_all(paused))
}

#[tauri::command(rename_all = "snake_case")]
pub fn toggle_pause_all(state: State<'_, AppState>) -> CmdResult<RunnerSnapshot> {
    Ok(state.runner.toggle_pause_all())
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_runner_snapshot(state: State<'_, AppState>) -> CmdResult<RunnerSnapshot> {
    Ok(state.runner.snapshot())
}
