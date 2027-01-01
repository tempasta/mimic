//! Background window message input. Implemented by the runner track.
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_VSC, MapVirtualKeyW};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetClassNameW, GetCursorPos, IsWindowVisible, PostMessageW, SendMessageW,
    SetCursorPos, WA_ACTIVE, WM_ACTIVATE, WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCHITTEST,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETFOCUS,
};
use windows::core::BOOL;

use super::keys::resolve_vk;

pub const MK_LBUTTON: usize = 0x0001;
pub const MK_RBUTTON: usize = 0x0002;
pub const MK_MBUTTON: usize = 0x0010;

static SAVED_CURSOR: OnceLock<Mutex<Option<(i32, i32)>>> = OnceLock::new();

fn saved_cursor() -> &'static Mutex<Option<(i32, i32)>> {
    SAVED_CURSOR.get_or_init(|| Mutex::new(None))
}

fn get_cursor_pos() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    // PORT NOTE: Best-effort cursor lookup; failures are ignored like Python.
    if unsafe { GetCursorPos(&mut point) }.is_ok() {
        Some((point.x, point.y))
    } else {
        None
    }
}

fn set_cursor_pos(x: i32, y: i32) {
    // PORT NOTE: Best-effort cursor restore; failures are ignored.
    let _ = unsafe { SetCursorPos(x, y) };
}

pub(crate) fn pack_signed_lparam(x: i32, y: i32) -> LPARAM {
    let packed = (((y as u32) & 0xFFFF) << 16) | ((x as u32) & 0xFFFF);
    LPARAM(packed as isize)
}

pub(crate) fn make_lparam(low: u16, high: u16) -> LPARAM {
    LPARAM((((high as u32) << 16) | low as u32) as isize)
}

pub(crate) fn button_msgs(button: &str) -> (u32, u32, usize) {
    match button.trim().to_lowercase().as_str() {
        "right" => (WM_RBUTTONDOWN, WM_RBUTTONUP, MK_RBUTTON),
        "middle" => (WM_MBUTTONDOWN, WM_MBUTTONUP, MK_MBUTTON),
        _ => (WM_LBUTTONDOWN, WM_LBUTTONUP, MK_LBUTTON),
    }
}

pub(crate) fn send_or_post(target: HWND, msg: u32, wparam: usize, lparam: LPARAM, sync: bool) {
    // PORT NOTE: Synchronous SendMessage and asynchronous PostMessage differ
    // only in whether the target is given a chance to run before returning.
    if sync {
        unsafe {
            let _ = SendMessageW(target, msg, Some(WPARAM(wparam)), Some(lparam));
        }
    } else {
        let _ = unsafe { PostMessageW(Some(target), msg, WPARAM(wparam), lparam) };
    }
}

pub(crate) fn spoof_activate(hwnd: HWND) {
    if hwnd.is_invalid() {
        return;
    }
    send_or_post(hwnd, WM_ACTIVATE, WA_ACTIVE as usize, LPARAM(0), true);
    send_or_post(hwnd, WM_SETFOCUS, 0, LPARAM(0), true);
}

// PORT NOTE: EnumChildWindows requires a C callback; lparam carries the
// vector pointer for the duration of the call.
unsafe extern "system" fn enum_child_collect(child: HWND, lparam: LPARAM) -> BOOL {
    if !unsafe { IsWindowVisible(child) }.as_bool() {
        return BOOL(1);
    }
    let mut class_buf = [0u16; 256];
    let len = unsafe { GetClassNameW(child, &mut class_buf) };
    let class_name = if len > 0 {
        String::from_utf16_lossy(&class_buf[..len as usize])
    } else {
        String::new()
    };
    let target = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    if class_name.contains("Unity")
        || class_name.contains("Chrome")
        || class_name.contains("Render")
    {
        target.insert(0, child);
    } else {
        target.push(child);
    }
    BOOL(1)
}

