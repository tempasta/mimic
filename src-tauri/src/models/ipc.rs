use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::models::profile::StateFile;
use crate::models::settings::AppSettings;
use crate::models::stats::{MacroStats, StatsFile};
use crate::models::theme::ThemeDefinition;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LabeledKey {
    pub key: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionTypeInfo {
    pub action_type: String,
    pub label: String,
    pub icon_name: String,
    pub color_token: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub seq: u64,
    pub timestamp: String,
    pub level: LogLevel,
    pub message: String,
    pub line: String,
    pub macro_name: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RunnerState {
    Off,
    On,
    Run,
    Cd,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacroStateEvent {
    pub profile_name: String,
    pub macro_name: String,
    pub state: RunnerState,
    pub cooldown_remaining: f64,
    pub cooldown_until_ms: Option<u64>,
    pub running_actions: bool,
    pub last_run: Option<f64>,
    pub timestamp: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacroRunEvent {
    pub profile_name: String,
    pub macro_name: String,
    pub ok: bool,
    pub seconds: f64,
    pub last_run: f64,
    pub stats: MacroStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSnapshot {
    pub state: StateFile,
    pub dirty: bool,
    pub active_profile: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualizerFrame {
    pub macro_name: String,
    pub state: RunnerState,
    pub cooldown: f64,
    pub rect: [i32; 4],
    pub label: String,
    pub detail: Option<String>,
    pub color_token: String,
    pub dashed: bool,
    pub line_width: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualizerFrames {
    pub enabled: bool,
    pub frames: Vec<VisualizerFrame>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdaterState {
    pub phase: String,
    pub status: String,
    pub current_label: String,
    pub latest_label: Option<String>,
    pub progress: Option<f64>,
    pub can_update: bool,
    pub restart_required: bool,
    pub error: Option<String>,
}

impl Default for UpdaterState {
    fn default() -> Self {
        Self {
            phase: "idle".to_string(),
            status: String::new(),
            current_label: format!("v{}", crate::models::constants::APP_VERSION),
            latest_label: None,
            progress: None,
            can_update: false,
            restart_required: false,
            error: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootstrapState {
    pub state: StateFile,
    pub settings: AppSettings,
    pub themes: Vec<ThemeDefinition>,
    pub active_theme: ThemeDefinition,
    pub logs: Vec<LogEntry>,
    pub stats: StatsFile,
    pub dirty: bool,
    pub recovery_available: bool,
    pub app_version: String,
    pub trigger_modes: Vec<LabeledKey>,
    pub input_methods: Vec<LabeledKey>,
    pub updater: UpdaterState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportResult {
    pub kind: String,
    pub name: String,
    pub encoded: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPreview {
    pub kind: String,
    pub name: String,
    pub macro_count: usize,
    pub image_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportResult {
    pub kind: String,
    pub profile_name: String,
    pub macro_names: Vec<String>,
    pub imported_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanPreview {
    pub unused_count: usize,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanResult {
    pub removed: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdvancedTriggerPatch {
    pub mode: String,
    pub match_mode: String,
    pub regex: bool,
    pub fire_once: bool,
    pub template_paths: Vec<String>,
    pub max_cycles: u32,
    pub stop_after_seconds: f64,
    pub action_delay: f64,
    pub hotkey: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveResult {
    pub profile_count: usize,
    pub active_profile: String,
    pub macro_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoveryInfo {
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowInfo {
    pub title: String,
    pub process: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetOption {
    pub value: String,
    pub label: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetStatus {
    pub ok: bool,
    pub label: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchResult {
    pub mode: String,
    pub found: bool,
    pub confidence: f64,
    pub position: Option<[i32; 2]>,
    pub crop_png_base64: Option<String>,
    pub template_png_base64: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RegionPurpose {
    Trigger,
    ExtraTemplate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionCaptureResult {
    pub path: String,
    pub rect: [i32; 4],
    pub window_size: Option<[u32; 2]>,
    pub width: u32,
    pub height: u32,
    pub template_name: String,
    pub updated_macro: Option<crate::models::profile::Macro>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayPayload {
    pub kind: String,
    pub x: i32,
    pub y: i32,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockedMacro {
    pub macro_name: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartAllPlan {
    pub blocked: Vec<BlockedMacro>,
    pub runnable: Vec<String>,
    pub health_issues: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkerStatus {
    pub profile_name: String,
    pub macro_name: String,
    pub state: RunnerState,
    pub cooldown_remaining: f64,
    pub cooldown_until_ms: Option<u64>,
    pub running_actions: bool,
    pub last_run: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RunnerSnapshot {
    pub paused: bool,
    pub workers: Vec<WorkerStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartAllResult {
    pub started: usize,
    pub enabled_count: usize,
    pub snapshot: RunnerSnapshot,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CloseAction {
    Save,
    Discard,
    Cancel,
}

pub type ThemeMap = BTreeMap<String, String>;
