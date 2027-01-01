//! Focus and Activate Window input mode. Implemented by the runner track.
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, WM_MOUSEACTIVATE,
    WM_MOUSEMOVE, WM_NCHITTEST, WM_SETCURSOR,
};

use super::background::{
    button_msgs, client_to_screen, make_lparam, pack_signed_lparam, resolve_target_hwnd,
    send_or_post, spoof_activate,
};
use super::hardware::cursor_pos;

pub fn capture_window_rect(hwnd: HWND) -> Option<[i32; 4]> {
    if hwnd.is_invalid() {
        return None;
    }
    let mut rect = RECT::default();
    // PORT NOTE: GetWindowRect reports failure through Result.
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok() {
        Some([rect.left, rect.top, rect.right, rect.bottom])
    } else {
        None
    }
}

pub fn shift_window_for_client_point(hwnd: HWND, rx: i32, ry: i32) {
    if hwnd.is_invalid() {
        return;
    }
    let (ox, oy) = client_to_screen(hwnd, 0, 0);
    let Some((cx, cy)) = cursor_pos() else {
        return;
    };
    let dx = cx - (ox + rx);
    let dy = cy - (oy + ry);
    if dx == 0 && dy == 0 {
        return;
    }
    let Some([left, top, _, _]) = capture_window_rect(hwnd) else {
        return;
    };
    // PORT NOTE: Move the top-level window so the client point sits under
    // the real cursor without resizing, reordering, or activating it.
    let _ = unsafe {
        SetWindowPos(
            hwnd,
            None,
            left + dx,
            top + dy,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
}

pub fn restore_window_position(hwnd: HWND, rect: [i32; 4]) {
    if hwnd.is_invalid() {
        return;
    }
    let [left, top, right, bottom] = rect;
    // PORT NOTE: Restore both position and size after shift-window input.
    let _ = unsafe {
        SetWindowPos(
            hwnd,
            None,
            left,
            top,
            (right - left).max(0),
            (bottom - top).max(0),
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
}

fn shift_target(hwnd: HWND, rx: i32, ry: i32, use_child: bool) -> (HWND, i32, i32) {
    let target = resolve_target_hwnd(hwnd, use_child);
    spoof_activate(target);
    shift_window_for_client_point(hwnd, rx, ry);
    let (sx, sy) = client_to_screen(target, rx, ry);
    (target, sx, sy)
}

#[allow(clippy::too_many_arguments)]
fn window_click_messages(
    target: HWND,
    hwnd: HWND,
    sx: i32,
    sy: i32,
    rx: i32,
    ry: i32,
    down_msg: u32,
    mk_flag: usize,
    sync: bool,
) {
    send_or_post(target, WM_NCHITTEST, 0, pack_signed_lparam(sx, sy), true);
    send_or_post(
        target,
        WM_SETCURSOR,
        target.0 as usize,
        make_lparam(1, WM_MOUSEMOVE as u16),
        true,
    );
    send_or_post(target, WM_MOUSEMOVE, 0, pack_signed_lparam(rx, ry), sync);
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
    send_or_post(target, down_msg, mk_flag, pack_signed_lparam(rx, ry), sync);
}

pub fn mouse_move_window(hwnd: HWND, rx: i32, ry: i32, sync: bool, use_child: bool) {
    let (target, sx, sy) = shift_target(hwnd, rx, ry, use_child);
    send_or_post(target, WM_NCHITTEST, 0, pack_signed_lparam(sx, sy), true);
    send_or_post(
        target,
        WM_SETCURSOR,
        target.0 as usize,
        make_lparam(1, WM_MOUSEMOVE as u16),
        true,
    );
    send_or_post(target, WM_MOUSEMOVE, 0, pack_signed_lparam(rx, ry), sync);
}

pub fn mouse_down_window(hwnd: HWND, rx: i32, ry: i32, button: &str, sync: bool, use_child: bool) {
    let (target, sx, sy) = shift_target(hwnd, rx, ry, use_child);
    thread::sleep(Duration::from_millis(50));
    let (down_msg, _, mk_flag) = button_msgs(button);
    window_click_messages(target, hwnd, sx, sy, rx, ry, down_msg, mk_flag, sync);
}

pub fn mouse_up_window(hwnd: HWND, rx: i32, ry: i32, button: &str, sync: bool, use_child: bool) {
    let target = resolve_target_hwnd(hwnd, use_child);
    let (_, up_msg, _) = button_msgs(button);
    send_or_post(target, up_msg, 0, pack_signed_lparam(rx, ry), sync);
}

#[allow(clippy::too_many_arguments)]
pub fn mouse_click_window(
    hwnd: HWND,
    rx: i32,
    ry: i32,
    button: &str,
    clicks: i32,
    interval: f64,
    sync: bool,
    use_child: bool,
) {
    let (target, sx, sy) = shift_target(hwnd, rx, ry, use_child);
    let (down_msg, up_msg, mk_flag) = button_msgs(button);
    let lparam = pack_signed_lparam(rx, ry);
    thread::sleep(Duration::from_millis(60));
    let count = clicks.max(1);
    for index in 0..count {
        window_click_messages(target, hwnd, sx, sy, rx, ry, down_msg, mk_flag, sync);
        thread::sleep(Duration::from_millis(45));
        send_or_post(target, up_msg, 0, lparam, sync);
        if index < count - 1 && interval > 0.0 {
            thread::sleep(Duration::from_secs_f64(interval));
        }
    }
}
