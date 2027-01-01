use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::models::constants::THEME_NAMES;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeDefinition {
    pub name: String,
    pub tokens: BTreeMap<String, String>,
}

pub fn theme_names() -> Vec<&'static str> {
    THEME_NAMES.to_vec()
}

pub fn default_theme() -> ThemeDefinition {
    let mut tokens = BTreeMap::new();
    for (key, value) in [
        ("--bg-base", "#11151c"),
        ("--bg-panel", "#1a2029"),
        ("--bg-elevated", "#232b36"),
        ("--bg-input", "#0d1117"),
        ("--bg-tree", "#161b22"),
        ("--bg-console", "#0b0f14"),
        ("--bg-row-alt", "#141a22"),
        ("--border-color", "#303a48"),
        ("--text-primary", "#e6edf3"),
        ("--text-muted", "#8b98a9"),
        ("--text-on-accent", "#ffffff"),
        ("--accent-primary", "#3b82f6"),
        ("--accent-hover", "#2563eb"),
        ("--accent-active", "#1d4ed8"),
        ("--accent-soft", "#60a5fa"),
        ("--selection-bg", "#2f4f7f"),
        ("--status-active", "#34d399"),
        ("--status-active-bg", "#123b2b"),
        ("--status-active-fg", "#6ee7b7"),
        ("--status-warning", "#fbbf24"),
        ("--status-warning-bg", "#3a2d0b"),
        ("--status-warning-fg", "#fcd34d"),
        ("--status-armed-bg", "#102a43"),
        ("--status-armed-fg", "#93c5fd"),
        ("--status-danger", "#f87171"),
        ("--status-danger-bg", "#3b1414"),
        ("--action-mouse", "#7dd3fc"),
        ("--action-key", "#c4b5fd"),
        ("--action-wait", "#94a3b8"),
        ("--action-window", "#fcd34d"),
        ("--action-system", "#6ee7b7"),
        ("--accent-cyan", "#22d3ee"),
        ("--accent-purple", "#c084fc"),
    ] {
        tokens.insert(key.to_string(), value.to_string());
    }
    ThemeDefinition {
        name: "Default (Mimic)".to_string(),
        tokens,
    }
}

pub fn get_theme(name: &str) -> ThemeDefinition {
    let _ = name;
    default_theme()
}

pub fn all_themes() -> Vec<ThemeDefinition> {
    theme_names().into_iter().map(get_theme).collect()
}