pub(crate) fn resolve_target_hwnd(hwnd: HWND, use_child: bool) -> HWND {
    if hwnd.is_invalid() || !use_child {
        return hwnd;
    }
    let mut children: Vec<HWND> = Vec::new();
    let data = &mut children as *mut Vec<HWND> as isize;
    unsafe {
        let _ = EnumChildWindows(Some(hwnd), Some(enum_child_collect), LPARAM(data));
    }
    children.first().copied().unwrap_or(hwnd)
}

pub(crate) fn to_client_xy(hwnd: HWND, x: i32, y: i32) -> (i32, i32) {
    let mut point = POINT { x, y };
    // PORT NOTE: ScreenToClient returns BOOL; failure leaves the point intact.
    let _ = unsafe { ScreenToClient(hwnd, &mut point) };
    (point.x, point.y)
}

pub(crate) fn client_to_screen(hwnd: HWND, x: i32, y: i32) -> (i32, i32) {
    let mut point = POINT { x, y };
    let _ = unsafe { ClientToScreen(hwnd, &mut point) };
    (point.x, point.y)
}

fn send_spoof_mouse_messages(target: HWND, top_hwnd: HWND, down_msg: u32, x: i32, y: i32) {
    let screen_lparam = pack_signed_lparam(x, y);
    send_or_post(target, WM_NCHITTEST, 0, screen_lparam, true);
    send_or_post(
        target,
        WM_SETCURSOR,
        target.0 as usize,
        make_lparam(1, WM_MOUSEMOVE as u16),
        true,
    );
    send_or_post(
        target,
        WM_SETCURSOR,
        target.0 as usize,
        make_lparam(1, down_msg as u16),
        true,
    );
    send_or_post(
        target,
        WM_MOUSEACTIVATE,
        top_hwnd.0 as usize,
        make_lparam(1, down_msg as u16),
        true,
    );
}

pub fn mouse_move(hwnd: HWND, x: i32, y: i32, sync: bool, spoof_active: bool, use_child: bool) {
    let target = resolve_target_hwnd(hwnd, use_child);
    if spoof_active {
        spoof_activate(target);
    }
    let (cx, cy) = to_client_xy(target, x, y);
    let lparam = pack_signed_lparam(cx, cy);
    let screen_lparam = pack_signed_lparam(x, y);
    if spoof_active {
        send_or_post(target, WM_NCHITTEST, 0, screen_lparam, true);
        send_or_post(
            target,
            WM_SETCURSOR,
            target.0 as usize,
            make_lparam(1, WM_MOUSEMOVE as u16),
            true,
        );
    }
    send_or_post(target, WM_MOUSEMOVE, 0, lparam, sync);
}

pub fn mouse_down(
    hwnd: HWND,
    x: i32,
    y: i32,
    button: &str,
    sync: bool,
    spoof_active: bool,
    use_child: bool,
) {
    let target = resolve_target_hwnd(hwnd, use_child);
    if spoof_active {
        spoof_activate(target);
        if let Ok(mut slot) = saved_cursor().lock() {
            *slot = None;
        }
        if let Some(pos) = get_cursor_pos() {
            if let Ok(mut slot) = saved_cursor().lock() {
                *slot = Some(pos);
            }
            set_cursor_pos(x, y);
            thread::sleep(Duration::from_millis(50));
        }
    }
    let (cx, cy) = to_client_xy(target, x, y);
    let lparam = pack_signed_lparam(cx, cy);
    let (down_msg, _, mk_flag) = button_msgs(button);
    if spoof_active {
        send_spoof_mouse_messages(target, hwnd, down_msg, x, y);
    }
    send_or_post(target, down_msg, mk_flag, lparam, sync);
}

