pub const APP_NAME: &str = "Mimic";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub const FULL_MONITOR_TARGET: &str = "Full Monitor";
pub const DEFAULT_MONITOR_TARGET: &str = "Default Monitor";
pub const MAX_CONDITION_DEPTH: u32 = 3;

pub const FORMAT: &str = "mimic";
pub const LEGACY_FORMAT: &str = "universal-macro-creator";
pub const FORMAT_VERSION: u32 = 1;
pub const EXPORT_PREFIX: &str = "MIMIC1:";
pub const LEGACY_EXPORT_PREFIX: &str = "UMC1:";
pub const STATE_VERSION: u32 = 1;

pub const TRIGGER_MODES: &[(&str, &str)] = &[
    ("image", "Image Found"),
    ("image_absent", "Image Missing"),
    ("text", "Text Found"),
    ("text_absent", "Text Missing"),
    ("delay", "Timer"),
];

pub const INPUT_METHODS: &[(&str, &str)] = &[
    ("sendmessage_activate", "Direct Message (Recommended)"),
    ("shift_window_activate", "Focus and Activate Window"),
    ("postmessage_child", "Background (Child Controls)"),
    ("focus_restore_sendinput", "Foreground (Restore Focus)"),
    ("sendinput", "Standard System Input"),
    ("postmessage", "Background (Window Only)"),
    ("pyautogui", "Compatibility Mode"),
];

pub const ACTION_INFO: &[(&str, &str, &str, &str)] = &[
    (
        "mouse_click",
        "Click",
        "mouse-pointer-click",
        "--action-mouse",
    ),
    ("mouse_move", "Move Cursor", "move", "--action-mouse"),
    ("mouse_down", "Hold Mouse Button", "mouse", "--action-mouse"),
    (
        "mouse_up",
        "Release Mouse Button",
        "mouse",
        "--action-mouse",
    ),
    ("scroll", "Scroll Wheel", "scroll", "--action-mouse"),
    ("key_press", "Press Key", "keyboard", "--action-key"),
    ("key_write", "Type Text", "keyboard", "--action-key"),
    ("wait", "Wait", "clock", "--action-wait"),
    ("window_move", "Move Window", "move", "--action-window"),
    (
        "window_resize",
        "Resize Window",
        "maximize",
        "--action-window",
    ),
    (
        "window_activate",
        "Focus Window",
        "focus",
        "--action-window",
    ),
    ("run_command", "Run Command", "terminal", "--action-system"),
    ("open_url", "Open URL", "globe", "--action-system"),
    ("condition", "If Condition", "git-branch", "--action-system"),
    (
        "set_variable",
        "Set Variable",
        "variable",
        "--action-system",
    ),
    (
        "capture_text",
        "Capture Text",
        "scan-text",
        "--action-system",
    ),
    (
        "webhook",
        "Discord Webhook",
        "message-square",
        "--action-system",
    ),
];

pub const THEME_NAMES: &[&str] = &[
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

pub fn trigger_mode_label(key: &str) -> String {
    TRIGGER_MODES
        .iter()
        .find(|(value, _)| *value == key)
        .map(|(_, label)| (*label).to_string())
        .unwrap_or_else(|| key.to_string())
}

pub fn input_method_label(key: &str) -> String {
    INPUT_METHODS
        .iter()
        .find(|(value, _)| *value == key)
        .map(|(_, label)| (*label).to_string())
        .unwrap_or_else(|| key.to_string())
}

pub fn action_label(key: &str) -> String {
    ACTION_INFO
        .iter()
        .find(|(value, _, _, _)| *value == key)
        .map(|(_, label, _, _)| (*label).to_string())
        .unwrap_or_else(|| key.to_string())
}

pub fn action_color_token(key: &str) -> String {
    ACTION_INFO
        .iter()
        .find(|(value, _, _, _)| *value == key)
        .map(|(_, _, _, token)| (*token).to_string())
        .unwrap_or_else(|| "--text-muted".to_string())
}

pub fn action_icon_name(key: &str) -> String {
    ACTION_INFO
        .iter()
        .find(|(value, _, _, _)| *value == key)
        .map(|(_, _, icon, _)| (*icon).to_string())
        .unwrap_or_else(|| "dot".to_string())
}
