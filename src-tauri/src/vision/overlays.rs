//! Region, point, and window picker overlay support.
//!
//! Overlay contract:
//! - Every overlay window is labeled `overlay-*` and loads
//!   `/overlay.html?mode=region|point|window|visualizer&origin_x=..&origin_y=..&width=..&height=..`.
//!   Pickers also receive `&request_id=<id>`.
//! - The window covers the full virtual screen in physical pixels. The origin
//!   and size query parameters describe that virtual screen rect so the
//!   overlay page can translate window-local pixels into absolute screen
//!   coordinates.
//! - Pickers call `submit_overlay_result({ request_id, payload })` with
//!   `payload.x` / `payload.y` in absolute screen coordinates and
//!   `payload.width` / `payload.height` in pixels. Setting `cancelled: true`
//!   cancels the picker.
//! - The visualizer overlay is click-through and transparent. Its frames use
//!   absolute screen coordinates; the page subtracts `origin_x` / `origin_y`.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::models::ipc::OverlayPayload;

use super::targets;

pub const VISUALIZER_LABEL: &str = "overlay-visualizer";

const OVERLAY_PAGE: &str = "overlay.html";

/// Hides the main window while an overlay picker is open and restores it on
/// drop, mirroring Python's withdraw/deiconify around the snipper.
pub struct MainWindowHider {
    app: AppHandle,
    hid_visualizer: bool,
}

impl MainWindowHider {
    pub fn new(app: &AppHandle) -> Self {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
        }
        let mut hid_visualizer = false;
        if let Some(window) = app.get_webview_window(VISUALIZER_LABEL) {
            if window.is_visible().unwrap_or(false) {
                let _ = window.hide();
                hid_visualizer = true;
            }
        }
        // Give the desktop a moment to repaint without the hidden windows
        // before the overlay or region capture reads the screen.
        std::thread::sleep(Duration::from_millis(120));
        Self {
            app: app.clone(),
            hid_visualizer,
        }
    }
}

impl Drop for MainWindowHider {
    fn drop(&mut self) {
        if let Some(window) = self.app.get_webview_window("main") {
            let _ = window.show();
            let _ = window.set_focus();
        }
        if self.hid_visualizer {
            if let Some(window) = self.app.get_webview_window(VISUALIZER_LABEL) {
                let _ = window.show();
            }
        }
    }
}

/// Build the overlay URL for `mode`, including the virtual-screen rect.
pub fn virtual_overlay_url(mode: &str, request_id: Option<u64>) -> String {
    let [left, top, width, height] = targets::full_virtual_rect();
    let mut url = format!(
        "{OVERLAY_PAGE}?mode={mode}&origin_x={left}&origin_y={top}&width={width}&height={height}"
    );
    if let Some(id) = request_id {
        url.push_str(&format!("&request_id={id}"));
    }
    url
}

/// Scale factor of the monitor containing the virtual-screen origin.
///
/// Tauri builder positions and sizes are logical pixels scaled by the target
/// monitor DPI. Converting the physical virtual rect with the origin monitor
/// scale keeps the initial hidden window on the right monitor and at the right
/// physical size, so showing it does not trigger a cross-monitor
/// `WM_DPICHANGED` resize.
fn virtual_origin_scale(app: &AppHandle, left: i32, top: i32) -> f64 {
    let Ok(monitors) = app.available_monitors() else {
        return 1.0;
    };
    let x = i64::from(left);
    let y = i64::from(top);
    for monitor in monitors {
        let position = monitor.position();
        let size = monitor.size();
        let monitor_left = i64::from(position.x);
        let monitor_top = i64::from(position.y);
        let monitor_right = monitor_left + i64::from(size.width);
        let monitor_bottom = monitor_top + i64::from(size.height);
        if x >= monitor_left && x < monitor_right && y >= monitor_top && y < monitor_bottom {
            let scale = monitor.scale_factor();
            if scale.is_finite() && scale > 0.0 {
                return scale;
            }
        }
    }
    app.primary_monitor()
        .ok()
        .flatten()
        .map(|monitor| monitor.scale_factor())
        .filter(|scale| scale.is_finite() && *scale > 0.0)
        .unwrap_or(1.0)
}

