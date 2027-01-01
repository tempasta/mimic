use serde_json::{Map, Value};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

use crate::models::action::Action;

pub mod background;
pub mod hardware;
pub mod keys;
pub mod shift_window;

fn param_str(params: &Map<String, Value>, key: &str, default: &str) -> String {
    match params.get(key) {
        Some(Value::String(value)) => value.clone(),
        Some(Value::Null) | None => default.to_string(),
        Some(Value::Bool(true)) => "True".to_string(),
        Some(Value::Bool(false)) => "False".to_string(),
        Some(value) => value.to_string(),
    }
}

fn param_i32(params: &Map<String, Value>, key: &str, default: i32) -> i32 {
    match params.get(key) {
        Some(Value::Number(number)) => number
            .as_i64()
            .map(|value| value as i32)
            .or_else(|| number.as_f64().map(|value| value as i32))
            .unwrap_or(default),
        Some(Value::String(text)) => text
            .trim()
            .parse::<i64>()
            .map(|v| v as i32)
            .unwrap_or(default),
        _ => default,
    }
}

fn param_f64(params: &Map<String, Value>, key: &str, default: f64) -> f64 {
    match params.get(key) {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(default),
        Some(Value::String(text)) => text.trim().parse::<f64>().unwrap_or(default),
        _ => default,
    }
}

fn hardware_action(action: &Action, x: i32, y: i32) -> Result<(), String> {
    let p = &action.params;
    match action.action_type.as_str() {
        "mouse_move" => hardware::mouse_move(x, y),
        "mouse_click" => hardware::mouse_click(
            x,
            y,
            &param_str(p, "button", "left"),
            param_i32(p, "clicks", 1),
            param_f64(p, "interval", 0.05),
        ),
        "mouse_down" => hardware::mouse_down(x, y, &param_str(p, "button", "left")),
        "mouse_up" => hardware::mouse_up(x, y, &param_str(p, "button", "left")),
        "key_press" => hardware::key_press(&param_str(p, "key", "enter")),
        "key_write" => {
            hardware::key_write(&param_str(p, "text", ""), param_f64(p, "interval", 0.02))
        }
        _ => {}
    }
    Ok(())
}

fn background_action(
    action: &Action,
    x: i32,
    y: i32,
    hwnd: windows::Win32::Foundation::HWND,
    method: &str,
) {
    let p = &action.params;
    let sync = method == "sendmessage_activate";
    let spoof_active = method == "sendmessage_activate";
    let use_child = method == "sendmessage_activate" || method == "postmessage_child";
    match action.action_type.as_str() {
        "mouse_move" => background::mouse_move(hwnd, x, y, sync, spoof_active, use_child),
        "mouse_click" => background::mouse_click(
            hwnd,
            x,
            y,
            &param_str(p, "button", "left"),
            param_i32(p, "clicks", 1),
            param_f64(p, "interval", 0.05),
            sync,
            spoof_active,
            use_child,
        ),
        "mouse_down" => background::mouse_down(
            hwnd,
            x,
            y,
            &param_str(p, "button", "left"),
            sync,
            spoof_active,
            use_child,
        ),
        "mouse_up" => background::mouse_up(
            hwnd,
            x,
            y,
            &param_str(p, "button", "left"),
            sync,
            spoof_active,
            use_child,
        ),
        "key_press" => background::key_press(
            hwnd,
            &param_str(p, "key", "enter"),
            sync,
            spoof_active,
            use_child,
        ),
        "key_write" => background::key_write(
            hwnd,
            &param_str(p, "text", ""),
            param_f64(p, "interval", 0.02),
            sync,
            spoof_active,
            use_child,
        ),
        _ => {}
    }
}

