//! SendInput hardware input. Implemented by the runner track.
use std::mem::size_of;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC,
    MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEINPUT, MapVirtualKeyW,
    SendInput, VIRTUAL_KEY, VK_MENU,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetSystemMetrics, IsIconic, SM_CXSCREEN, SM_CXVIRTUALSCREEN,
    SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_RESTORE,
    SetCursorPos, SetForegroundWindow, ShowWindow,
};

use super::keys::{is_extended_vk, resolve_vk};

pub fn send_input(input: INPUT) {
    let size = size_of::<INPUT>() as i32;
    // PORT NOTE: SendInput requires the exact INPUT struct layout from the
    // windows crate; one input per call matches the Python dispatcher.
    let _ = unsafe { SendInput(&[input], size) };
}

fn mouse_input(dx: i32, dy: i32, mouse_data: u32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: mouse_data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn keyboard_input(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn to_abs_coords(x: i32, y: i32) -> (i32, i32) {
    let mut v_left = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let mut v_top = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let mut v_width = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
    let mut v_height = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
    if v_width <= 0 || v_height <= 0 {
        v_left = 0;
        v_top = 0;
        v_width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        v_height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    }
    let width = (v_width - 1).max(1) as i64;
    let height = (v_height - 1).max(1) as i64;
    let abs_x = (((x - v_left) as i64 * 65535) / width) as i32;
    let abs_y = (((y - v_top) as i64 * 65535) / height) as i32;
    (abs_x.clamp(0, 65535), abs_y.clamp(0, 65535))
}

pub fn mouse_move(x: i32, y: i32) {
    let (ax, ay) = to_abs_coords(x, y);
    send_input(mouse_input(
        ax,
        ay,
        0,
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
    ));
}

fn button_down_flag(button: &str) -> MOUSE_EVENT_FLAGS {
    match button.trim().to_lowercase().as_str() {
        "right" => MOUSEEVENTF_RIGHTDOWN,
        "middle" => MOUSEEVENTF_MIDDLEDOWN,
        _ => MOUSEEVENTF_LEFTDOWN,
    }
}

fn button_up_flag(button: &str) -> MOUSE_EVENT_FLAGS {
    match button.trim().to_lowercase().as_str() {
        "right" => MOUSEEVENTF_RIGHTUP,
        "middle" => MOUSEEVENTF_MIDDLEUP,
        _ => MOUSEEVENTF_LEFTUP,
    }
}

pub fn mouse_down(x: i32, y: i32, button: &str) {
    mouse_move(x, y);
    thread::sleep(Duration::from_millis(15));
    let (ax, ay) = to_abs_coords(x, y);
    send_input(mouse_input(
        ax,
        ay,
        0,
        button_down_flag(button) | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
    ));
}

pub fn mouse_up(x: i32, y: i32, button: &str) {
    let (ax, ay) = to_abs_coords(x, y);
    send_input(mouse_input(
        ax,
        ay,
        0,
        button_up_flag(button) | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
    ));
}

pub fn mouse_click(x: i32, y: i32, button: &str, clicks: i32, interval: f64) {
    let count = clicks.max(1);
    for index in 0..count {
        mouse_down(x, y, button);
        thread::sleep(Duration::from_millis(45));
        mouse_up(x, y, button);
        if index < count - 1 && interval > 0.0 {
            thread::sleep(Duration::from_secs_f64(interval));
        }
    }
}

pub fn scroll(amount: i32) {
    let delta = amount.saturating_mul(120) as u32;
    send_input(mouse_input(0, 0, delta, MOUSEEVENTF_WHEEL));
}

pub fn cursor_pos() -> Option<(i32, i32)> {
    let mut point = windows::Win32::Foundation::POINT::default();
    // PORT NOTE: GetCursorPos fills a POINT and reports failure through Result.
    if unsafe { GetCursorPos(&mut point) }.is_ok() {
        Some((point.x, point.y))
    } else {
        None
    }
}

pub fn set_cursor_pos(x: i32, y: i32) {
    // PORT NOTE: Cursor restoration is best effort, matching the Python path.
    let _ = unsafe { SetCursorPos(x, y) };
}

pub fn ensure_window_focused(hwnd: Option<HWND>) {
    let Some(hwnd) = hwnd else {
        return;
    };
    if hwnd.is_invalid() {
        return;
    }
    // PORT NOTE: SetForegroundWindow needs a foreground lock workaround on
    // Windows; tapping ALT mirrors the Python implementation.
    if unsafe { GetForegroundWindow() } != hwnd {
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            windows::Win32::UI::Input::KeyboardAndMouse::keybd_event(
                VK_MENU.0 as u8,
                0,
                KEYBD_EVENT_FLAGS(0),
                0,
            );
            windows::Win32::UI::Input::KeyboardAndMouse::keybd_event(
                VK_MENU.0 as u8,
                0,
                KEYEVENTF_KEYUP,
                0,
            );
            let _ = SetForegroundWindow(hwnd);
        }
        thread::sleep(Duration::from_millis(60));
    }
}

pub fn key_press(key: &str) {
    if let Some(vk) = resolve_vk(key) {
        let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
        let extended = if is_extended_vk(vk) {
            KEYEVENTF_EXTENDEDKEY
        } else {
            KEYBD_EVENT_FLAGS(0)
        };
        send_input(keyboard_input(vk, scan, KEYEVENTF_SCANCODE | extended));
        thread::sleep(Duration::from_millis(45));
        send_input(keyboard_input(
            vk,
            scan,
            KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP | extended,
        ));
    } else if let Some(first) = key.chars().next() {
        key_write(&first.to_string(), 0.02);
    }
}

pub fn key_write(text: &str, interval: f64) {
    for ch in text.chars() {
        if ch == '\n' {
            key_press("enter");
        } else {
            let mut buffer = [0u16; 2];
            for unit in ch.encode_utf16(&mut buffer) {
                send_input(keyboard_input(0, *unit, KEYEVENTF_UNICODE));
                thread::sleep(Duration::from_millis(20));
                send_input(keyboard_input(
                    0,
                    *unit,
                    KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                ));
            }
        }
        if interval > 0.0 {
            thread::sleep(Duration::from_secs_f64(interval));
        }
    }
}

pub fn move_to_with_duration(x: i32, y: i32, duration: f64) {
    if duration <= 0.0 {
        mouse_move(x, y);
        return;
    }
    let Some((start_x, start_y)) = cursor_pos() else {
        mouse_move(x, y);
        return;
    };
    let steps = ((duration * 60.0).ceil() as u32).max(1);
    let step_delay = Duration::from_secs_f64(duration / steps as f64);
    for step in 1..=steps {
        let ratio = step as f64 / steps as f64;
        let nx = start_x + ((x - start_x) as f64 * ratio) as i32;
        let ny = start_y + ((y - start_y) as f64 * ratio) as i32;
        mouse_move(nx, ny);
        if step < steps {
            thread::sleep(step_delay);
        }
    }
}
