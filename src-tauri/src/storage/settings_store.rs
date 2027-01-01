use std::collections::BTreeMap;

use anyhow::{Context, Result};
use serde_json::Value;

use crate::models::settings::{AppSettings, DEFAULT_EDITOR_FONT, DEFAULT_UI_FONT};
use crate::paths;

const MAX_FONT_NAME_LEN: usize = 120;

fn normalize_font(value: &str, default: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return default.to_string();
    }
    trimmed.chars().take(MAX_FONT_NAME_LEN).collect()
}

pub fn normalize_settings(settings: &mut AppSettings) {
    settings.ui_font = normalize_font(&settings.ui_font, DEFAULT_UI_FONT);
    settings.editor_font = normalize_font(&settings.editor_font, DEFAULT_EDITOR_FONT);
    settings.catppuccin_accent =
        crate::models::theme::normalize_catppuccin_accent(&settings.catppuccin_accent);
    if settings.autosave_seconds < 5 {
        settings.autosave_seconds = 5;
    }
    if !settings.capture_interval.is_finite() || settings.capture_interval < 0.02 {
        settings.capture_interval = if settings.capture_interval.is_finite() {
            0.02
        } else {
            0.12
        };
    }
    if !settings.default_confidence.is_finite() {
        settings.default_confidence = 0.85;
    } else {
        settings.default_confidence = settings.default_confidence.clamp(0.0, 1.0);
    }
    if !settings.default_cooldown.is_finite() || settings.default_cooldown < 0.0 {
        settings.default_cooldown = settings.default_cooldown.max(0.0);
        if !settings.default_cooldown.is_finite() {
            settings.default_cooldown = 2.0;
        }
    }
    if !settings.default_loop_delay.is_finite() || settings.default_loop_delay < 0.0 {
        settings.default_loop_delay = settings.default_loop_delay.max(0.0);
        if !settings.default_loop_delay.is_finite() {
            settings.default_loop_delay = 0.5;
        }
    }
    if settings.max_log_entries == 0 {
        settings.max_log_entries = 1;
    }
}

fn as_f64(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64().filter(|number| number.is_finite()),
        _ => None,
    }
}

fn as_u64(value: &Value) -> Option<u64> {
    match value {
        Value::Number(number) => number.as_u64().or_else(|| {
            number
                .as_i64()
                .filter(|number| *number >= 0)
                .map(|n| n as u64)
        }),
        _ => None,
    }
}

pub fn load_settings() -> Result<AppSettings> {
    let mut settings = AppSettings::default();
    let path = paths::settings_file();
    if !path.exists() {
        return Ok(settings);
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            crate::logging::file_log(
                "WARNING",
                &format!("Failed to load settings; using defaults: {error}"),
            );
            return Ok(settings);
        }
    };
    let parsed: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            crate::logging::file_log(
                "WARNING",
                &format!("Failed to load settings; using defaults: {error}"),
            );
            return Ok(settings);
        }
    };
    let Some(object) = parsed.as_object() else {
        return Ok(settings);
    };
    let mut extra = BTreeMap::new();
    for (key, value) in object {
        match key.as_str() {
            "geometry" => {
                if let Value::String(text) = value {
                    settings.geometry = text.clone();
                }
            }
            "pause_hotkey" => {
                if let Value::String(text) = value {
                    settings.pause_hotkey = text.clone();
                }
            }
            "autosave_seconds" => {
                if let Some(number) = as_u64(value) {
                    settings.autosave_seconds = number.min(u32::MAX as u64) as u32;
                }
            }
            "grayscale_matching" => {
                if let Value::Bool(flag) = value {
                    settings.grayscale_matching = *flag;
                }
            }
            "multi_scale_matching" => {
                if let Value::Bool(flag) = value {
                    settings.multi_scale_matching = *flag;
                }
            }
            "capture_interval" => {
                if let Some(number) = as_f64(value) {
                    settings.capture_interval = number;
                }
            }
            "default_confidence" => {
                if let Some(number) = as_f64(value) {
                    settings.default_confidence = number;
                }
            }
            "default_input_method" => {
                if let Value::String(text) = value {
                    settings.default_input_method = text.clone();
                }
            }
            "default_cooldown" => {
                if let Some(number) = as_f64(value) {
                    settings.default_cooldown = number;
                }
            }
            "default_loop_delay" => {
                if let Some(number) = as_f64(value) {
                    settings.default_loop_delay = number;
                }
            }
            "confirm_delete" => {
                if let Value::Bool(flag) = value {
                    settings.confirm_delete = *flag;
                }
            }
            "max_log_entries" => {
                if let Some(number) = as_u64(value) {
                    settings.max_log_entries = number.min(u32::MAX as u64) as u32;
                }
            }
            "theme" => {
                if let Value::String(text) = value {
                    settings.theme = text.clone();
                }
            }
            "ui_font" => {
                if let Value::String(text) = value {
                    settings.ui_font = text.clone();
                }
            }
            "editor_font" => {
                if let Value::String(text) = value {
                    settings.editor_font = text.clone();
                }
            }
            "catppuccin_accent" => {
                if let Value::String(text) = value {
                    settings.catppuccin_accent = text.clone();
                }
            }
            _ => {
                extra.insert(key.clone(), value.clone());
            }
        }
    }
    for (key, value) in extra {
        settings.extra.insert(key, value);
    }
    normalize_settings(&mut settings);
    Ok(settings)
}

