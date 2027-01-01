//! Window and monitor targeting.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetClientRect, GetSystemMetrics, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
    MONITORINFOF_PRIMARY, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
    WindowFromPoint,
};
use windows::core::{BOOL, PCWSTR, PWSTR};

use crate::models::constants::{DEFAULT_MONITOR_TARGET, FULL_MONITOR_TARGET};
use crate::models::ipc::{TargetOption, WindowInfo};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorRect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub primary: bool,
}

pub fn is_monitor_target(target: &str) -> bool {
    let name = target.trim();
    name == FULL_MONITOR_TARGET
        || name == DEFAULT_MONITOR_TARGET
        || parse_monitor_index(name).is_some()
}

pub fn is_window_target(target: &str) -> bool {
    let name = target.trim();
    !name.is_empty() && !is_monitor_target(name)
}

fn parse_monitor_index(name: &str) -> Option<u32> {
    let rest = name.strip_prefix("Monitor ")?;
    if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    rest.parse::<u32>().ok()
}

pub fn check_target_ready(target: &str) -> Option<String> {
    let name = target.trim();
    if is_window_target(name) && resolve_window_handle(name).is_none() {
        return Some(format!("Target window '{name}' is not open."));
    }
    None
}

pub fn resolve_window_handle(target: &str) -> Option<HWND> {
    let name = target.trim();
    if name.is_empty() || name == FULL_MONITOR_TARGET {
        return None;
    }
    if let Some(process) = name.strip_prefix("proc:") {
        return find_hwnd_by_process(process.trim());
    }
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    if let Ok(hwnd) = unsafe { FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) } {
        if !hwnd.0.is_null() && !is_own_window(hwnd) {
            return Some(hwnd);
        }
    }
    // PORT NOTE: FindWindowW misses some titled windows (e.g. owned dialogs),
    // so mirror Python's visible-window enumeration fallback.
    let mut state = TitleSearch {
        title: name.to_string(),
        found: None,
    };
    let _ = unsafe {
        EnumWindows(
            Some(enum_title_match),
            LPARAM((&mut state as *mut TitleSearch) as isize),
        )
    };
    state.found
}

struct TitleSearch {
    title: String,
    found: Option<HWND>,
}

unsafe extern "system" fn enum_title_match(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = unsafe { &mut *(lparam.0 as *mut TitleSearch) };
    if state.found.is_some() {
        return BOOL(0);
    }
    if unsafe { IsWindowVisible(hwnd).as_bool() }
        && !is_own_window(hwnd)
        && window_title(hwnd) == state.title
    {
        state.found = Some(hwnd);
        return BOOL(0);
    }
    BOOL(1)
}

fn find_hwnd_by_process(name: &str) -> Option<HWND> {
    if name.is_empty() {
        return None;
    }
    let target = name.to_lowercase();
    let mut state = ProcessSearch {
        target,
        found: None,
    };
    let _ = unsafe {
        EnumWindows(
            Some(enum_process_match),
            LPARAM((&mut state as *mut ProcessSearch) as isize),
        )
    };
    state.found
}

struct ProcessSearch {
    target: String,
    found: Option<HWND>,
}

unsafe extern "system" fn enum_process_match(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = unsafe { &mut *(lparam.0 as *mut ProcessSearch) };
    if state.found.is_some() {
        return BOOL(0);
    }
    let visible = unsafe { IsWindowVisible(hwnd).as_bool() };
    if visible && is_listable_window(hwnd) {
        let process = window_process_name(hwnd).to_lowercase();
        if process == state.target {
            state.found = Some(hwnd);
            return BOOL(0);
        }
    }
    BOOL(1)
}

pub fn get_window_origin(target: &str) -> Option<[i32; 2]> {
    let name = target.trim();
    if is_window_target(name) {
        let hwnd = resolve_window_handle(name)?;
        let (x, y, _w, _h) = client_geometry(hwnd)?;
        return Some([x, y]);
    }
    if is_monitor_target(name) && name != FULL_MONITOR_TARGET {
        let rect = monitor_rect(name)?;
        return Some([rect[0], rect[1]]);
    }
    None
}

pub fn get_window_client_size(target: &str) -> Option<[u32; 2]> {
    let name = target.trim();
    if !is_window_target(name) {
        return None;
    }
    let hwnd = resolve_window_handle(name)?;
    let (_x, _y, width, height) = client_geometry(hwnd)?;
    Some([width, height])
}