fn shift_window_action(
    action: &Action,
    x: i32,
    y: i32,
    hwnd: windows::Win32::Foundation::HWND,
    origin: [i32; 2],
) {
    let p = &action.params;
    let rx = x - origin[0];
    let ry = y - origin[1];
    match action.action_type.as_str() {
        "mouse_move" => shift_window::mouse_move_window(hwnd, rx, ry, true, true),
        "mouse_click" => shift_window::mouse_click_window(
            hwnd,
            rx,
            ry,
            &param_str(p, "button", "left"),
            param_i32(p, "clicks", 1),
            param_f64(p, "interval", 0.05),
            true,
            true,
        ),
        "mouse_down" => shift_window::mouse_down_window(
            hwnd,
            rx,
            ry,
            &param_str(p, "button", "left"),
            true,
            true,
        ),
        "mouse_up" => {
            shift_window::mouse_up_window(hwnd, rx, ry, &param_str(p, "button", "left"), true, true)
        }
        "key_press" => background::key_press(hwnd, &param_str(p, "key", "enter"), true, true, true),
        "key_write" => background::key_write(
            hwnd,
            &param_str(p, "text", ""),
            param_f64(p, "interval", 0.02),
            true,
            true,
            true,
        ),
        _ => {}
    }
}

fn check_pyautogui_failsafe() -> Result<(), String> {
    let Some((cx, cy)) = hardware::cursor_pos() else {
        return Ok(());
    };
    let width = unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows::Win32::UI::WindowsAndMessaging::SM_CXSCREEN,
        )
    };
    let height = unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows::Win32::UI::WindowsAndMessaging::SM_CYSCREEN,
        )
    };
    if width <= 0 || height <= 0 {
        return Ok(());
    }
    let corners = [
        (0, 0),
        (width - 1, 0),
        (0, height - 1),
        (width - 1, height - 1),
    ];
    if corners.contains(&(cx, cy)) {
        return Err("PyAutoGUI failsafe: mouse is at a corner of the screen".to_string());
    }
    Ok(())
}

fn pyautogui_action(action: &Action, x: i32, y: i32) -> Result<(), String> {
    let p = &action.params;
    check_pyautogui_failsafe()?;
    match action.action_type.as_str() {
        "mouse_move" => hardware::move_to_with_duration(x, y, param_f64(p, "duration", 0.1)),
        "mouse_click" => hardware::mouse_click(
            x,
            y,
            &param_str(p, "button", "left"),
            param_i32(p, "clicks", 1),
            param_f64(p, "interval", 0.05),
        ),
        "mouse_down" => hardware::mouse_down(x, y, &param_str(p, "button", "left")),
        "mouse_up" => hardware::mouse_up(x, y, &param_str(p, "button", "left")),
        "key_press" => hardware::key_press(&param_str(p, "key", "enter")),
        "key_write" => {
            hardware::key_write(&param_str(p, "text", ""), param_f64(p, "interval", 0.02))
        }
        _ => {}
    }
    Ok(())
}

/// Dispatch one mouse/keyboard action using the selected input method.
pub fn dispatch_action(
    action: &Action,
    x: i32,
    y: i32,
    target_hwnd: Option<windows::Win32::Foundation::HWND>,
    method: &str,
    focus: bool,
    origin: [i32; 2],
) -> Result<(), String> {
    if method == "shift_window_activate" {
        if let Some(hwnd) = target_hwnd {
            if !hwnd.is_invalid() {
                shift_window_action(action, x, y, hwnd, origin);
                return Ok(());
            }
        }
    }

    if method == "sendinput" {
        if focus {
            hardware::ensure_window_focused(target_hwnd);
        }
        return hardware_action(action, x, y);
    }

    if method == "focus_restore_sendinput" {
        let prev_hwnd = unsafe { GetForegroundWindow() };
        let prev_cursor = hardware::cursor_pos();
        let result = {
            if focus {
                hardware::ensure_window_focused(target_hwnd);
            }
            hardware_action(action, x, y)
        };
        if let Some((px, py)) = prev_cursor {
            hardware::set_cursor_pos(px, py);
        }
        if !prev_hwnd.is_invalid() && target_hwnd != Some(prev_hwnd) {
            let _ = unsafe { SetForegroundWindow(prev_hwnd) };
        }
        return result;
    }

    if matches!(
        method,
        "sendmessage_activate" | "postmessage_child" | "postmessage"
    ) {
        if let Some(hwnd) = target_hwnd {
            if !hwnd.is_invalid() {
                background_action(action, x, y, hwnd, method);
                return Ok(());
            }
        }
    }

    pyautogui_action(action, x, y)
}
