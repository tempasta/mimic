use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::models::constants::THEME_NAMES;

// PORT NOTE: Catppuccin accent overrides are applied by the frontend on top of
// the base Catppuccin palettes. Rust only validates the persisted accent name.
pub const CATPPUCCIN_ACCENT_NAMES: &[&str] = &[
    "rosewater",
    "flamingo",
    "pink",
    "mauve",
    "red",
    "maroon",
    "peach",
    "yellow",
    "green",
    "teal",
    "sky",
    "sapphire",
    "blue",
    "lavender",
];

pub fn normalize_catppuccin_accent(value: &str) -> String {
    let lower = value.trim().to_lowercase();
    if CATPPUCCIN_ACCENT_NAMES.contains(&lower.as_str()) {
        lower
    } else {
        "blue".to_string()
    }
}

pub const THEME_TOKEN_KEYS: &[&str] = &[
    "--bg-base",
    "--bg-panel",
    "--bg-elevated",
    "--bg-input",
    "--bg-tree",
    "--bg-console",
    "--bg-row-alt",
    "--border-color",
    "--text-primary",
    "--text-muted",
    "--text-on-accent",
    "--accent-primary",
    "--accent-hover",
    "--accent-active",
    "--accent-soft",
    "--selection-bg",
    "--status-active",
    "--status-active-bg",
    "--status-active-fg",
    "--status-warning",
    "--status-warning-bg",
    "--status-warning-fg",
    "--status-armed-bg",
    "--status-armed-fg",
    "--status-danger",
    "--status-danger-bg",
    "--action-mouse",
    "--action-key",
    "--action-wait",
    "--action-window",
    "--action-system",
    "--accent-cyan",
    "--accent-purple",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeDefinition {
    pub name: String,
    pub tokens: BTreeMap<String, String>,
}
const THEME_PALETTES: &[(&str, [&str; 33])] = &[
    (
        "Default (Mimic)",
        [
            "#11151c", "#1a2029", "#232b36", "#0d1117", "#161b22", "#0b0f14", "#141a22", "#303a48",
            "#e6edf3", "#8b98a9", "#ffffff", "#3b82f6", "#2563eb", "#1d4ed8", "#60a5fa", "#2f4f7f",
            "#34d399", "#123b2b", "#6ee7b7", "#fbbf24", "#3a2d0b", "#fcd34d", "#102a43", "#93c5fd",
            "#f87171", "#3b1414", "#7dd3fc", "#c4b5fd", "#94a3b8", "#fcd34d", "#6ee7b7", "#22d3ee",
            "#c084fc",
        ],
    ),
    (
        "Catppuccin Mocha",
        [
            "#181825", "#1e1e2e", "#313244", "#11111b", "#181825", "#11111b", "#1e1e2e", "#45475a",
            "#cdd6f4", "#a6adc8", "#11111b", "#89b4fa", "#9bbffb", "#6e90c8", "#a1c0f8", "#2a3f5f",
            "#a6e3a1", "#1e2d24", "#a6e3a1", "#f9e2af", "#2f2a1e", "#f9e2af", "#1e2436", "#a1c0f8",
            "#f38ba8", "#2e1f2a", "#89dceb", "#cba6f7", "#a6adc8", "#f9e2af", "#a6e3a1", "#89dceb",
            "#cba6f7",
        ],
    ),
    (
        "Catppuccin Macchiato",
        [
            "#24273a", "#363a4f", "#494d64", "#1e2030", "#1e2030", "#191b29", "#2d3044", "#60657e",
            "#cad3f5", "#a5adcb", "#ffffff", "#8aadf4", "#9cb9f6", "#6e8ac3", "#a0baf4", "#5c71a0",
            "#a6da95", "#3b474a", "#a6da95", "#eed49f", "#48464c", "#eed49f", "#363f5b", "#a0baf4",
            "#ed8796", "#48384b", "#91d7e3", "#c6a0f6", "#a5adcb", "#eed49f", "#a6da95", "#91d7e3",
            "#c6a0f6",
        ],
    ),
    (
        "Catppuccin Frappe",
        [
            "#303446", "#414559", "#51576d", "#292c3c", "#292c3c", "#222431", "#383c50", "#666d85",
            "#c6d0f5", "#a5adce", "#ffffff", "#8caaee", "#9db7f1", "#7088be", "#a0b7f0", "#6375a2",
            "#a6d189", "#455052", "#a6d189", "#e5c890", "#514f53", "#e5c890", "#414964", "#a0b7f0",
            "#e78284", "#514251", "#99d1db", "#ca9ee6", "#a5adce", "#e5c890", "#a6d189", "#99d1db",
            "#ca9ee6",
        ],
    ),
    (
        "Catppuccin Latte",
        [
            "#eff1f5", "#e6e9ef", "#ccd0da", "#ffffff", "#ffffff", "#f5f6f8", "#eaedf2", "#b5b9c6",
            "#4c4f69", "#6c6f85", "#ffffff", "#1e66f5", "#1a57d0", "#1852c4", "#2e5ec4", "#7ca5f5",
            "#40a02b", "#d0e2d1", "#6cb45e", "#df8e1d", "#ecdfce", "#e3a753", "#c9d8f5", "#2e5ec4",
            "#d20f39", "#eac8d3", "#04a5e5", "#8839ef", "#6c6f85", "#df8e1d", "#40a02b", "#04a5e5",
            "#8839ef",
        ],
    ),
    (
        "Gruvbox Dark",
        [
            "#282828", "#3c3836", "#504945", "#1d2021", "#1d2021", "#1c1c1c", "#32302f", "#6c6359",
            "#ebdbb2", "#a89984", "#ffffff", "#89b0ae", "#9bbcba", "#6e8d8b", "#abbfaf", "#5d7372",
            "#b8bb26", "#424228", "#b8bb26", "#fabd2f", "#4e4329", "#fabd2f", "#394040", "#abbfaf",
            "#fb4934", "#4e2e2a", "#8ec07c", "#d3869b", "#a89984", "#fabd2f", "#b8bb26", "#8ec07c",
            "#d3869b",
        ],
    ),
    (
        "Gruvbox Light",
        [
            "#fbf1c7", "#ebdbb2", "#d5c4a1", "#f2e5bc", "#f2e5bc", "#fcf6db", "#f3e6bc", "#b9ab8e",
            "#3c3836", "#7c6f64", "#ffffff", "#458588", "#3b7174", "#376a6d", "#426a6b", "#97b6a4",
            "#79740e", "#e4daa6", "#9a933c", "#b57614", "#eedba7", "#c69541", "#dadebc", "#426a6b",
            "#9d0006", "#eac6a4", "#427b58", "#8f3f71", "#7c6f64", "#b57614", "#79740e", "#427b58",
            "#8f3f71",
        ],
    ),
    (
        "Dracula",
        [
            "#282a36", "#44475a", "#6272a4", "#21222c", "#21222c", "#1c1d26", "#363848", "#7d8ab2",
            "#f8f8f2", "#8b96b8", "#ffffff", "#bd93f9", "#c7a3fa", "#9776c7", "#d2b6f7", "#7a64a1",
            "#50fa7b", "#2f4f42", "#50fa7b", "#f1fa8c", "#4c4f45", "#f1fa8c", "#433d59", "#d2b6f7",
            "#ff5555", "#4f323c", "#8be9fd", "#ff79c6", "#8b96b8", "#f1fa8c", "#50fa7b", "#8be9fd",
            "#ff79c6",
        ],
    ),
    (
        "Nord",
        [
            "#2e3440", "#3b4252", "#434c5e", "#242933", "#242933", "#20242d", "#343b49", "#616979",
            "#eceff4", "#aeb6c4", "#ffffff", "#88c0d0", "#9ac9d7", "#6d9aa6", "#abd0dd", "#60818f",
            "#a3be8c", "#434d4e", "#a3be8c", "#ebcb8b", "#504f4e", "#ebcb8b", "#3e4d5a", "#abd0dd",
            "#bf616a", "#483c48", "#8fbcbb", "#b48ead", "#aeb6c4", "#ebcb8b", "#a3be8c", "#8fbcbb",
            "#b48ead",
        ],
    ),
    (
        "Tokyo Night",
        [
            "#1a1b26", "#292e42", "#414868", "#16161e", "#16161e", "#12131b", "#222434", "#585f81",
            "#c0caf5", "#7a86b8", "#ffffff", "#7aa2f7", "#8eb0f8", "#6282c6", "#92b0f6", "#4f6599",
            "#9ece6a", "#323b32", "#9ece6a", "#e0af68", "#3e3632", "#e0af68", "#2b334c", "#92b0f6",
            "#f7768e", "#422b39", "#7dcfff", "#bb9af7", "#7a86b8", "#e0af68", "#9ece6a", "#7dcfff",
            "#bb9af7",
        ],
    ),
    (
        "Solarized Dark",
        [
            "#002b36", "#073642", "#586e75", "#00212b", "#00212b", "#001e26", "#04303c", "#63777d",
            "#93a1a1", "#657b83", "#ffffff", "#268bd2", "#479cd9", "#1e6fa8", "#4c93c1", "#15608c",
            "#859900", "#183f2c", "#859900", "#b58900", "#213c2c", "#b58900", "#073c52", "#4c93c1",
            "#dc322f", "#282c35", "#2aa198", "#6c71c4", "#657b83", "#b58900", "#859900", "#2aa198",
            "#6c71c4",
        ],
    ),
    (
        "Solarized Light",
        [
            "#fdf6e3", "#eee8d5", "#d5cfba", "#ffffff", "#ffffff", "#fef9ed", "#f6efdc", "#bebeae",
            "#586e75", "#93a1a1", "#ffffff", "#268bd2", "#2076b2", "#1e6fa8", "#3881b1", "#87bbda",
            "#859900", "#e7e5ba", "#a3b039", "#b58900", "#f0e2ba", "#c7a439", "#d6e3e0", "#3881b1",
            "#dc322f", "#f7d3c3", "#2aa198", "#6c71c4", "#93a1a1", "#b58900", "#859900", "#2aa198",
            "#6c71c4",
        ],
    ),
];

fn theme_from_palette(name: &str, palette: [&str; 33]) -> ThemeDefinition {
    let mut tokens = BTreeMap::new();
    for (key, value) in THEME_TOKEN_KEYS.iter().zip(palette.iter()) {
        tokens.insert((*key).to_string(), (*value).to_string());
    }
    ThemeDefinition {
        name: name.to_string(),
        tokens,
    }
}

pub fn theme_names() -> Vec<&'static str> {
    THEME_NAMES.to_vec()
}

