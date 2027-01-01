use anyhow::Result;

use crate::models::stats::{MacroStats, StatsFile};

pub fn load_stats() -> Result<StatsFile> {
    Ok(StatsFile::new())
}

pub fn save_stats(_stats: &StatsFile) -> Result<()> {
    Ok(())
}

pub fn record_run(
    stats: &mut StatsFile,
    profile_name: &str,
    macro_name: &str,
    ok: bool,
    seconds: f64,
    last_run: f64,
) -> MacroStats {
    let profile = stats
        .entry(if profile_name.is_empty() {
            "Default".to_string()
        } else {
            profile_name.to_string()
        })
        .or_default();
    let entry = profile
        .entry(if macro_name.is_empty() {
            "Unknown".to_string()
        } else {
            macro_name.to_string()
        })
        .or_default();
    entry.runs = entry.runs.saturating_add(1);
    if ok {
        entry.successes = entry.successes.saturating_add(1);
    } else {
        entry.failures = entry.failures.saturating_add(1);
    }
    entry.total_seconds += seconds.max(0.0);
    entry.last_run = entry.last_run.max(last_run);
    entry.clone()
}