/// Resize a window target so its client area matches the requested size.
///
/// PORT NOTE: Win32 `SetWindowPos` sizes the outer window, so the frame and
/// border extents are measured first and added to the requested client size.
/// The window is not moved, activated or raised.
pub fn resize_window_client_size(target: &str, width: u32, height: u32) -> Result<(), String> {
    let name = target.trim();
    if !is_window_target(name) {
        return Err("Target is not a window.".to_string());
    }
    if width == 0 || height == 0 {
        return Err("Target window size must be positive.".to_string());
    }
    let Some(hwnd) = resolve_window_handle(name) else {
        return Err(format!("Target window '{name}' is not open."));
    };
    if unsafe { IsIconic(hwnd).as_bool() } {
        return Err(format!("Target window '{name}' is minimized."));
    }
    let mut window_rect = RECT::default();
    let mut client_rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut window_rect) }.map_err(|error| error.to_string())?;
    unsafe { GetClientRect(hwnd, &mut client_rect) }.map_err(|error| error.to_string())?;
    let frame_width =
        (window_rect.right - window_rect.left) - (client_rect.right - client_rect.left);
    let frame_height =
        (window_rect.bottom - window_rect.top) - (client_rect.bottom - client_rect.top);
    let outer_width = (width as i32).saturating_add(frame_width).max(1);
    let outer_height = (height as i32).saturating_add(frame_height).max(1);
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            outer_width,
            outer_height,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
    .map_err(|error| error.to_string())?;
    match get_window_client_size(name) {
        Some([actual_w, actual_h])
            if (actual_w as i32 - width as i32).abs() <= 1
                && (actual_h as i32 - height as i32).abs() <= 1 =>
        {
            Ok(())
        }
        Some([actual_w, actual_h]) => Err(format!(
            "Window resized to {actual_w}x{actual_h} instead of {width}x{height} (window size may be constrained)."
        )),
        None => Err(format!(
            "Could not verify the size of target window '{name}'."
        )),
    }
}

pub fn client_geometry(hwnd: HWND) -> Option<(i32, i32, u32, u32)> {
    if hwnd.0.is_null() {
        return None;
    }
    let mut point = POINT { x: 0, y: 0 };
    let mut rect = RECT::default();
    let ok_point = unsafe { ClientToScreen(hwnd, &mut point).as_bool() };
    let ok_rect = unsafe { GetClientRect(hwnd, &mut rect).is_ok() };
    if !ok_point || !ok_rect {
        return None;
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return None;
    }
    Some((point.x, point.y, width as u32, height as u32))
}

pub fn window_rect(hwnd: HWND) -> Option<[i32; 4]> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect).ok()? };
    Some([
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    ])
}

pub fn window_title(hwnd: HWND) -> String {
    if hwnd.0.is_null() {
        return String::new();
    }
    let length = unsafe { GetWindowTextLengthW(hwnd) };
    if length <= 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; (length as usize) + 1];
    let written = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    if written <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..written as usize])
        .trim()
        .to_string()
}

pub fn window_pid(hwnd: HWND) -> Option<u32> {
    if hwnd.0.is_null() {
        return None;
    }
    let mut pid = 0u32;
    let thread = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if thread == 0 || pid == 0 {
        return None;
    }
    Some(pid)
}

pub fn is_own_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    window_pid(hwnd).is_some_and(|pid| pid == unsafe { GetCurrentProcessId() })
}

/// True when a window has a known, third-party owner.
///
/// PORT NOTE: Python `filter_own_windows` drops windows whose owning pid is
/// unknown, so list and process lookups use this stricter filter than the
/// explicit-title self check above.
fn is_listable_window(hwnd: HWND) -> bool {
    window_pid(hwnd).is_some_and(|pid| pid != unsafe { GetCurrentProcessId() })
}

pub fn window_process_name(hwnd: HWND) -> String {
    let Some(pid) = window_pid(hwnd) else {
        return String::new();
    };
    let handle = match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(handle) => handle,
        Err(_) => return String::new(),
    };
    let mut buffer = vec![0u16; 32768];
    let mut length = buffer.len() as u32;
    let result = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    };
    let _ = unsafe { CloseHandle(handle) };
    if result.is_err() || length == 0 {
        return String::new();
    }
    let path = OsString::from_wide(&buffer[..length as usize]);
    Path::new(&path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_string()
}

fn visible_non_own_windows() -> Vec<HWND> {
    let mut handles: Vec<HWND> = Vec::new();
    let _ = unsafe {
        EnumWindows(
            Some(enum_visible_window),
            LPARAM((&mut handles as *mut Vec<HWND>) as isize),
        )
    };
    handles
}

