use std::sync::atomic::Ordering;

use tauri::{AppHandle, Emitter, State};

use crate::app_state::AppState;
use crate::error::{ApiError, CmdResult};
use crate::models::constants::{DEFAULT_MONITOR_TARGET, FULL_MONITOR_TARGET};
use crate::models::ipc::{
    MatchResult, OverlayPayload, RegionCaptureResult, RegionPurpose, TargetOption, TargetStatus,
    VisualizerFrames, WindowInfo,
};

#[tauri::command(rename_all = "snake_case")]
pub fn list_windows() -> CmdResult<Vec<String>> {
    Ok(vec![
        FULL_MONITOR_TARGET.to_string(),
        DEFAULT_MONITOR_TARGET.to_string(),
    ])
}

#[tauri::command(rename_all = "snake_case")]
pub fn list_windows_detailed() -> CmdResult<Vec<WindowInfo>> {
    Ok(Vec::new())
}

#[tauri::command(rename_all = "snake_case")]
pub fn list_targets() -> CmdResult<Vec<TargetOption>> {
    Ok(vec![
        TargetOption {
            value: FULL_MONITOR_TARGET.to_string(),
            label: FULL_MONITOR_TARGET.to_string(),
            kind: "monitor".to_string(),
        },
        TargetOption {
            value: DEFAULT_MONITOR_TARGET.to_string(),
            label: DEFAULT_MONITOR_TARGET.to_string(),
            kind: "monitor".to_string(),
        },
    ])
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_target_status(target: String) -> CmdResult<TargetStatus> {
    let _ = target;
    Ok(TargetStatus {
        ok: true,
        label: "target found".to_string(),
        reason: None,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_window_origin(target: String) -> CmdResult<Option<[i32; 2]>> {
    let _ = target;
    Ok(None)
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_window_client_size(target: String) -> CmdResult<Option<[u32; 2]>> {
    let _ = target;
    Ok(None)
}

#[tauri::command(rename_all = "snake_case")]
pub fn test_match(
    _state: State<'_, AppState>,
    _profile_name: String,
    _macro_name: String,
) -> CmdResult<MatchResult> {
    Err(ApiError::not_implemented(
        "test_match is implemented by the vision track",
    ))
}

#[tauri::command(rename_all = "snake_case")]
pub fn health_check(
    _state: State<'_, AppState>,
    _profile_name: String,
    _macro_name: String,
) -> CmdResult<Vec<String>> {
    Ok(Vec::new())
}

#[tauri::command(rename_all = "snake_case")]
pub fn pick_window_interactive() -> CmdResult<Option<String>> {
    Ok(None)
}

#[tauri::command(rename_all = "snake_case")]
pub fn pick_point_interactive() -> CmdResult<Option<[i32; 2]>> {
    Ok(None)
}

#[tauri::command(rename_all = "snake_case")]
pub fn pick_region_interactive(
    _state: State<'_, AppState>,
    _profile_name: String,
    _macro_name: String,
    _purpose: RegionPurpose,
) -> CmdResult<Option<RegionCaptureResult>> {
    Ok(None)
}

#[tauri::command(rename_all = "snake_case")]
pub fn submit_overlay_result(_request_id: u64, _payload: OverlayPayload) -> CmdResult<()> {
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn add_template_image(_profile_name: String, _source_path: String) -> CmdResult<String> {
    Err(ApiError::not_implemented(
        "add_template_image is implemented by the vision track",
    ))
}

#[tauri::command(rename_all = "snake_case")]
pub fn set_scan_visualizer(
    state: State<'_, AppState>,
    app: AppHandle,
    enabled: bool,
) -> CmdResult<bool> {
    state.visualizer_enabled.store(enabled, Ordering::SeqCst);
    let _ = app.emit(
        "visualizer-frames",
        VisualizerFrames {
            enabled,
            frames: Vec::new(),
        },
    );
    Ok(enabled)
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_scan_visualizer_enabled(state: State<'_, AppState>) -> CmdResult<bool> {
    Ok(state.visualizer_enabled.load(Ordering::SeqCst))
}
