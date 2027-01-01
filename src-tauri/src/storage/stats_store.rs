use std::collections::BTreeMap;

use anyhow::{Context, Result};
use serde_json::Value;

use crate::models::stats::{MacroStats, MacroStatsRow, StatsFile};
use crate::paths;

pub const SAVE_DEBOUNCE_SECONDS: f64 = 5.0;

pub fn normalize_profile_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        "Default".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn normalize_macro_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        "Unknown".to_string()
    } else {
        trimmed.to_string()
    }
}

fn value_as_u64(value: Option<&Value>) -> u64 {
    value.and_then(Value::as_u64).unwrap_or(0)
}

fn value_as_f64(value: Option<&Value>) -> f64 {
    value
        .and_then(Value::as_f64)
        .filter(|number| number.is_finite())
        .unwrap_or(0.0)
}

fn parse_entry(value: &Value) -> MacroStats {
    match value.as_object() {
        Some(object) => MacroStats {
            runs: value_as_u64(object.get("runs")),
            successes: value_as_u64(object.get("successes")),
            failures: value_as_u64(object.get("failures")),
            total_seconds: value_as_f64(object.get("total_seconds")).max(0.0),
            last_run: value_as_f64(object.get("last_run")),
        },
        None => MacroStats::default(),
    }
}

pub fn load_stats() -> Result<StatsFile> {
    let path = paths::stats_file();
    if !path.exists() {
        return Ok(StatsFile::new());
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            crate::logging::file_log(
                "WARNING",
                &format!("Ignoring unreadable stats file {}: {error}", path.display()),
            );
            return Ok(StatsFile::new());
        }
    };
    let parsed: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            crate::logging::file_log(
                "WARNING",
                &format!("Ignoring unreadable stats file {}: {error}", path.display()),
            );
            return Ok(StatsFile::new());
        }
    };
    let Some(root) = parsed.as_object() else {
        crate::logging::file_log(
            "WARNING",
            &format!(
                "Ignoring unreadable stats file {}: stats file is not an object",
                path.display()
            ),
        );
        return Ok(StatsFile::new());
    };
    let mut stats = StatsFile::new();
    for (profile_name, profile_value) in root {
        let Some(profile_object) = profile_value.as_object() else {
            continue;
        };
        let mut macros = BTreeMap::new();
        for (macro_name, entry_value) in profile_object {
            macros.insert(macro_name.clone(), parse_entry(entry_value));
        }
        stats.insert(profile_name.clone(), macros);
    }
    Ok(stats)
}

pub fn save_stats(stats: &StatsFile) -> Result<()> {
    paths::ensure_data_dirs()?;
    let path = paths::stats_file();
    if let Err(error) = paths::atomic_write_json(&path, stats) {
        crate::logging::file_log("WARNING", &format!("Failed to write stats file: {error}"));
        return Err(error).with_context(|| format!("save stats {}", path.display()));
    }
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
    let profile = normalize_profile_name(profile_name);
    let macro_name = normalize_macro_name(macro_name);
    let entry = stats
        .entry(profile)
        .or_default()
        .entry(macro_name)
        .or_default();
    entry.runs = entry.runs.saturating_add(1);
    if ok {
        entry.successes = entry.successes.saturating_add(1);
    } else {
        entry.failures = entry.failures.saturating_add(1);
    }
    let seconds = if seconds.is_finite() {
        seconds.max(0.0)
    } else {
        0.0
    };
    entry.total_seconds += seconds;
    if last_run.is_finite() {
        entry.last_run = entry.last_run.max(last_run);
    }
    entry.clone()
}

pub fn reset_stats(stats: &mut StatsFile, profile: Option<&str>) {
    match profile {
        None => stats.clear(),
        Some(name) => {
            stats.remove(name.trim());
        }
    }
}

pub fn rename_profile(stats: &mut StatsFile, old: &str, new: &str) {
    let old = old.trim();
    let new = new.trim();
    if old.is_empty() || new.is_empty() || old == new {
        return;
    }
    let Some(moved) = stats.remove(old) else {
        return;
    };
    if let Some(target) = stats.get_mut(new) {
        for (macro_name, entry) in moved {
            if !target.contains_key(&macro_name) {
                target.insert(macro_name, entry);
            }
        }
    } else {
        stats.insert(new.to_string(), moved);
    }
}

pub fn rename_macro(stats: &mut StatsFile, profile: &str, old: &str, new: &str) {
    let profile = profile.trim();
    let old = old.trim();
    let new = new.trim();
    if profile.is_empty() || old.is_empty() || new.is_empty() || old == new {
        return;
    }
    let Some(macros) = stats.get_mut(profile) else {
        return;
    };
    if !macros.contains_key(old) {
        return;
    }
    if macros.contains_key(new) {
        if let Some(entry) = macros.remove(old) {
            if let Some(merged) = macros.get_mut(new) {
                merged.runs = merged.runs.saturating_add(entry.runs);
                merged.successes = merged.successes.saturating_add(entry.successes);
                merged.failures = merged.failures.saturating_add(entry.failures);
                merged.total_seconds += entry.total_seconds;
                merged.last_run = merged.last_run.max(entry.last_run);
            }
        }
    } else if let Some(entry) = macros.remove(old) {
        macros.insert(new.to_string(), entry);
    }
}

pub fn forget_profile(stats: &mut StatsFile, profile: &str) {
    let profile = profile.trim();
    if !profile.is_empty() {
        stats.remove(profile);
    }
}

pub fn forget_macro(stats: &mut StatsFile, profile: &str, macro_name: &str) {
    let profile = profile.trim();
    let macro_name = macro_name.trim();
    if profile.is_empty() || macro_name.is_empty() {
        return;
    }
    if let Some(macros) = stats.get_mut(profile) {
        macros.remove(macro_name);
    }
}

