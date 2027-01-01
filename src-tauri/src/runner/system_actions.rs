use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::process::Command;

use serde_json::{Map, Value};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowRect, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SetForegroundWindow, SetWindowPos,
};
use windows::core::PCWSTR;

use crate::input::hardware;
use crate::runner::conditions::{build_webhook_payload, substitute_variables};
use crate::runner::webhook::send_webhook_payload;
use crate::vision::targets;

pub const WEBHOOK_TIMEOUT: f64 = 5.0;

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

fn param_str(params: &Map<String, Value>, key: &str, default: &str) -> String {
    match params.get(key) {
        None => default.to_string(),
        Some(value) => py_str(value),
    }
}

fn window_param(params: &Map<String, Value>, key: &str) -> String {
    match params.get(key) {
        Some(value) if is_truthy(value) => py_str(value),
        _ => String::new(),
    }
}

fn parse_int(value: &Value) -> Result<i32, String> {
    match value {
        Value::Number(number) => number
            .as_i64()
            .map(|value| value as i32)
            .or_else(|| number.as_f64().map(|value| value as i32))
            .ok_or_else(|| "invalid integer value".to_string()),
        Value::Bool(value) => Ok(if *value { 1 } else { 0 }),
        Value::String(text) => text
            .trim()
            .parse::<i64>()
            .map(|value| value as i32)
            .map_err(|_| format!("invalid literal for int(): '{}'", text)),
        _ => Err("invalid integer value".to_string()),
    }
}

fn int_field(params: &Map<String, Value>, key: &str, default: i32) -> Result<i32, String> {
    match params.get(key) {
        None => Ok(default),
        Some(value) if !is_truthy(value) => Ok(0),
        Some(value) => parse_int(value),
    }
}

fn flag_true(params: &Map<String, Value>, key: &str) -> bool {
    match params.get(key) {
        Some(Value::String(text)) => matches!(text.to_lowercase().as_str(), "1" | "true" | "yes"),
        Some(Value::Bool(value)) => *value,
        Some(Value::Number(number)) => number.as_i64() == Some(1),
        _ => false,
    }
}

fn is_not_none(params: &Map<String, Value>, key: &str) -> bool {
    params.get(key).is_some_and(|value| !value.is_null())
}

pub fn normalize_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{}", trimmed)
    }
}

fn is_monitor_name(target: &str) -> bool {
    let trimmed = target.trim();
    trimmed == "Full Monitor"
        || trimmed == "Default Monitor"
        || trimmed == "Monitor 1"
        || trimmed
            .strip_prefix("Monitor ")
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit()))
}

fn resolve_window(target_win: &str, explicit: &str) -> Option<HWND> {
    let mut title = explicit.trim().to_string();
    if title.is_empty() || matches!(title.to_lowercase().as_str(), "macro target" | "target") {
        title = target_win.trim().to_string();
    }
    if title.is_empty() || is_monitor_name(&title) || targets::is_monitor_target(&title) {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_invalid() { None } else { Some(hwnd) }
    } else {
        targets::resolve_window_handle(&title)
    }
}