/// Create a borderless overlay window covering the full virtual screen.
pub fn create_overlay_window(
    app: &AppHandle,
    label: &str,
    mode: &str,
    request_id: Option<u64>,
    click_through: bool,
) -> Result<WebviewWindow, String> {
    if let Some(existing) = app.get_webview_window(label) {
        let _ = existing.destroy();
    }
    let [left, top, width, height] = targets::full_virtual_rect();
    let url = virtual_overlay_url(mode, request_id);
    // PORT NOTE: the region picker paints a captured desktop screenshot as
    // its own background, so it does not depend on transparent webview
    // compositing. Point, window and visualizer overlays stay transparent.
    let transparent = mode != "region";
    // PORT NOTE: Tauri builder positions and sizes are logical pixels and are
    // multiplied by the target monitor DPI on Windows. Feeding the physical
    // virtual rect directly makes the initial window scale_factor times too
    // large at 125% and above (and can pick the wrong monitor when the virtual
    // origin is on a mixed-DPI secondary display). Convert the physical rect
    // with the origin monitor scale before building, then pin the exact
    // physical rect while the window is still hidden.
    let scale = virtual_origin_scale(app, left, top);
    let logical_left = left as f64 / scale;
    let logical_top = top as f64 / scale;
    let logical_width = width.max(1) as f64 / scale;
    let logical_height = height.max(1) as f64 / scale;
    // PORT NOTE: the overlay must be created without caption buttons and
    // without focus/activation for click-through modes so desktop customization
    // tools (for example Windhawk's Translucent Windows mod) treat it as a
    // helper window and do not paint a window backdrop over the visualizer.
    // Setting these styles after build is too late because those tools inspect
    // the window while CreateWindowEx runs.
    let builder = WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
        .title("")
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .closable(false)
        .focused(!click_through)
        .focusable(!click_through)
        .visible(false)
        .transparent(transparent)
        .position(logical_left, logical_top)
        .inner_size(logical_width, logical_height);
    let window = builder.build().map_err(|error| error.to_string())?;
    let _ = window.set_position(PhysicalPosition::new(left, top));
    let _ = window.set_size(PhysicalSize::new(width.max(1) as u32, height.max(1) as u32));
    if click_through {
        let _ = window.set_ignore_cursor_events(true);
        apply_click_through_style(&window);
    }
    window.show().map_err(|error| error.to_string())?;
    if !click_through {
        let _ = window.set_focus();
    }
    Ok(window)
}

/// Close an overlay window if it still exists.
pub fn close_overlay(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.destroy();
    }
}

/// Block until the overlay page submits a result or its window closes.
pub fn wait_for_overlay(
    app: &AppHandle,
    label: &str,
    receiver: Receiver<OverlayPayload>,
) -> Option<OverlayPayload> {
    loop {
        match receiver.recv_timeout(Duration::from_millis(100)) {
            Ok(payload) => return Some(payload),
            Err(RecvTimeoutError::Timeout) => {
                app.get_webview_window(label)?;
            }
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
}

#[cfg(windows)]
fn apply_click_through_style(window: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };
    let Ok(raw) = window.hwnd() else {
        return;
    };
    // Tauri links a different windows crate version, so rebuild our HWND from
    // the raw pointer value.
    let hwnd = HWND(raw.0);
    unsafe {
        let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let extra = (WS_EX_LAYERED.0 as isize)
            | (WS_EX_TRANSPARENT.0 as isize)
            | (WS_EX_TOOLWINDOW.0 as isize)
            | (WS_EX_NOACTIVATE.0 as isize);
        let updated = current | extra;
        if updated != current {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, updated);
        }
    }
}

#[cfg(not(windows))]
fn apply_click_through_style(_window: &WebviewWindow) {}