pub fn default_theme() -> ThemeDefinition {
    match THEME_PALETTES.first() {
        Some((name, palette)) => theme_from_palette(name, *palette),
        None => ThemeDefinition {
            name: "Default (Mimic)".to_string(),
            tokens: BTreeMap::new(),
        },
    }
}

pub fn get_theme(name: &str) -> ThemeDefinition {
    THEME_PALETTES
        .iter()
        .find(|(theme_name, _)| *theme_name == name)
        .map(|(theme_name, palette)| theme_from_palette(theme_name, *palette))
        .unwrap_or_else(default_theme)
}

pub fn all_themes() -> Vec<ThemeDefinition> {
    theme_names().into_iter().map(get_theme).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_twelve_themes_have_33_tokens() {
        let themes = all_themes();
        assert_eq!(themes.len(), 12);
        let names: Vec<&str> = themes.iter().map(|theme| theme.name.as_str()).collect();
        assert_eq!(names, THEME_NAMES);
        for theme in &themes {
            assert_eq!(theme.tokens.len(), 33, "theme {}", theme.name);
            for key in THEME_TOKEN_KEYS {
                assert!(
                    theme.tokens.contains_key(*key),
                    "{} missing {}",
                    theme.name,
                    key
                );
            }
        }
    }

    #[test]
    fn default_theme_values_match_python() {
        let theme = default_theme();
        assert_eq!(
            theme.tokens.get("--bg-base").map(String::as_str),
            Some("#11151c")
        );
        assert_eq!(
            theme.tokens.get("--accent-primary").map(String::as_str),
            Some("#3b82f6")
        );
        assert_eq!(
            theme.tokens.get("--status-active").map(String::as_str),
            Some("#34d399")
        );
    }

    #[test]
    fn mocha_theme_uses_darker_catppuccin_surfaces() {
        let theme = get_theme("Catppuccin Mocha");
        assert_eq!(theme.name, "Catppuccin Mocha");
        assert_eq!(
            theme.tokens.get("--bg-base").map(String::as_str),
            Some("#181825")
        );
        assert_eq!(
            theme.tokens.get("--bg-console").map(String::as_str),
            Some("#11111b")
        );
        assert_eq!(
            theme.tokens.get("--accent-primary").map(String::as_str),
            Some("#89b4fa")
        );
    }

    #[test]
    fn unknown_theme_falls_back_to_default() {
        let theme = get_theme("Does Not Exist");
        assert_eq!(theme.name, "Default (Mimic)");
        assert_eq!(theme.tokens, default_theme().tokens);
    }

    #[test]
    fn catppuccin_accents_are_validated_and_default_to_blue() {
        assert_eq!(CATPPUCCIN_ACCENT_NAMES.len(), 14);
        assert_eq!(normalize_catppuccin_accent(" RoseWater "), "rosewater");
        assert_eq!(normalize_catppuccin_accent("lavender"), "lavender");
        assert_eq!(normalize_catppuccin_accent(""), "blue");
        assert_eq!(normalize_catppuccin_accent("not-an-accent"), "blue");
    }
}
