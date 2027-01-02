// TypeScript mirrors of the Rust IPC and storage structs (snake_case fields).
// Keep in sync with src-tauri/src/models/*.rs.

export type JsonValue =
  | string
  | number
  | boolean
  | null
  | JsonValue[]
  | { [key: string]: JsonValue };

export type ActionParams = { [key: string]: JsonValue };

export interface Action {
  type: string;
  params: ActionParams;
}

export interface MacroTrigger {
  mode: string;
  template_path: string;
  template_paths: string[];
  region: [number, number, number, number] | null;
  scan_whole_screen: boolean;
  target_window: string;
  window_size: [number, number] | null;
  input_method: string;
  confidence: number;
  target_text: string;
  regex: boolean;
  match_mode: string;
  delay_seconds: number;
  poll_interval: number;
  cooldown_seconds: number;
  loop_enabled: boolean;
  loop_delay: number;
  action_delay: number;
  fire_once: boolean;
  max_cycles: number;
  stop_after_seconds: number;
}

export interface Macro {
  name: string;
  enabled: boolean;
  hotkey: string;
  last_run: number;
  trigger: MacroTrigger;
  actions: Action[];
}

export interface Profile {
  name: string;
  macros: Macro[];
}

export interface StateFile {
  version: number;
  active_profile: string;
  profiles: Profile[];
}

export interface AppSettings {
  geometry: string;
  pause_hotkey: string;
  autosave_seconds: number;
  grayscale_matching: boolean;
  multi_scale_matching: boolean;
  capture_interval: number;
  default_confidence: number;
  default_input_method: string;
  default_cooldown: number;
  default_loop_delay: number;
  confirm_delete: boolean;
  max_log_entries: number;
  theme: string;
  // Added in v2. Optional here so older callers that omit them still compile;
  // the Rust backend always serializes all three fields.
  ui_font?: string;
  editor_font?: string;
  catppuccin_accent?: string;
  [extra: string]: unknown;
}

export interface ThemeDefinition {
  name: string;
  tokens: Record<string, string>;
}

export type LogLevel = "info" | "success" | "warning" | "error";

export interface LogEntry {
  seq: number;
  timestamp: string;
  level: LogLevel;
  message: string;
  line: string;
  macro_name: string | null;
}

export type RunnerState = "off" | "on" | "run" | "cd";

export interface MacroStats {
  runs: number;
  successes: number;
  failures: number;
  total_seconds: number;
  last_run: number;
}

export type StatsFile = Record<string, Record<string, MacroStats>>;

export interface MacroStatsRow {
  macro_name: string;
  runs: number;
  successes: number;
  failures: number;
  total_seconds: number;
  avg_seconds: number;
  last_run: number;
}

export interface WorkerStatus {
  profile_name: string;
  macro_name: string;
  state: RunnerState;
  cooldown_remaining: number;
  cooldown_until_ms: number | null;
  running_actions: boolean;
  last_run: number | null;
}

export interface RunnerSnapshot {
  paused: boolean;
  workers: WorkerStatus[];
}

export interface BlockedMacro {
  macro_name: string;
  reason: string;
}

export interface StartAllPlan {
  blocked: BlockedMacro[];
  runnable: string[];
  health_issues: string[];
}

export interface StartAllResult {
  started: number;
  enabled_count: number;
  snapshot: RunnerSnapshot;
}

export interface UpdaterState {
  phase: string;
  status: string;
  current_label: string;
  latest_label: string | null;
  progress: number | null;
  can_update: boolean;
  restart_required: boolean;
  error: string | null;
}

export interface LabeledKey {
  key: string;
  label: string;
}

export interface ActionTypeInfo {
  action_type: string;
  label: string;
  icon_name: string;
  color_token: string;
}

export interface BootstrapState {
  state: StateFile;
  settings: AppSettings;
  themes: ThemeDefinition[];
  active_theme: ThemeDefinition;
  logs: LogEntry[];
  stats: StatsFile;
  dirty: boolean;
  recovery_available: boolean;
  app_version: string;
  trigger_modes: LabeledKey[];
  input_methods: LabeledKey[];
  updater: UpdaterState;
}

export interface ExportResult {
  kind: string;
  name: string;
  encoded: string;
}

