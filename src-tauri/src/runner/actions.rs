//! Action execution for the worker loop.

use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};

use crate::input::{dispatch_action, hardware, shift_window};
use crate::models::action::Action;
use crate::models::constants::FULL_MONITOR_TARGET;
use crate::models::trigger::MacroTrigger;
use crate::runner::conditions::{
    MAX_CONDITION_DEPTH, actions_from_raw, branch_key, parse_condition, substitute_variables,
};
use crate::runner::system_actions::run_system_action;
use crate::runner::worker::Worker;
use crate::vision::{capture, matcher, targets};

const SYSTEM_ACTIONS: &[&str] = &[
    "window_move",
    "window_resize",
    "window_activate",
    "run_command",
    "open_url",
    "scroll",
    "webhook",
];

struct ActionContext {
    matched_pos: [i32; 2],
    target_win: String,
    method: String,
    hwnd: Option<windows::Win32::Foundation::HWND>,
    focus_each: bool,
    origin: [i32; 2],
    scale: (f64, f64),
}

fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64().is_some_and(|v| v != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn py_str(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::String(text) => text.clone(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(number) => number.to_string(),
        other => other.to_string(),
    }
}

fn param_py_str(params: &Map<String, Value>, key: &str, default: &str) -> String {
    match params.get(key) {
        Some(value) => py_str(value),
        None => default.to_string(),
    }
}

fn truthy_str(params: &Map<String, Value>, key: &str) -> String {
    match params.get(key) {
        Some(value) if is_truthy(value) => py_str(value),
        _ => String::new(),
    }
}

fn to_f64(value: &Value) -> Result<f64, String> {
    match value {
        Value::Number(number) => number
            .as_f64()
            .ok_or_else(|| "invalid float value".to_string()),
        Value::String(text) => text
            .trim()
            .parse::<f64>()
            .map_err(|_| format!("could not convert string to float: '{}'", text)),
        Value::Bool(value) => Ok(if *value { 1.0 } else { 0.0 }),
        _ => Err("float() argument must be a string or a number".to_string()),
    }
}

/// Parses a float, treating missing, empty and zero-like values as fallback.
fn float_or_falsy(params: &Map<String, Value>, key: &str, fallback: f64) -> Result<f64, String> {
    match params.get(key) {
        None => Ok(fallback),
        Some(value) if !is_truthy(value) => Ok(fallback),
        Some(value) => to_f64(value),
    }
}

fn float_or_zero(params: &Map<String, Value>, key: &str) -> Result<f64, String> {
    float_or_falsy(params, key, 0.0)
}

fn to_i32(value: &Value) -> Result<i32, String> {
    match value {
        Value::Number(number) => number
            .as_i64()
            .map(|value| value as i32)
            .or_else(|| number.as_f64().map(|value| value as i32))
            .ok_or_else(|| "invalid integer value".to_string()),
        Value::String(text) => text
            .trim()
            .parse::<i64>()
            .map(|value| value as i32)
            .map_err(|_| format!("invalid literal for int() with base 10: '{}'", text)),
        Value::Bool(value) => Ok(if *value { 1 } else { 0 }),
        _ => Err("int() argument must be a string or a number".to_string()),
    }
}

fn int_param(params: &Map<String, Value>, key: &str, default: i32) -> Result<i32, String> {
    match params.get(key) {
        None => Ok(default),
        Some(value) => to_i32(value),
    }
}

fn is_window_target(target: &str) -> bool {
    let name = target.trim();
    if name.is_empty() {
        return false;
    }
    name != FULL_MONITOR_TARGET
        && name != "Default Monitor"
        && name != "Monitor 1"
        && !name
            .strip_prefix("Monitor ")
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit()))
}

fn random_uniform(low: f64, high: f64) -> f64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut state = nanos ^ counter.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    state ^= state >> 12;
    state ^= state << 25;
    state ^= state >> 27;
    let mixed = state.wrapping_mul(0x2545_F491_4F6C_DD1D);
    let unit = ((mixed >> 11) as f64) / ((1u64 << 53) as f64);
    let lo = low.min(high);
    let hi = low.max(high);
    lo + (hi - lo) * unit
}

