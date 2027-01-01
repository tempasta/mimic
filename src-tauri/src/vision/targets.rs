//! Window and monitor targeting. Implemented by the vision track.

use windows::Win32::Foundation::HWND;

use crate::models::ipc::{TargetOption, WindowInfo};

pub fn is_monitor_target(_target: &str) -> bool {
    false
}

pub fn check_target_ready(_target: &str) -> Option<String> {
    None
}

pub fn resolve_window_handle(_target: &str) -> Option<HWND> {
    None
}

pub fn get_window_origin(_target: &str) -> Option<[i32; 2]> {
    None
}

pub fn get_window_client_size(_target: &str) -> Option<[u32; 2]> {
    None
}

pub fn list_windows() -> Vec<String> {
    Vec::new()
}

pub fn list_windows_detailed() -> Vec<WindowInfo> {
    Vec::new()
}

pub fn list_targets() -> Vec<TargetOption> {
    Vec::new()
}

pub fn monitor_rect(_target: &str) -> Option<[i32; 4]> {
    None
}

pub fn full_virtual_rect() -> [i32; 4] {
    [0, 0, 1, 1]
}