pub fn rows_for_profile(stats: &StatsFile, profile_name: &str) -> Vec<MacroStatsRow> {
    let Some(profile_stats) = stats.get(profile_name) else {
        return Vec::new();
    };
    profile_stats
        .iter()
        .map(|(macro_name, entry)| {
            let avg_seconds = if entry.runs > 0 {
                entry.total_seconds / entry.runs as f64
            } else {
                0.0
            };
            MacroStatsRow {
                macro_name: macro_name.clone(),
                runs: entry.runs,
                successes: entry.successes,
                failures: entry.failures,
                total_seconds: entry.total_seconds,
                avg_seconds,
                last_run: entry.last_run,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_save_load_round_trip() {
        let _env = paths::test_data_dir();
        let mut stats = load_stats().expect("load empty");
        record_run(&mut stats, "Game", "farm", true, 1.5, 10.0);
        record_run(&mut stats, "Game", "farm", false, 2.5, 20.0);
        record_run(&mut stats, "Game", "farm", true, 0.25, 30.0);
        record_run(&mut stats, "Game", "quest", true, 0.25, 40.0);
        save_stats(&stats).expect("save");

        let loaded = load_stats().expect("reload");
        let farm = &loaded["Game"]["farm"];
        assert_eq!(farm.runs, 3);
        assert_eq!(farm.successes, 2);
        assert_eq!(farm.failures, 1);
        assert!((farm.total_seconds - 4.25).abs() < 1e-9);
        assert_eq!(farm.last_run, 30.0);
        assert_eq!(loaded["Game"]["quest"].runs, 1);
    }

    #[test]
    fn empty_names_and_negative_seconds_normalize() {
        let _env = paths::test_data_dir();
        let mut stats = StatsFile::new();
        record_run(&mut stats, "  ", "", true, -5.0, 1.0);
        let entry = &stats["Default"]["Unknown"];
        assert_eq!(entry.runs, 1);
        assert_eq!(entry.total_seconds, 0.0);
    }

    #[test]
    fn corrupt_file_is_tolerated() {
        let _env = paths::test_data_dir();
        paths::ensure_data_dirs().expect("dirs");
        std::fs::write(paths::stats_file(), "not json at all").expect("write");
        let stats = load_stats().expect("load");
        assert!(stats.is_empty());
    }

    #[test]
    fn malformed_entries_are_normalized() {
        let _env = paths::test_data_dir();
        paths::ensure_data_dirs().expect("dirs");
        std::fs::write(
            paths::stats_file(),
            r#"{"Game":{"farm":{"runs":"x","total_seconds":null,"last_run":"bad"},"other":5}}"#,
        )
        .expect("write");
        let stats = load_stats().expect("load");
        assert_eq!(stats["Game"]["farm"].runs, 0);
        assert_eq!(stats["Game"]["farm"].total_seconds, 0.0);
        assert_eq!(stats["Game"]["other"].runs, 0);
    }

    #[test]
    fn rename_profile_merges_missing_macros_without_summing_duplicates() {
        let _env = paths::test_data_dir();
        let mut stats = StatsFile::new();
        record_run(&mut stats, "Old", "farm", true, 1.0, 5.0);
        record_run(&mut stats, "New", "farm", true, 9.0, 9.0);
        record_run(&mut stats, "New", "quest", true, 1.0, 6.0);
        rename_profile(&mut stats, "Old", "New");
        assert!(!stats.contains_key("Old"));
        assert_eq!(stats["New"]["farm"].runs, 1);
        assert_eq!(stats["New"]["farm"].total_seconds, 9.0);
        assert_eq!(stats["New"]["quest"].runs, 1);
    }

    #[test]
    fn rename_profile_moves_when_target_absent() {
        let _env = paths::test_data_dir();
        let mut stats = StatsFile::new();
        record_run(&mut stats, "Old", "farm", true, 1.0, 5.0);
        rename_profile(&mut stats, "Old", "New");
        assert!(!stats.contains_key("Old"));
        assert_eq!(stats["New"]["farm"].runs, 1);
    }

    #[test]
    fn rename_macro_sums_counters_and_takes_max_last_run() {
        let _env = paths::test_data_dir();
        let mut stats = StatsFile::new();
        record_run(&mut stats, "Game", "old", true, 1.0, 5.0);
        record_run(&mut stats, "Game", "new", false, 2.0, 9.0);
        rename_macro(&mut stats, "Game", "old", "new");
        assert!(!stats["Game"].contains_key("old"));
        let merged = &stats["Game"]["new"];
        assert_eq!(merged.runs, 2);
        assert_eq!(merged.successes, 1);
        assert_eq!(merged.failures, 1);
        assert!((merged.total_seconds - 3.0).abs() < 1e-9);
        assert_eq!(merged.last_run, 9.0);
    }

    #[test]
    fn reset_forget_and_rows() {
        let _env = paths::test_data_dir();
        let mut stats = StatsFile::new();
        record_run(&mut stats, "Game", "farm", true, 1.0, 1.0);
        record_run(&mut stats, "Game", "quest", true, 3.0, 2.0);
        record_run(&mut stats, "Other", "quest", true, 1.0, 1.0);
        let rows = rows_for_profile(&stats, "Game");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].macro_name, "farm");
        assert!((rows[0].avg_seconds - 1.0).abs() < 1e-9);
        forget_macro(&mut stats, "Game", "farm");
        assert!(!stats["Game"].contains_key("farm"));
        reset_stats(&mut stats, Some("Game"));
        assert!(!stats.contains_key("Game"));
        assert!(stats.contains_key("Other"));
        reset_stats(&mut stats, None);
        assert!(stats.is_empty());
    }
}