impl Worker {
    pub(crate) fn execute_actions(
        &mut self,
        matched_pos: [i32; 2],
        trigger: &MacroTrigger,
    ) -> Result<(), String> {
        let method = trigger.input_method.clone();
        let target_win = trigger.target_window.clone();
        // Monitor targets have no hwnd; input falls through to the absolute
        // screen-coordinate path.
        let hwnd = if is_window_target(&target_win) {
            targets::resolve_window_handle(&target_win)
        } else {
            None
        };
        if method == "sendinput" && hwnd.is_some() {
            hardware::ensure_window_focused(hwnd);
        }
        let focus_each = !matches!(method.as_str(), "sendinput" | "shift_window_activate");

        // Target-relative action coordinates use the live capture origin and
        // window scale. Monitor targets have a fixed rect and no scaling.
        let mut origin = [0, 0];
        let mut scale = (1.0, 1.0);
        if target_win != FULL_MONITOR_TARGET {
            if let Ok(Some(frame)) = self.get_frame(&target_win) {
                origin = frame.origin;
                scale = capture::coordinate_scale(&frame, trigger);
            } else {
                origin = [0, 0];
                scale = (1.0, 1.0);
            }
        }

        let saved_rect = if method == "shift_window_activate" {
            hwnd.and_then(shift_window::capture_window_rect)
        } else {
            None
        };

        let actions = self.macro_def.actions.clone();
        let mut ctx = ActionContext {
            matched_pos,
            target_win,
            method,
            hwnd,
            focus_each,
            origin,
            scale,
        };
        let result = self.run_action_list(&actions, &mut ctx, 0);
        if let (Some(rect), Some(target)) = (saved_rect, hwnd) {
            shift_window::restore_window_position(target, rect);
        }
        result
    }

    fn run_action_list(
        &mut self,
        actions: &[Action],
        ctx: &mut ActionContext,
        depth: u32,
    ) -> Result<(), String> {
        let total = actions.len();
        for (index, act) in actions.iter().enumerate() {
            if self.control.stop.load(Ordering::SeqCst) {
                break;
            }
            while self.control.paused.load(Ordering::SeqCst)
                && !self.control.stop.load(Ordering::SeqCst)
            {
                thread::sleep(Duration::from_millis(50));
            }
            if !self.run_single_action(act, index + 1, total, ctx, depth)? {
                break;
            }
        }
        Ok(())
    }

    fn run_single_action(
        &mut self,
        act: &Action,
        idx: usize,
        total: usize,
        ctx: &mut ActionContext,
        depth: u32,
    ) -> Result<bool, String> {
        let name = self.macro_def.name.clone();
        let p = &act.params;

        if act.action_type == "condition" {
            self.run_condition(act, ctx, depth)?;
            return Ok(true);
        }

        if act.action_type == "set_variable" {
            let var = truthy_str(p, "var").trim().to_string();
            if !var.is_empty() {
                let raw = param_py_str(p, "value", "");
                let value = substitute_variables(&raw, &self.variables);
                self.variables.insert(var.clone(), value.clone());
                self.log(format!(
                    "[{}]   [{}/{}] Set '{}' = {}",
                    name, idx, total, var, value
                ));
            }
            return Ok(true);
        }

        if act.action_type == "capture_text" {
            self.log(format!(
                "[{}]   [{}/{}] {}",
                name,
                idx,
                total,
                act.summary()
            ));
            let var = truthy_str(p, "var").trim().to_string();
            if !var.is_empty() {
                let text = self.capture_ocr_text();
                let count = text.chars().count();
                self.variables.insert(var.clone(), text);
                self.log(format!(
                    "[{}]   Captured {} char(s) into '{}'.",
                    name, count, var
                ));
            }
            return Ok(true);
        }

        if act.action_type == "wait" {
            let seconds = if p.get("random").is_some_and(is_truthy) {
                let low_value = p
                    .get("random_min")
                    .cloned()
                    .unwrap_or_else(|| Value::from(0.1));
                let high_value = p
                    .get("random_max")
                    .cloned()
                    .unwrap_or_else(|| Value::from(1.0));
                let low = to_f64(&low_value)?;
                let high = to_f64(&high_value)?;
                random_uniform(low, high)
            } else {
                let value = p
                    .get("seconds")
                    .cloned()
                    .unwrap_or_else(|| Value::from(1.0));
                to_f64(&value)?
            };
            return Ok(self.wait_with_stop(seconds));
        }

        if SYSTEM_ACTIONS.contains(&act.action_type.as_str()) {
            self.log(format!(
                "[{}]   [{}/{}] {}",
                name,
                idx,
                total,
                act.summary()
            ));
            let log = |line: &str| {
                self.log(format!("[{}] {}", name, line));
            };
            run_system_action(&act.action_type, p, &ctx.target_win, &self.variables, &log);
            return self.apply_action_delay(act);
        }

        let owned_action;
        let act = if act.action_type == "key_write" {
            let original = p.get("text");
            let raw_text = match original {
                None => String::new(),
                Some(value) => py_str(value),
            };
            let text = substitute_variables(&raw_text, &self.variables);
            let changed = match original {
                None => false,
                Some(Value::String(existing)) => existing != &text,
                Some(_) => true,
            };
            if changed {
                let mut params = p.clone();
                params.insert("text".to_string(), Value::String(text));
                owned_action = Action::new(act.action_type.clone(), params);
                &owned_action
            } else {
                act
            }
        } else {
            act
        };
        let p = &act.params;

        let [mut x, mut y] = ctx.matched_pos;
        if p.get("x").is_some_and(|value| !value.is_null())
            && p.get("y").is_some_and(|value| !value.is_null())
        {
            let vx = p.get("x").map(to_f64).transpose()?.unwrap_or(0.0);
            let vy = p.get("y").map(to_f64).transpose()?.unwrap_or(0.0);
            x = (ctx.origin[0] as f64 + vx * ctx.scale.0) as i32;
            y = (ctx.origin[1] as f64 + vy * ctx.scale.1) as i32;
        }

        if matches!(
            act.action_type.as_str(),
            "mouse_click" | "mouse_move" | "mouse_down" | "mouse_up"
        ) && p.get("use_macro_image").is_some_and(is_truthy)
        {
            let Some(found) = self.locate_for_action(p, &ctx.target_win)? else {
                self.log(format!(
                    "[{}]   [{}/{}] Macro image not found, skipping.",
                    name, idx, total
                ));
                return Ok(true);
            };
            let offset_x = int_param(p, "offset_x", 0)?;
            let offset_y = int_param(p, "offset_y", 0)?;
            x = found[0] + (offset_x as f64 * ctx.scale.0) as i32;
            y = found[1] + (offset_y as f64 * ctx.scale.1) as i32;
        }

        self.log(format!(
            "[{}]   [{}/{}] ({}) {}",
            name,
            idx,
            total,
            ctx.method,
            act.summary()
        ));
        dispatch_action(act, x, y, ctx.hwnd, &ctx.method, ctx.focus_each, ctx.origin)?;
        self.apply_action_delay(act)
    }

