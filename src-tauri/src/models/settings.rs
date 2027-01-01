use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const DEFAULT_UI_FONT: &str = "Segoe UI";
pub const DEFAULT_EDITOR_FONT: &str = "Consolas";
pub const DEFAULT_CATPPUCCIN_ACCENT: &str = "blue";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub geometry: String,
    pub pause_hotkey: String,
    pub autosave_seconds: u32,
    pub grayscale_matching: bool,
    pub multi_scale_matching: bool,
    pub capture_interval: f64,
    pub default_confidence: f64,
    pub default_input_method: String,
    pub default_cooldown: f64,
    pub default_loop_delay: f64,
    pub confirm_delete: bool,
    pub max_log_entries: u32,
    pub theme: String,
    // PORT NOTE: The font and Catppuccin accent fields are v2 additions. Old
    // settings.json files without them load through the defaults below.
    pub ui_font: String,
    pub editor_font: String,
    pub catppuccin_accent: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            geometry: "1040x720".to_string(),
            pause_hotkey: "f9".to_string(),
            autosave_seconds: 20,
            grayscale_matching: true,
            multi_scale_matching: true,
            capture_interval: 0.12,
            default_confidence: 0.85,
            default_input_method: "sendmessage_activate".to_string(),
            default_cooldown: 2.0,
            default_loop_delay: 0.5,
            confirm_delete: true,
            max_log_entries: 3000,
            theme: "Default (Mimic)".to_string(),
            ui_font: DEFAULT_UI_FONT.to_string(),
            editor_font: DEFAULT_EDITOR_FONT.to_string(),
            catppuccin_accent: DEFAULT_CATPPUCCIN_ACCENT.to_string(),
            extra: Map::new(),
        }
    }
}
