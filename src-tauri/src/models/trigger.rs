use serde::{Deserialize, Serialize};

use crate::models::constants::{DEFAULT_MONITOR_TARGET, FULL_MONITOR_TARGET};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MacroTrigger {
    pub mode: String,
    pub template_path: String,
    pub template_paths: Vec<String>,
    pub region: Option<[i32; 4]>,
    pub scan_whole_screen: bool,
    pub target_window: String,
    pub window_size: Option<[u32; 2]>,
    pub input_method: String,
    pub confidence: f64,
    pub target_text: String,
    pub regex: bool,
    pub match_mode: String,
    pub delay_seconds: f64,
    pub poll_interval: f64,
    pub cooldown_seconds: f64,
    pub loop_enabled: bool,
    pub loop_delay: f64,
    pub action_delay: f64,
    pub fire_once: bool,
    pub max_cycles: u32,
    pub stop_after_seconds: f64,
}

impl Default for MacroTrigger {
    fn default() -> Self {
        Self {
            mode: "image".to_string(),
            template_path: String::new(),
            template_paths: Vec::new(),
            region: None,
            scan_whole_screen: false,
            target_window: FULL_MONITOR_TARGET.to_string(),
            window_size: None,
            input_method: "sendmessage_activate".to_string(),
            confidence: 0.85,
            target_text: String::new(),
            regex: false,
            match_mode: "any".to_string(),
            delay_seconds: 1.0,
            poll_interval: 0.25,
            cooldown_seconds: 2.0,
            loop_enabled: true,
            loop_delay: 0.5,
            action_delay: 0.0,
            fire_once: false,
            max_cycles: 0,
            stop_after_seconds: 0.0,
        }
    }
}

impl MacroTrigger {
    pub fn all_template_refs(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        if !self.template_path.is_empty() {
            out.push(self.template_path.as_str());
        }
        for path in &self.template_paths {
            let path = path.as_str();
            if !path.is_empty() && !out.contains(&path) {
                out.push(path);
            }
        }
        out
    }

    pub fn all_templates(&self) -> Vec<String> {
        self.all_template_refs()
            .into_iter()
            .map(str::to_string)
            .collect()
    }

    pub fn is_monitor_target(&self) -> bool {
        let target = self.target_window.trim();
        target == FULL_MONITOR_TARGET
            || target == DEFAULT_MONITOR_TARGET
            || target == "Monitor 1"
            || target
                .strip_prefix("Monitor ")
                .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
    }
}
