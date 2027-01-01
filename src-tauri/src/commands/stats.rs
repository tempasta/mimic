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
    let profile_stats = stats.get(&profile_name).cloned().unwrap_or_default();
    Ok(profile_stats
        .into_iter()
        .map(|(macro_name, entry)| {
            let avg = if entry.runs > 0 {
                entry.total_seconds / entry.runs as f64
            } else {
                0.0
            };
            MacroStatsRow {
                macro_name,
                runs: entry.runs,
                successes: entry.successes,
                failures: entry.failures,
                total_seconds: entry.total_seconds,
                avg_seconds: avg,
                last_run: entry.last_run,
            }
        })
        .collect())
}

#[tauri::command(rename_all = "snake_case")]
pub fn reset_stats(state: State<'_, AppState>, profile_name: String) -> CmdResult<()> {
    state
        .stats
        .lock()
        .map_err(|_| ApiError::other("stats lock poisoned"))?
        .remove(&profile_name);
    Ok(())
}