export interface ImportPreview {
  kind: string;
  name: string;
  macro_count: number;
  image_count: number;
}

export interface ImportResult {
  kind: string;
  profile_name: string;
  macro_names: string[];
  imported_count: number;
}

export interface CleanPreview {
  unused_count: number;
  paths: string[];
}

export interface CleanResult {
  removed: number;
}

export interface AdvancedTriggerPatch {
  mode: string;
  match_mode: string;
  regex: boolean;
  fire_once: boolean;
  template_paths: string[];
  max_cycles: number;
  stop_after_seconds: number;
  action_delay: number;
  hotkey: string;
}

export interface SaveResult {
  profile_count: number;
  active_profile: string;
  macro_count: number;
}

export interface RecoveryInfo {
  available: boolean;
}

export interface WindowInfo {
  title: string;
  process: string;
}

export interface TargetOption {
  value: string;
  label: string;
  kind: string;
}

export interface TargetStatus {
  ok: boolean;
  label: string;
  reason: string | null;
}

export interface MatchResult {
  mode: string;
  found: boolean;
  confidence: number;
  position: [number, number] | null;
  crop_png_base64: string | null;
  template_png_base64: string | null;
  error: string | null;
}

export type RegionPurpose = "trigger" | "extra_template";

export interface RegionCaptureResult {
  path: string;
  rect: [number, number, number, number];
  window_size: [number, number] | null;
  width: number;
  height: number;
  template_name: string;
  updated_macro: Macro | null;
}

export interface OverlayPayload {
  kind: string;
  x: number;
  y: number;
  width: number | null;
  height: number | null;
  cancelled: boolean;
}

export type CloseAction = "save" | "discard" | "cancel";

export interface MacroStateEvent {
  profile_name: string;
  macro_name: string;
  state: RunnerState;
  cooldown_remaining: number;
  cooldown_until_ms: number | null;
  running_actions: boolean;
  last_run: number | null;
  timestamp: number;
}

export interface MacroRunEvent {
  profile_name: string;
  macro_name: string;
  ok: boolean;
  seconds: number;
  last_run: number;
  stats: MacroStats;
}

export interface AppSnapshot {
  state: StateFile;
  dirty: boolean;
  active_profile: string;
}

export interface VisualizerFrame {
  macro_name: string;
  state: RunnerState;
  cooldown: number;
  rect: [number, number, number, number];
  label: string;
  detail: string | null;
  color_token: string;
  dashed: boolean;
  line_width: number;
}

export interface VisualizerFrames {
  enabled: boolean;
  frames: VisualizerFrame[];
}

export interface RunnerPausedEvent {
  paused: boolean;
}

export interface AppCloseRequestedEvent {
  dirty: boolean;
}

export interface RecoveryChangedEvent {
  available: boolean;
}

export interface ApiErrorPayload {
  code: string;
  message: string;
  issues?: string[];
}

export const EVENTS = {
  logEntry: "log-entry",
  macroStateChanged: "macro-state-changed",
  macroRunRecorded: "macro-run-recorded",
  runnerPaused: "runner-paused",
  profilesChanged: "profiles-changed",
  settingsChanged: "settings-changed",
  themeChanged: "theme-changed",
  visualizerFrames: "visualizer-frames",
  appCloseRequested: "app-close-requested",
  recoveryChanged: "recovery-changed",
  updaterState: "updater-state",
} as const;

export const MAX_CONDITION_DEPTH = 3;

export const TRIGGER_MODES: LabeledKey[] = [
  { key: "image", label: "Image Found" },
  { key: "image_absent", label: "Image Missing" },
  { key: "text", label: "Text Found" },
  { key: "text_absent", label: "Text Missing" },
  { key: "delay", label: "Timer" },
];

export const INPUT_METHODS: LabeledKey[] = [
  { key: "sendmessage_activate", label: "Direct Message (Recommended)" },
  { key: "shift_window_activate", label: "Focus and Activate Window" },
  { key: "postmessage_child", label: "Background (Child Controls)" },
  { key: "focus_restore_sendinput", label: "Foreground (Restore Focus)" },
  { key: "sendinput", label: "Standard System Input" },
  { key: "postmessage", label: "Background (Window Only)" },
  { key: "pyautogui", label: "Compatibility Mode" },
];

