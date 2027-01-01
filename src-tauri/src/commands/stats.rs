use tauri::State;

use crate::app_state::AppState;
use crate::error::{ApiError, CmdResult};
use crate::models::stats::MacroStatsRow;

#[tauri::command(rename_all = "snake_case")]
pub fn get_stats(
    state: State<'_, AppState>,
    profile_name: String,
) -> CmdResult<Vec<MacroStatsRow>> {
    let stats = state
        .stats
        .lock()
        .map_err(|_| ApiError::other("stats lock poisoned"))?;
    Ok(crate::storage::stats_store::rows_for_profile(
        &stats,
        &profile_name,
    ))
}

#[tauri::command(rename_all = "snake_case")]
pub fn reset_stats(state: State<'_, AppState>, profile_name: String) -> CmdResult<()> {
    let snapshot = {
        let mut stats = state
            .stats
            .lock()
            .map_err(|_| ApiError::other("stats lock poisoned"))?;
        crate::storage::stats_store::reset_stats(&mut stats, Some(&profile_name));
        stats.clone()
    };
    crate::storage::stats_store::save_stats(&snapshot).map_err(ApiError::from)?;
    Ok(())
}
