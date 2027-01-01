use serde::{Deserialize, Serialize};

use crate::models::action::Action;
use crate::models::constants::STATE_VERSION;
use crate::models::trigger::MacroTrigger;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Macro {
    pub name: String,
    pub enabled: bool,
    pub hotkey: String,
    pub last_run: f64,
    pub trigger: MacroTrigger,
    pub actions: Vec<Action>,
}

impl Macro {
    pub fn default_enabled(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            enabled: true,
            hotkey: String::new(),
            last_run: 0.0,
            trigger: MacroTrigger::default(),
            actions: Vec::new(),
        }
    }

    pub fn all_templates(&self) -> Vec<String> {
        self.trigger.all_templates()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub macros: Vec<Macro>,
}

impl Profile {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            macros: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StateFile {
    pub version: u32,
    pub active_profile: String,
    pub profiles: Vec<Profile>,
}

impl Default for StateFile {
    fn default() -> Self {
        Self {
            version: STATE_VERSION,
            active_profile: "Default".to_string(),
            profiles: vec![Profile::new("Default")],
        }
    }
}

pub fn collect_action_image_paths(actions: &[Action], out: &mut Vec<String>) {
    for action in actions {
        for key in ["template_path", "scan_image"] {
            if let Some(serde_json::Value::String(path)) = action.params.get(key) {
                if !path.is_empty() && !out.contains(path) {
                    out.push(path.clone());
                }
            }
        }
        if action.action_type == "condition" {
            for branch in ["then", "else"] {
                if let Some(serde_json::Value::Array(items)) = action.params.get(branch) {
                    let mut nested = Vec::new();
                    for item in items {
                        if let Ok(action) = serde_json::from_value::<Action>(item.clone()) {
                            nested.push(action);
                        }
                    }
                    collect_action_image_paths(&nested, out);
                }
            }
        }
    }
}

pub fn iter_image_paths(macros: &[Macro]) -> Vec<String> {
    let mut out = Vec::new();
    for macro_def in macros {
        for path in macro_def.all_templates() {
            if !path.is_empty() && !out.contains(&path) {
                out.push(path);
            }
        }
        collect_action_image_paths(&macro_def.actions, &mut out);
    }
    out
}
