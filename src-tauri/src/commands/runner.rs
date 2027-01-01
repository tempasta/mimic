use tauri::State;

use crate::app_state::AppState;
use crate::error::CmdResult;
use crate::models::ipc::{RunnerSnapshot, StartAllPlan, StartAllResult};

#[tauri::command(rename_all = "snake_case")]
pub fn prepare_start_all(
    state: State<'_, AppState>,
    _profile_name: String,
) -> CmdResult<StartAllPlan> {
    let _ = state;
    Ok(StartAllPlan {
        blocked: Vec::new(),
        runnable: Vec::new(),
        health_issues: Vec::new(),
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn start_macro(
    state: State<'_, AppState>,
    _profile_name: String,
    _macro_name: String,
) -> CmdResult<RunnerSnapshot> {
    Ok(state.runner.snapshot())
}

#[tauri::command(rename_all = "snake_case")]
pub fn stop_macro(
    state: State<'_, AppState>,
    _profile_name: String,
    _macro_name: String,
) -> CmdResult<RunnerSnapshot> {
    Ok(state.runner.snapshot())
}

#[tauri::command(rename_all = "snake_case")]
pub fn toggle_macro(
    state: State<'_, AppState>,
    _profile_name: String,
    _macro_name: String,
) -> CmdResult<RunnerSnapshot> {
    Ok(state.runner.snapshot())
}

#[tauri::command(rename_all = "snake_case")]
pub fn run_once(
    state: State<'_, AppState>,
    _profile_name: String,
    _macro_name: String,
) -> CmdResult<RunnerSnapshot> {
    Ok(state.runner.snapshot())
}

#[tauri::command(rename_all = "snake_case")]
pub fn start_all(
    state: State<'_, AppState>,
    _profile_name: String,
    _proceed_with_issues: bool,
) -> CmdResult<StartAllResult> {
    Ok(StartAllResult {
        started: 0,
        enabled_count: 0,
        snapshot: state.runner.snapshot(),
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn stop_all(state: State<'_, AppState>) -> CmdResult<RunnerSnapshot> {
    state.runner.stop_all();
    Ok(state.runner.snapshot())
}

#[tauri::command(rename_all = "snake_case")]
pub fn set_pause_all(state: State<'_, AppState>, _paused: bool) -> CmdResult<RunnerSnapshot> {
    Ok(state.runner.snapshot())
}

#[tauri::command(rename_all = "snake_case")]
pub fn toggle_pause_all(state: State<'_, AppState>) -> CmdResult<RunnerSnapshot> {
    Ok(state.runner.snapshot())
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_runner_snapshot(state: State<'_, AppState>) -> CmdResult<RunnerSnapshot> {
    Ok(state.runner.snapshot())
}