fn wide_string(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn run_inner(
    action_type: &str,
    params: &Map<String, Value>,
    target_win: &str,
    variables: &HashMap<String, String>,
    log: &dyn Fn(&str),
) -> Result<bool, String> {
    if matches!(
        action_type,
        "window_move" | "window_resize" | "window_activate"
    ) {
        let explicit = window_param(params, "window");
        let hwnd = resolve_window(target_win, &explicit);
        let Some(hwnd) = hwnd else {
            let display = if explicit.is_empty() {
                target_win
            } else {
                explicit.as_str()
            };
            log(&format!("  Window not found: {}", display));
            return Ok(false);
        };
        if action_type == "window_activate" {
            let _ = unsafe { SetForegroundWindow(hwnd) };
            return Ok(true);
        }
        let mut rect = windows::Win32::Foundation::RECT::default();
        // PORT NOTE: GetWindowRect reports failure through Result.
        unsafe { GetWindowRect(hwnd, &mut rect) }.map_err(|error| error.to_string())?;
        if action_type == "window_move" {
            let x = int_field(params, "x", rect.left)?;
            let y = int_field(params, "y", rect.top)?;
            unsafe {
                SetWindowPos(
                    hwnd,
                    None,
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                )
            }
            .map_err(|error| error.to_string())?;
        } else {
            let width = int_field(params, "width", rect.right - rect.left)?.max(1);
            let height = int_field(params, "height", rect.bottom - rect.top)?.max(1);
            unsafe {
                SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    width,
                    height,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                )
            }
            .map_err(|error| error.to_string())?;
        }
        return Ok(true);
    }

    if action_type == "scroll" {
        let amount = int_field(params, "amount", -3)?;
        if is_not_none(params, "x") && is_not_none(params, "y") {
            let x = int_field(params, "x", 0)?;
            let y = int_field(params, "y", 0)?;
            hardware::mouse_move(x, y);
        }
        hardware::scroll(amount);
        return Ok(true);
    }

    if action_type == "run_command" {
        let command = param_str(params, "command", "");
        let command = command.trim();
        if command.is_empty() {
            log("  Empty command, skipping.");
            return Ok(false);
        }
        let show_window = flag_true(params, "show_window");
        let mut cmd = Command::new("cmd");
        cmd.arg("/C").arg(command);
        if !show_window {
            cmd.creation_flags(CREATE_NO_WINDOW.0);
        }
        if flag_true(params, "wait") {
            let _ = cmd.status().map_err(|error| error.to_string())?;
        } else {
            let _ = cmd.spawn().map_err(|error| error.to_string())?;
        }
        return Ok(true);
    }

    if action_type == "open_url" {
        let url = param_str(params, "url", "");
        let url = url.trim();
        if url.is_empty() {
            log("  Empty URL, skipping.");
            return Ok(false);
        }
        let url = normalize_url(url);
        let operation = wide_string("open");
        let file = wide_string(&url);
        // PORT NOTE: ShellExecuteW is the native replacement for webbrowser.open.
        let result = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(operation.as_ptr()),
                PCWSTR(file.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (result.0 as isize) <= 32 {
            return Err("ShellExecute failed".to_string());
        }
        return Ok(true);
    }

    if action_type == "webhook" {
        let raw_url = param_str(params, "url", "");
        let url = substitute_variables(&raw_url, variables);
        let url = url.trim();
        if url.is_empty() {
            log("  Empty webhook URL, skipping.");
            return Ok(false);
        }
        let payload = build_webhook_payload(params, variables);
        if payload.is_empty() {
            log("  Webhook has no content or embed; skipping.");
            return Ok(false);
        }
        match send_webhook_payload(url, &payload, WEBHOOK_TIMEOUT) {
            Ok(()) => {
                log("  Discord webhook sent.");
                Ok(true)
            }
            Err(reason) => {
                log(&format!("  Webhook send failed: {}", reason));
                Ok(false)
            }
        }
    } else {
        Ok(false)
    }
}

pub fn run_system_action(
    action_type: &str,
    params: &Map<String, Value>,
    target_win: &str,
    variables: &HashMap<String, String>,
    log: &dyn Fn(&str),
) -> bool {
    match run_inner(action_type, params, target_win, variables, log) {
        Ok(value) => value,
        Err(error) => {
            log(&format!("  System action failed: {}", error));
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_python_style_truthy_flags() {
        let params = json!({"wait": "YES", "show_window": true})
            .as_object()
            .cloned()
            .unwrap_or_default();
        assert!(flag_true(&params, "wait"));
        assert!(flag_true(&params, "show_window"));
        assert!(!flag_true(&params, "missing"));
        let params = json!({"wait": "1"})
            .as_object()
            .cloned()
            .unwrap_or_default();
        assert!(flag_true(&params, "wait"));
        let params = json!({"wait": " true "})
            .as_object()
            .cloned()
            .unwrap_or_default();
        assert!(!flag_true(&params, "wait"));
    }

    #[test]
    fn parses_int_fields_with_python_falsey_defaults() {
        let params = json!({"x": 5, "y": null, "amount": "0"})
            .as_object()
            .cloned()
            .unwrap_or_default();
        assert_eq!(int_field(&params, "x", 99), Ok(5));
        assert_eq!(int_field(&params, "y", 99), Ok(0));
        assert_eq!(int_field(&params, "missing", 99), Ok(99));
        assert_eq!(int_field(&params, "amount", -3), Ok(0));
        let params = json!({"x": true, "y": "5.5"})
            .as_object()
            .cloned()
            .unwrap_or_default();
        assert_eq!(int_field(&params, "x", 99), Ok(1));
        assert!(int_field(&params, "y", 99).is_err());
    }

    #[test]
    fn normalizes_urls() {
        assert_eq!(normalize_url("example.com"), "https://example.com");
        assert_eq!(normalize_url("http://example.com"), "http://example.com");
        assert_eq!(
            normalize_url(" https://example.com "),
            "https://example.com"
        );
    }

    #[test]
    fn stringifies_null_params_like_python() {
        let params = json!({"command": null, "window": null})
            .as_object()
            .cloned()
            .expect("object");
        assert_eq!(param_str(&params, "command", ""), "None");
        assert_eq!(param_str(&params, "missing", "fallback"), "fallback");
        assert_eq!(window_param(&params, "window"), "");
        let params = json!({"window": "Notepad"})
            .as_object()
            .cloned()
            .expect("object");
        assert_eq!(window_param(&params, "window"), "Notepad");
    }
}