    fn apply_action_delay(&self, act: &Action) -> Result<bool, String> {
        let wait_after = float_or_zero(&act.params, "wait_after")?;
        if wait_after > 0.0 {
            return Ok(self.wait_with_stop(wait_after));
        }
        if self.macro_def.trigger.action_delay > 0.0 {
            return Ok(self.wait_with_stop(self.macro_def.trigger.action_delay));
        }
        Ok(true)
    }

    fn run_condition(
        &mut self,
        act: &Action,
        ctx: &mut ActionContext,
        depth: u32,
    ) -> Result<(), String> {
        if depth >= MAX_CONDITION_DEPTH {
            return Ok(());
        }
        let name = self.macro_def.name.clone();
        let context_template = self.macro_def.trigger.template_path.clone();
        let context_confidence = self.macro_def.trigger.confidence;
        let spec = parse_condition(&act.params, &context_template, context_confidence);
        let found = self.condition_finder(&spec);
        self.log(format!(
            "[{}]   Condition {}; running '{}' branch.",
            name,
            if found { "matched" } else { "not matched" },
            branch_key(found)
        ));
        let raw = act.params.get(branch_key(found));
        let sub_actions = actions_from_raw(raw);
        self.run_action_list(&sub_actions, ctx, depth + 1)
    }

    fn locate_for_action(
        &mut self,
        params: &Map<String, Value>,
        target_win: &str,
    ) -> Result<Option<[i32; 2]>, String> {
        let template_path = self.macro_def.trigger.template_path.clone();
        if template_path.is_empty() {
            return Ok(None);
        }
        let confidence = match params.get("scan_confidence") {
            None => self.macro_def.trigger.confidence,
            Some(value) => to_f64(value)?,
        };
        let timeout = float_or_zero(params, "retry_timeout")?;
        let interval = float_or_falsy(params, "retry_interval", 0.25)?.max(0.05);
        let deadline = Instant::now() + Duration::from_secs_f64(timeout.max(0.0));
        loop {
            if let Some(position) =
                self.find_image_on_screen(&template_path, target_win, confidence)
            {
                return Ok(Some(position));
            }
            if timeout <= 0.0
                || Instant::now() >= deadline
                || self.control.stop.load(Ordering::SeqCst)
            {
                return Ok(None);
            }
            if !self.wait_with_stop(interval) {
                return Ok(None);
            }
        }
    }

    fn find_image_on_screen(
        &mut self,
        template_path: &str,
        target_win: &str,
        confidence: f64,
    ) -> Option<[i32; 2]> {
        let abs = crate::paths::abs_path(template_path);
        let (grayscale, multi_scale) = self.matching_options();
        let template = matcher::load_prepared_template(&abs, grayscale).ok()?;
        let frame = self.get_frame(target_win).ok().flatten()?;
        let prepared_screen = matcher::PreparedScreen::new(&frame.image, grayscale);
        let (score, position) =
            matcher::find_template_prepared(&prepared_screen, &template, confidence, multi_scale)?;
        let _ = score;
        let (tw, th) = template.dimensions();
        Some([
            frame.origin[0] + position[0] + tw as i32 / 2,
            frame.origin[1] + position[1] + th as i32 / 2,
        ])
    }
}