pub fn save_settings(settings: &AppSettings) -> Result<()> {
    paths::ensure_data_dirs()?;
    let path = paths::settings_file();
    if let Err(error) = paths::atomic_write_json(&path, settings) {
        crate::logging::file_log("WARNING", &format!("Failed to save settings: {error}"));
        return Err(error).with_context(|| format!("save settings {}", path.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_when_missing() {
        let _env = paths::test_data_dir();
        let loaded = load_settings().expect("load");
        let defaults = AppSettings::default();
        assert_eq!(loaded.geometry, defaults.geometry);
        assert_eq!(loaded.pause_hotkey, defaults.pause_hotkey);
        assert_eq!(loaded.autosave_seconds, defaults.autosave_seconds);
        assert_eq!(loaded.capture_interval, defaults.capture_interval);
        assert_eq!(loaded.default_confidence, defaults.default_confidence);
        assert_eq!(loaded.theme, defaults.theme);
        assert_eq!(loaded.ui_font, defaults.ui_font);
        assert_eq!(loaded.editor_font, defaults.editor_font);
        assert_eq!(loaded.catppuccin_accent, defaults.catppuccin_accent);
        assert_eq!(loaded.ui_font, "Segoe UI");
        assert_eq!(loaded.editor_font, "Consolas");
        assert_eq!(loaded.catppuccin_accent, "blue");
    }

    #[test]
    fn stored_values_override_defaults_and_unknown_keys_survive() {
        let _env = paths::test_data_dir();
        let mut settings = AppSettings {
            geometry: "800x600".to_string(),
            capture_interval: 0.2,
            ..AppSettings::default()
        };
        settings
            .extra
            .insert("custom_flag".to_string(), serde_json::json!(true));
        settings
            .extra
            .insert("nested".to_string(), serde_json::json!({"a": 1}));
        save_settings(&settings).expect("save");

        let loaded = load_settings().expect("load");
        assert_eq!(loaded.geometry, "800x600");
        assert_eq!(loaded.capture_interval, 0.2);
        assert_eq!(loaded.pause_hotkey, "f9");
        assert_eq!(
            loaded.extra.get("custom_flag"),
            Some(&serde_json::json!(true))
        );
        assert_eq!(
            loaded.extra.get("nested"),
            Some(&serde_json::json!({"a": 1}))
        );
    }

    #[test]
    fn partial_stored_file_merges_over_defaults() {
        let _env = paths::test_data_dir();
        paths::ensure_data_dirs().expect("dirs");
        std::fs::write(
            paths::settings_file(),
            r#"{"pause_hotkey":"ctrl+f9","grayscale_matching":false}"#,
        )
        .expect("write");
        let loaded = load_settings().expect("load");
        assert_eq!(loaded.pause_hotkey, "ctrl+f9");
        assert!(!loaded.grayscale_matching);
        assert!(loaded.multi_scale_matching);
        assert_eq!(loaded.default_confidence, 0.85);
        assert_eq!(loaded.ui_font, "Segoe UI");
        assert_eq!(loaded.editor_font, "Consolas");
        assert_eq!(loaded.catppuccin_accent, "blue");
    }

    #[test]
    fn fonts_and_catppuccin_accent_round_trip_and_normalize() {
        let _env = paths::test_data_dir();
        let mut settings = AppSettings {
            ui_font: "  Inter  ".to_string(),
            editor_font: "Cascadia Mono".to_string(),
            catppuccin_accent: "Mauve".to_string(),
            ..AppSettings::default()
        };
        save_settings(&settings).expect("save");
        let loaded = load_settings().expect("load");
        assert_eq!(loaded.ui_font, "Inter");
        assert_eq!(loaded.editor_font, "Cascadia Mono");
        assert_eq!(loaded.catppuccin_accent, "mauve");

        settings.ui_font = "   ".to_string();
        settings.editor_font = String::new();
        settings.catppuccin_accent = "not-a-color".to_string();
        save_settings(&settings).expect("save");
        let loaded = load_settings().expect("load");
        assert_eq!(loaded.ui_font, "Segoe UI");
        assert_eq!(loaded.editor_font, "Consolas");
        assert_eq!(loaded.catppuccin_accent, "blue");
    }

    #[test]
    fn corrupt_settings_file_falls_back_to_defaults() {
        let _env = paths::test_data_dir();
        paths::ensure_data_dirs().expect("dirs");
        std::fs::write(paths::settings_file(), "{ broken").expect("write");
        let loaded = load_settings().expect("load");
        assert_eq!(loaded.geometry, AppSettings::default().geometry);
        assert_eq!(loaded.theme, AppSettings::default().theme);
    }

    #[test]
    fn wrong_types_are_ignored_and_clamps_apply() {
        let _env = paths::test_data_dir();
        paths::ensure_data_dirs().expect("dirs");
        std::fs::write(
            paths::settings_file(),
            r#"{"autosave_seconds":1,"capture_interval":0.001,"default_confidence":2.5,"geometry":42,"max_log_entries":0}"#,
        )
        .expect("write");
        let loaded = load_settings().expect("load");
        assert_eq!(loaded.autosave_seconds, 5);
        assert_eq!(loaded.capture_interval, 0.02);
        assert_eq!(loaded.default_confidence, 1.0);
        assert_eq!(loaded.geometry, "1040x720");
        assert_eq!(loaded.max_log_entries, 1);
    }

    #[test]
    fn save_is_pretty_and_atomic() {
        let _env = paths::test_data_dir();
        let settings = AppSettings::default();
        save_settings(&settings).expect("save");
        let content = std::fs::read_to_string(paths::settings_file()).expect("read");
        assert!(content.contains("\n  \"geometry\""));
        assert!(!paths::settings_file().with_extension("json.tmp").exists());
    }
}