unsafe extern "system" fn enum_visible_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let handles = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    if unsafe { IsWindowVisible(hwnd).as_bool() } && is_listable_window(hwnd) {
        handles.push(hwnd);
    }
    BOOL(1)
}

pub fn window_at_point(x: i32, y: i32) -> Option<HWND> {
    let hwnd = unsafe { WindowFromPoint(POINT { x, y }) };
    if hwnd.0.is_null() || is_own_window(hwnd) {
        return None;
    }
    Some(hwnd)
}

pub fn list_windows() -> Vec<String> {
    let mut titles: Vec<String> = Vec::new();
    for hwnd in visible_non_own_windows() {
        let title = window_title(hwnd);
        if !title.is_empty() && !titles.contains(&title) {
            titles.push(title);
        }
    }
    let mut entries = vec![FULL_MONITOR_TARGET.to_string()];
    entries.extend(
        monitor_stable_names()
            .into_iter()
            .map(|name| monitor_display_label(&name)),
    );
    entries.extend(titles);
    entries
}

pub fn list_windows_detailed() -> Vec<WindowInfo> {
    let mut out = Vec::new();
    for hwnd in visible_non_own_windows() {
        let title = window_title(hwnd);
        if title.is_empty() {
            continue;
        }
        out.push(WindowInfo {
            title,
            process: window_process_name(hwnd),
        });
    }
    out
}

pub fn list_targets() -> Vec<TargetOption> {
    let mut options = Vec::new();
    options.push(TargetOption {
        value: FULL_MONITOR_TARGET.to_string(),
        label: FULL_MONITOR_TARGET.to_string(),
        kind: "monitor".to_string(),
    });
    for stable in monitor_stable_names() {
        let label = monitor_display_label(&stable);
        options.push(TargetOption {
            value: stable,
            label,
            kind: "monitor".to_string(),
        });
    }
    let mut seen: Vec<String> = Vec::new();
    for info in list_windows_detailed() {
        if seen.contains(&info.title) {
            continue;
        }
        seen.push(info.title.clone());
        options.push(TargetOption {
            value: info.title.clone(),
            label: info.title,
            kind: "window".to_string(),
        });
    }
    options
}

pub fn monitor_rects() -> Vec<MonitorRect> {
    let mut rects: Vec<MonitorRect> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_monitor),
            LPARAM((&mut rects as *mut Vec<MonitorRect>) as isize),
        );
    }
    if rects.is_empty() {
        let width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        if width > 0 && height > 0 {
            rects.push(MonitorRect {
                left: 0,
                top: 0,
                width,
                height,
                primary: true,
            });
        }
    }
    rects
}

unsafe extern "system" fn enum_monitor(
    hmonitor: HMONITOR,
    _hdc: HDC,
    rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let out = unsafe { &mut *(lparam.0 as *mut Vec<MonitorRect>) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let bounds = if unsafe { GetMonitorInfoW(hmonitor, &mut info).as_bool() } {
        Some((info.rcMonitor, (info.dwFlags & MONITORINFOF_PRIMARY) != 0))
    } else if !rect.is_null() {
        Some((unsafe { *rect }, false))
    } else {
        None
    };
    if let Some((bounds, primary)) = bounds {
        out.push(MonitorRect {
            left: bounds.left,
            top: bounds.top,
            width: bounds.right - bounds.left,
            height: bounds.bottom - bounds.top,
            primary,
        });
    }
    BOOL(1)
}

pub fn monitor_names_from_rects(rects: &[MonitorRect]) -> Vec<String> {
    if rects.is_empty() {
        return Vec::new();
    }
    let mut primary: Vec<&MonitorRect> = rects.iter().filter(|rect| rect.primary).collect();
    let mut others: Vec<&MonitorRect> = rects.iter().filter(|rect| !rect.primary).collect();
    others.sort_by_key(|rect| (rect.left, rect.top));
    if primary.is_empty() && !others.is_empty() {
        primary.push(others.remove(0));
    }
    let mut names = vec![DEFAULT_MONITOR_TARGET.to_string()];
    for index in 0..others.len() {
        names.push(format!("Monitor {}", index + 2));
    }
    names
}

pub fn monitor_stable_names() -> Vec<String> {
    monitor_names_from_rects(&monitor_rects())
}

pub fn monitor_rect(target: &str) -> Option<[i32; 4]> {
    let name = target.trim();
    if name.is_empty() || name == FULL_MONITOR_TARGET {
        return None;
    }
    let rects = monitor_rects();
    let mut primary: Vec<MonitorRect> = rects.iter().copied().filter(|rect| rect.primary).collect();
    let mut others: Vec<MonitorRect> = rects.iter().copied().filter(|rect| !rect.primary).collect();
    others.sort_by_key(|rect| (rect.left, rect.top));
    if primary.is_empty() && !others.is_empty() {
        primary.push(others.remove(0));
    }
    let to_rect = |rect: MonitorRect| [rect.left, rect.top, rect.width, rect.height];
    if name == DEFAULT_MONITOR_TARGET || name == "Monitor 1" {
        return primary.first().copied().map(to_rect);
    }
    let index = parse_monitor_index(name)?;
    if index >= 2 {
        let slot = (index - 2) as usize;
        if slot < others.len() {
            return Some(to_rect(others[slot]));
        }
    }
    None
}

pub fn monitor_label_for_rect(stable: &str, rect: Option<[i32; 4]>) -> String {
    match rect {
        Some([_x, _y, width, height]) if width > 0 && height > 0 => {
            format!("{stable} ({width}x{height})")
        }
        _ => stable.to_string(),
    }
}

pub fn monitor_display_label(stable: &str) -> String {
    monitor_label_for_rect(stable, monitor_rect(stable))
}

pub fn monitor_stable_from_display(display: &str) -> String {
    let text = display.trim();
    if let Some(rest) = text.strip_prefix(DEFAULT_MONITOR_TARGET) {
        if rest.trim_start().starts_with('(') {
            return DEFAULT_MONITOR_TARGET.to_string();
        }
    }
    if let Some(rest) = text.strip_prefix("Monitor ") {
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            let suffix = &rest[digits.len()..];
            if suffix.trim_start().starts_with('(') {
                return format!("Monitor {digits}");
            }
        }
    }
    text.to_string()
}