pub fn mouse_up(
    hwnd: HWND,
    x: i32,
    y: i32,
    button: &str,
    sync: bool,
    spoof_active: bool,
    use_child: bool,
) {
    let target = resolve_target_hwnd(hwnd, use_child);
    let (cx, cy) = to_client_xy(target, x, y);
    let lparam = pack_signed_lparam(cx, cy);
    let (_, up_msg, _) = button_msgs(button);
    send_or_post(target, up_msg, 0, lparam, sync);
    if spoof_active {
        let restore = saved_cursor().lock().ok().and_then(|mut slot| slot.take());
        if let Some((px, py)) = restore {
            set_cursor_pos(px, py);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn mouse_click(
    hwnd: HWND,
    x: i32,
    y: i32,
    button: &str,
    clicks: i32,
    interval: f64,
    sync: bool,
    spoof_active: bool,
    use_child: bool,
) {
    let target = resolve_target_hwnd(hwnd, use_child);
    if spoof_active {
        spoof_activate(target);
    }
    let (cx, cy) = to_client_xy(target, x, y);
    let lparam = pack_signed_lparam(cx, cy);
    let (down_msg, up_msg, mk_flag) = button_msgs(button);
    let saved = if spoof_active {
        let pos = get_cursor_pos();
        if pos.is_some() {
            set_cursor_pos(x, y);
            thread::sleep(Duration::from_millis(50));
        }
        pos
    } else {
        None
    };
    let count = clicks.max(1);
    for index in 0..count {
        if spoof_active {
            send_or_post(target, WM_NCHITTEST, 0, pack_signed_lparam(x, y), true);
            send_or_post(
                target,
                WM_SETCURSOR,
                target.0 as usize,
                make_lparam(1, WM_MOUSEMOVE as u16),
                true,
            );
        }
        send_or_post(target, WM_MOUSEMOVE, 0, lparam, sync);
        if spoof_active {
            send_or_post(
                target,
                WM_SETCURSOR,
                target.0 as usize,
                make_lparam(1, down_msg as u16),
                true,
            );
            send_or_post(
                target,
                WM_MOUSEACTIVATE,
                hwnd.0 as usize,
                make_lparam(1, down_msg as u16),
                true,
            );
        }
        send_or_post(target, down_msg, mk_flag, lparam, sync);
        thread::sleep(Duration::from_millis(45));
        send_or_post(target, up_msg, 0, lparam, sync);
        if index < count - 1 && interval > 0.0 {
            thread::sleep(Duration::from_secs_f64(interval));
        }
    }
    if let Some((px, py)) = saved {
        set_cursor_pos(px, py);
    }
}

pub fn key_press(hwnd: HWND, key: &str, sync: bool, spoof_active: bool, use_child: bool) {
    let target = resolve_target_hwnd(hwnd, use_child);
    if spoof_active {
        spoof_activate(target);
    }
    if let Some(vk) = resolve_vk(key) {
        let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as usize;
        let lparam_down = LPARAM((1 | (scan << 16)) as isize);
        let lparam_up = LPARAM((1 | (scan << 16) | (1 << 30) | (1 << 31)) as isize);
        send_or_post(target, WM_KEYDOWN, vk as usize, lparam_down, sync);
        thread::sleep(Duration::from_millis(45));
        send_or_post(target, WM_KEYUP, vk as usize, lparam_up, sync);
    } else if let Some(first) = key.chars().next() {
        send_or_post(target, WM_CHAR, first as usize, LPARAM(1), sync);
    }
}

pub fn key_write(
    hwnd: HWND,
    text: &str,
    interval: f64,
    sync: bool,
    spoof_active: bool,
    use_child: bool,
) {
    let target = resolve_target_hwnd(hwnd, use_child);
    if spoof_active {
        spoof_activate(target);
    }
    for ch in text.chars() {
        if ch == '\n' {
            key_press(target, "enter", sync, false, false);
        } else {
            send_or_post(target, WM_CHAR, ch as usize, LPARAM(1), sync);
        }
        if interval > 0.0 {
            thread::sleep(Duration::from_secs_f64(interval));
        }
    }
}