export const ACTION_INFO: ActionTypeInfo[] = [
  { action_type: "mouse_click", label: "Click", icon_name: "mouse-pointer-click", color_token: "--action-mouse" },
  { action_type: "mouse_move", label: "Move Cursor", icon_name: "move", color_token: "--action-mouse" },
  { action_type: "mouse_down", label: "Hold Mouse Button", icon_name: "mouse", color_token: "--action-mouse" },
  { action_type: "mouse_up", label: "Release Mouse Button", icon_name: "mouse", color_token: "--action-mouse" },
  { action_type: "scroll", label: "Scroll Wheel", icon_name: "scroll", color_token: "--action-mouse" },
  { action_type: "key_press", label: "Press Key", icon_name: "keyboard", color_token: "--action-key" },
  { action_type: "key_write", label: "Type Text", icon_name: "keyboard", color_token: "--action-key" },
  { action_type: "wait", label: "Wait", icon_name: "clock", color_token: "--action-wait" },
  { action_type: "window_move", label: "Move Window", icon_name: "move", color_token: "--action-window" },
  { action_type: "window_resize", label: "Resize Window", icon_name: "maximize", color_token: "--action-window" },
  { action_type: "window_activate", label: "Focus Window", icon_name: "focus", color_token: "--action-window" },
  { action_type: "run_command", label: "Run Command", icon_name: "terminal", color_token: "--action-system" },
  { action_type: "open_url", label: "Open URL", icon_name: "globe", color_token: "--action-system" },
  { action_type: "condition", label: "If Condition", icon_name: "git-branch", color_token: "--action-system" },
  { action_type: "set_variable", label: "Set Variable", icon_name: "variable", color_token: "--action-system" },
  { action_type: "capture_text", label: "Capture Text", icon_name: "scan-text", color_token: "--action-system" },
  { action_type: "webhook", label: "Discord Webhook", icon_name: "message-square", color_token: "--action-system" },
];

export const THEME_NAMES: string[] = [
  "Default (Mimic)",
  "Catppuccin Mocha",
  "Catppuccin Macchiato",
  "Catppuccin Frappe",
  "Catppuccin Latte",
  "Gruvbox Dark",
  "Gruvbox Light",
  "Dracula",
  "Nord",
  "Tokyo Night",
  "Solarized Dark",
  "Solarized Light",
];

export const DEFAULT_THEME_NAME = "Default (Mimic)";

export const DEFAULT_THEME_TOKENS: Record<string, string> = {
  "--bg-base": "#11151c",
  "--bg-panel": "#1a2029",
  "--bg-elevated": "#232b36",
  "--bg-input": "#0d1117",
  "--bg-tree": "#161b22",
  "--bg-console": "#0b0f14",
  "--bg-row-alt": "#141a22",
  "--border-color": "#303a48",
  "--text-primary": "#e6edf3",
  "--text-muted": "#8b98a9",
  "--text-on-accent": "#ffffff",
  "--accent-primary": "#3b82f6",
  "--accent-hover": "#2563eb",
  "--accent-active": "#1d4ed8",
  "--accent-soft": "#60a5fa",
  "--selection-bg": "#2f4f7f",
  "--status-active": "#34d399",
  "--status-active-bg": "#123b2b",
  "--status-active-fg": "#6ee7b7",
  "--status-warning": "#fbbf24",
  "--status-warning-bg": "#3a2d0b",
  "--status-warning-fg": "#fcd34d",
  "--status-armed-bg": "#102a43",
  "--status-armed-fg": "#93c5fd",
  "--status-danger": "#f87171",
  "--status-danger-bg": "#3b1414",
  "--action-mouse": "#7dd3fc",
  "--action-key": "#c4b5fd",
  "--action-wait": "#94a3b8",
  "--action-window": "#fcd34d",
  "--action-system": "#6ee7b7",
  "--accent-cyan": "#22d3ee",
  "--accent-purple": "#c084fc",
};

export const DEFAULT_THEME: ThemeDefinition = {
  name: DEFAULT_THEME_NAME,
  tokens: DEFAULT_THEME_TOKENS,
};