pub fn monitor_display_from_stable(stable: &str) -> Option<String> {
    let name = stable.trim();
    if is_monitor_target(name) && name != FULL_MONITOR_TARGET {
        return Some(monitor_display_label(name));
    }
    None
}

pub fn full_virtual_rect() -> [i32; 4] {
    let left = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let top = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let width = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
    let height = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
    if width <= 0 || height <= 0 {
        return [0, 0, 1, 1];
    }
    [left, top, width, height]
}

/// Client area size (width, height) for the window owning `target`.
pub fn window_client_size_for(target: &str) -> Option<[u32; 2]> {
    get_window_client_size(target)
}

pub fn is_window_usable(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let valid = unsafe { IsWindow(Some(hwnd)).as_bool() };
    let visible = unsafe { IsWindowVisible(hwnd).as_bool() };
    let iconic = unsafe { IsIconic(hwnd).as_bool() };
    valid && visible && !iconic
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(left: i32, top: i32, width: i32, height: i32, primary: bool) -> MonitorRect {
        MonitorRect {
            left,
            top,
            width,
            height,
            primary,
        }
    }

    #[test]
    fn classifies_monitor_and_window_targets() {
        assert!(is_monitor_target(FULL_MONITOR_TARGET));
        assert!(is_monitor_target(DEFAULT_MONITOR_TARGET));
        assert!(is_monitor_target("Monitor 1"));
        assert!(is_monitor_target("Monitor 2"));
        assert!(is_monitor_target("Monitor 12"));
        assert!(!is_monitor_target("Monitor "));
        assert!(!is_monitor_target("Monitor 2 (1920x1080)"));
        assert!(!is_monitor_target("Full Monitor (1920x1080)"));
        assert!(!is_monitor_target("Monitor 2 - Game"));
        assert!(!is_monitor_target(""));

        assert!(is_window_target("Untitled - Notepad"));
        assert!(is_window_target("proc:notepad.exe"));
        assert!(is_window_target("Full Monitor Window"));
        assert!(!is_window_target(""));
        assert!(!is_window_target("  "));
        assert!(!is_window_target(FULL_MONITOR_TARGET));
        assert!(!is_window_target("Monitor 2"));
    }

    #[test]
    fn parses_monitor_index() {
        assert_eq!(parse_monitor_index("Monitor 2"), Some(2));
        assert_eq!(parse_monitor_index("Monitor 15"), Some(15));
        assert_eq!(parse_monitor_index("Monitor 0"), Some(0));
        assert_eq!(parse_monitor_index("Monitor "), None);
        assert_eq!(parse_monitor_index("Monitor 2x"), None);
        assert_eq!(parse_monitor_index("monitor 2"), None);
    }

    #[test]
    fn monitor_names_put_primary_first_and_sort_others_by_position() {
        let rects = vec![
            monitor(0, 0, 1920, 1080, true),
            monitor(1920, 0, 1280, 720, false),
            monitor(-1280, 0, 1280, 720, false),
        ];
        assert_eq!(
            monitor_names_from_rects(&rects),
            vec![
                DEFAULT_MONITOR_TARGET.to_string(),
                "Monitor 2".to_string(),
                "Monitor 3".to_string()
            ]
        );
    }

    #[test]
    fn monitor_names_degenerate_case_uses_first_by_position_as_default() {
        let rects = vec![
            monitor(100, 0, 1280, 720, false),
            monitor(-50, 0, 1280, 720, false),
        ];
        assert_eq!(
            monitor_names_from_rects(&rects),
            vec![DEFAULT_MONITOR_TARGET.to_string(), "Monitor 2".to_string()]
        );
        assert!(monitor_names_from_rects(&[]).is_empty());
    }

    #[test]
    fn monitor_labels_and_display_parsing() {
        assert_eq!(
            monitor_label_for_rect("Monitor 2", Some([0, 0, 1920, 1080])),
            "Monitor 2 (1920x1080)"
        );
        assert_eq!(
            monitor_label_for_rect("Default Monitor", Some([0, 0, 1280, 720])),
            "Default Monitor (1280x720)"
        );
        assert_eq!(monitor_label_for_rect("Monitor 2", None), "Monitor 2");
        assert_eq!(
            monitor_label_for_rect("Monitor 2", Some([0, 0, 0, 0])),
            "Monitor 2"
        );

        assert_eq!(
            monitor_stable_from_display("Monitor 2 (1920x1080)"),
            "Monitor 2"
        );
        assert_eq!(
            monitor_stable_from_display("Monitor 2(1920x1080)"),
            "Monitor 2"
        );
        assert_eq!(
            monitor_stable_from_display("Default Monitor (1280x720)"),
            DEFAULT_MONITOR_TARGET
        );
        assert_eq!(
            monitor_stable_from_display("Full Monitor"),
            FULL_MONITOR_TARGET
        );
        assert_eq!(
            monitor_stable_from_display("Monitor 2 extra (x)"),
            "Monitor 2 extra (x)"
        );
        assert_eq!(
            monitor_stable_from_display("  Monitor 3 (800x600)  "),
            "Monitor 3"
        );
    }

    #[test]
    fn monitor_targets_report_ready_and_have_no_window_geometry() {
        for target in [FULL_MONITOR_TARGET, DEFAULT_MONITOR_TARGET, "Monitor 2"] {
            assert!(check_target_ready(target).is_none());
            assert!(get_window_client_size(target).is_none());
            assert!(get_window_origin(FULL_MONITOR_TARGET).is_none());
        }
        assert!(monitor_rect(FULL_MONITOR_TARGET).is_none());
        assert!(monitor_rect("Bogus").is_none());
        assert!(resolve_window_handle(FULL_MONITOR_TARGET).is_none());
        assert!(resolve_window_handle("").is_none());
    }

    #[test]
    fn missing_window_target_is_reported_not_ready() {
        let target = "__MimicMissingWindowTitle_987654321__";
        assert_eq!(
            check_target_ready(target),
            Some(format!("Target window '{target}' is not open."))
        );
        assert!(resolve_window_handle(target).is_none());
        assert!(get_window_client_size(target).is_none());
    }

    #[test]
    fn resize_window_client_size_rejects_invalid_targets_and_sizes() {
        let target = "__MimicMissingWindowTitle_987654321__";
        assert_eq!(
            resize_window_client_size(target, 1280, 720),
            Err(format!("Target window '{target}' is not open."))
        );
        assert_eq!(
            resize_window_client_size(FULL_MONITOR_TARGET, 1280, 720),
            Err("Target is not a window.".to_string())
        );
        assert_eq!(
            resize_window_client_size(target, 0, 720),
            Err("Target window size must be positive.".to_string())
        );
        assert_eq!(
            resize_window_client_size(target, 1280, 0),
            Err("Target window size must be positive.".to_string())
        );
    }

    #[test]
    fn null_window_handles_are_rejected() {
        let null = HWND(std::ptr::null_mut());
        assert!(window_pid(null).is_none());
        assert!(!is_own_window(null));
        assert!(!is_listable_window(null));
        assert!(!is_window_usable(null));
        assert!(window_title(null).is_empty());
        assert!(client_geometry(null).is_none());
    }
}
