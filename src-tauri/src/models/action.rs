use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::models::constants::{action_icon_name, action_label};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Action {
    #[serde(rename = "type")]
    pub action_type: String,
    #[serde(default)]
    pub params: Map<String, Value>,
}

impl Action {
    pub fn new(action_type: impl Into<String>, params: Map<String, Value>) -> Self {
        Self {
            action_type: action_type.into(),
            params,
        }
    }

    pub fn label(&self) -> String {
        action_label(&self.action_type)
    }

    pub fn icon_name(&self) -> String {
        action_icon_name(&self.action_type)
    }

    fn get_str(&self, key: &str, default: &str) -> String {
        match self.params.get(key) {
            Some(Value::String(value)) => value.clone(),
            Some(Value::Null) | None => default.to_string(),
            Some(value) => value.to_string(),
        }
    }

    fn get_display(&self, key: &str) -> String {
        match self.params.get(key) {
            Some(Value::Null) | None => "None".to_string(),
            Some(Value::String(value)) => value.clone(),
            Some(value) => value.to_string(),
        }
    }

    fn get_bool(&self, key: &str) -> bool {
        self.params
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    fn branch_len(&self, key: &str) -> usize {
        match self.params.get(key) {
            Some(Value::Array(items)) => items.len(),
            _ => 0,
        }
    }

    pub fn summary(&self) -> String {
        let p = &self.params;
        let mut base = match self.action_type.as_str() {
            "mouse_move" => format!(
                "Move to ({}, {}) over {}s",
                self.get_display("x"),
                self.get_display("y"),
                self.params
                    .get("duration")
                    .map(Value::to_string)
                    .unwrap_or_else(|| "0.1".to_string())
            ),
            "mouse_click" => format!(
                "Click {} x{} at ({}, {})",
                self.get_str("button", "left"),
                self.params
                    .get("clicks")
                    .map(Value::to_string)
                    .unwrap_or_else(|| "1".to_string()),
                self.get_display("x"),
                self.get_display("y")
            ),
            "mouse_down" => format!(
                "Hold {} button at ({}, {})",
                self.get_str("button", "left"),
                self.get_display("x"),
                self.get_display("y")
            ),
            "mouse_up" => format!(
                "Release {} button at ({}, {})",
                self.get_str("button", "left"),
                self.get_display("x"),
                self.get_display("y")
            ),
            "scroll" => {
                let px = p.get("x");
                let py = p.get("y");
                let pos = if matches!(px, Some(Value::Number(_)))
                    && matches!(py, Some(Value::Number(_)))
                {
                    format!("({}, {})", self.get_display("x"), self.get_display("y"))
                } else {
                    "current cursor".to_string()
                };
                format!(
                    "Scroll {} notches at {}",
                    self.params
                        .get("amount")
                        .map(Value::to_string)
                        .unwrap_or_else(|| "-3".to_string()),
                    pos
                )
            }
            "key_press" => format!("Press key '{}'", self.get_display("key")),
            "key_write" => {
                let text = self.get_str("text", "");
                let truncated: String = text.chars().take(25).collect();
                let suffix = if text.chars().count() > 25 { "..." } else { "" };
                format!("Type text \"{}{}\"", truncated, suffix)
            }
            "wait" => {
                if self.get_bool("random") {
                    format!(
                        "Wait random {}-{}s",
                        self.params
                            .get("random_min")
                            .map(Value::to_string)
                            .unwrap_or_else(|| "0.1".to_string()),
                        self.params
                            .get("random_max")
                            .map(Value::to_string)
                            .unwrap_or_else(|| "1.0".to_string())
                    )
                } else {
                    format!(
                        "Wait {}s",
                        self.params
                            .get("seconds")
                            .map(Value::to_string)
                            .unwrap_or_else(|| "1.0".to_string())
                    )
                }
            }
            "window_move" => format!(
                "Move window '{}' to ({}, {})",
                if self.get_str("window", "").is_empty() {
                    "macro target".to_string()
                } else {
                    self.get_str("window", "")
                },
                self.params
                    .get("x")
                    .map(Value::to_string)
                    .unwrap_or_else(|| "0".to_string()),
                self.params
                    .get("y")
                    .map(Value::to_string)
                    .unwrap_or_else(|| "0".to_string())
            ),
            "window_resize" => format!(
                "Resize window '{}' to {}x{}",
                if self.get_str("window", "").is_empty() {
                    "macro target".to_string()
                } else {
                    self.get_str("window", "")
                },
                self.params
                    .get("width")
                    .map(Value::to_string)
                    .unwrap_or_else(|| "0".to_string()),
                self.params
                    .get("height")
                    .map(Value::to_string)
                    .unwrap_or_else(|| "0".to_string())
            ),
            "window_activate" => format!(
                "Activate window '{}'",
                if self.get_str("window", "").is_empty() {
                    "macro target".to_string()
                } else {
                    self.get_str("window", "")
                }
            ),
            "run_command" => {
                let command = self.get_str("command", "");
                let truncated: String = command.chars().take(40).collect();
                let suffix = if command.chars().count() > 40 {
                    "..."
                } else {
                    ""
                };
                format!("Run command \"{}{}\"", truncated, suffix)
            }
            "open_url" => format!("Open URL {}", self.get_str("url", "")),
            "condition" => {
                let check = if self.get_str("check", "") == "text" {
                    "text"
                } else {
                    "image"
                };
                let then_n = self.branch_len("then");
                let else_n = self.branch_len("else");
                let steps = format!("{} step{}", then_n, if then_n == 1 { "" } else { "s" });
                let mut text = format!("If {} found \u{2192} {}", check, steps);
                if else_n > 0 {
                    text.push_str(&format!(" (else {})", else_n));
                }
                text
            }
            "set_variable" => format!(
                "Set '{}' = {}",
                self.get_str("var", ""),
                self.get_str("value", "")
            ),
            "capture_text" => format!("Capture text into '{}'", self.get_str("var", "")),
            "webhook" => {
                let mut text = "Send Discord webhook".to_string();
                let content = self.get_str("content", "");
                if !content.is_empty() {
                    let truncated: String = content.chars().take(25).collect();
                    let suffix = if content.chars().count() > 25 {
                        "..."
                    } else {
                        ""
                    };
                    text.push_str(&format!(" \"{}{}\"", truncated, suffix));
                }
                let username = self.get_str("username", "");
                let username = username.trim();
                if !username.is_empty() {
                    text.push_str(&format!(" as {}", username));
                }
                text
            }
            other => format!("{}: {:?}", other, p),
        };

        if self.get_bool("use_macro_image")
            && matches!(
                self.action_type.as_str(),
                "mouse_click" | "mouse_move" | "mouse_down" | "mouse_up"
            )
        {
            base.push_str(" [on macro image]");
        }
        if let Some(wait) = p.get("wait_after") {
            let truthy = match wait {
                Value::Number(n) => n.as_f64().is_some_and(|v| v != 0.0),
                Value::Bool(v) => *v,
                Value::String(s) => !s.is_empty() && s != "0",
                _ => false,
            };
            if truthy {
                base.push_str(&format!(" + wait {}s", wait));
            }
        }
        base
    }
}
