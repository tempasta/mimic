//! Win32 capture, PrintWindow, BitBlt, and capture cache helpers.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::Arc;
use std::time::Instant;

use image::RgbImage;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, GetWindowDC, HBITMAP, HDC, HGDIOBJ,
    ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

use crate::models::constants::FULL_MONITOR_TARGET;
use crate::models::trigger::MacroTrigger;

use super::{dpi, targets};

#[link(name = "user32")]
unsafe extern "system" {
    fn PrintWindow(hwnd: HWND, hdc: HDC, flags: u32) -> i32;
}

const PW_RENDERFULLCONTENT: u32 = 2;
const PW_DEFAULT: u32 = 0;
const SENTINEL_OFFSCREEN: i32 = -30000;

pub struct CapturedFrame {
    pub image: Arc<RgbImage>,
    pub origin: [i32; 2],
    pub captured_at: Instant,
}

struct OwnedDC(HDC);

impl Drop for OwnedDC {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            unsafe {
                let _ = DeleteDC(self.0);
            }
        }
    }
}

struct OwnedReleaseDC {
    hwnd: Option<HWND>,
    hdc: HDC,
}

impl Drop for OwnedReleaseDC {
    fn drop(&mut self) {
        if !self.hdc.0.is_null() {
            unsafe {
                let _ = ReleaseDC(self.hwnd, self.hdc);
            }
        }
    }
}

struct OwnedBitmap(HBITMAP);

impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(self.0.0));
            }
        }
    }
}

struct SelectGuard {
    dc: HDC,
    old: HGDIOBJ,
}

impl Drop for SelectGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.dc, self.old);
        }
    }
}

fn select_bitmap(dc: HDC, bitmap: HBITMAP) -> Result<SelectGuard, String> {
    let old = unsafe { SelectObject(dc, HGDIOBJ(bitmap.0)) };
    if old.0.is_null() {
        return Err("SelectObject failed.".to_string());
    }
    Ok(SelectGuard { dc, old })
}

thread_local! {
    static BITMAP_SCRATCH: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn read_bitmap_region(
    dc: HDC,
    bitmap: HBITMAP,
    width: i32,
    height: i32,
    region: [i32; 4],
) -> Option<RgbImage> {
    let [region_x, region_y, region_width, region_height] = region;
    if width <= 0
        || height <= 0
        || region_width <= 0
        || region_height <= 0
        || region_x < 0
        || region_y < 0
        || region_x + region_width > width
        || region_y + region_height > height
    {
        return None;
    }
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        ..Default::default()
    };
    let pixel_count = (width as usize).checked_mul(height as usize)?;
    let byte_len = pixel_count.checked_mul(4)?;
    let region_width = region_width as usize;
    let region_height = region_height as usize;
    let rgb_len = region_width.checked_mul(region_height)?.checked_mul(3)?;
    BITMAP_SCRATCH.with(|cell| {
        let Ok(mut buffer) = cell.try_borrow_mut() else {
            return None;
        };
        buffer.clear();
        buffer.resize(byte_len, 0);
        let lines = unsafe {
            GetDIBits(
                dc,
                bitmap,
                0,
                height as u32,
                Some(buffer.as_mut_ptr() as *mut c_void),
                &mut info,
                DIB_RGB_COLORS,
            )
        };
        if lines == 0 {
            return None;
        }
        let row_stride = width as usize * 4;
        let src_x_offset = region_x as usize * 4;
        let mut rgb = vec![0u8; rgb_len];
        for local_y in 0..region_height {
            let src_row = (region_y as usize + local_y) * row_stride + src_x_offset;
            let dst_row = local_y * region_width * 3;
            for local_x in 0..region_width {
                let src = src_row + local_x * 4;
                let dst = dst_row + local_x * 3;
                rgb[dst] = buffer[src + 2];
                rgb[dst + 1] = buffer[src + 1];
                rgb[dst + 2] = buffer[src];
            }
        }
        RgbImage::from_raw(region_width as u32, region_height as u32, rgb)
    })
}

fn read_bitmap(dc: HDC, bitmap: HBITMAP, width: i32, height: i32) -> Option<RgbImage> {
    read_bitmap_region(dc, bitmap, width, height, [0, 0, width, height])
}

fn capture_screen_region(left: i32, top: i32, width: i32, height: i32) -> Result<RgbImage, String> {
    if width <= 0 || height <= 0 {
        return Err("Capture region is empty.".to_string());
    }
    // PORT NOTE: every GDI object is wrapped in an RAII guard so a failure at
    // any step still releases the DCs, bitmap, and selection.
    let screen_dc = OwnedReleaseDC {
        hwnd: None,
        hdc: unsafe { GetDC(None) },
    };
    if screen_dc.hdc.0.is_null() {
        return Err("Could not obtain the screen device context.".to_string());
    }
    let memory_dc = OwnedDC(unsafe { CreateCompatibleDC(Some(screen_dc.hdc)) });
    if memory_dc.0.0.is_null() {
        return Err("Could not create a compatible device context.".to_string());
    }
    let bitmap = OwnedBitmap(unsafe { CreateCompatibleBitmap(screen_dc.hdc, width, height) });
    if bitmap.0.0.is_null() {
        return Err("Could not create a compatible bitmap.".to_string());
    }
    let _selection = select_bitmap(memory_dc.0, bitmap.0)?;
    unsafe {
        BitBlt(
            memory_dc.0,
            0,
            0,
            width,
            height,
            Some(screen_dc.hdc),
            left,
            top,
            SRCCOPY,
        )
    }
    .map_err(|error| error.to_string())?;
    read_bitmap(memory_dc.0, bitmap.0, width, height)
        .ok_or_else(|| "Could not read captured bitmap pixels.".to_string())
}

fn capture_window_print(hwnd: HWND) -> Option<(RgbImage, [i32; 2])> {
    if !targets::is_window_usable(hwnd) {
        return None;
    }
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
        return None;
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0
        || height <= 0
        || rect.left <= SENTINEL_OFFSCREEN
        || rect.top <= SENTINEL_OFFSCREEN
    {
        return None;
    }
    let (client_x, client_y, client_w, client_h) = targets::client_geometry(hwnd)?;
    let window_dc = OwnedReleaseDC {
        hwnd: Some(hwnd),
        hdc: unsafe { GetWindowDC(Some(hwnd)) },
    };
    if window_dc.hdc.0.is_null() {
        return None;
    }
    let memory_dc = OwnedDC(unsafe { CreateCompatibleDC(Some(window_dc.hdc)) });
    if memory_dc.0.0.is_null() {
        return None;
    }
    let bitmap = OwnedBitmap(unsafe { CreateCompatibleBitmap(window_dc.hdc, width, height) });
    if bitmap.0.0.is_null() {
        return None;
    }
    let _selection = select_bitmap(memory_dc.0, bitmap.0).ok()?;
    let mut ok = unsafe { PrintWindow(hwnd, memory_dc.0, PW_RENDERFULLCONTENT) };
    if ok == 0 {
        ok = unsafe { PrintWindow(hwnd, memory_dc.0, PW_DEFAULT) };
    }
    if ok == 0 {
        return None;
    }
    let offset_x = (client_x - rect.left).max(0);
    let offset_y = (client_y - rect.top).max(0);
    let image = if offset_x + client_w as i32 <= width && offset_y + client_h as i32 <= height {
        read_bitmap_region(
            memory_dc.0,
            bitmap.0,
            width,
            height,
            [offset_x, offset_y, client_w as i32, client_h as i32],
        )?
    } else {
        read_bitmap(memory_dc.0, bitmap.0, width, height)?
    };
    Some((image, [client_x, client_y]))
}

fn make_frame(image: RgbImage, origin: [i32; 2]) -> CapturedFrame {
    CapturedFrame {
        image: Arc::new(image),
        origin,
        captured_at: Instant::now(),
    }
}

pub fn capture_target(target: &str) -> Result<CapturedFrame, String> {
    let name = target.trim();
    if targets::is_window_target(name) {
        let hwnd = targets::resolve_window_handle(name)
            .ok_or_else(|| format!("Target window '{name}' is not open."))?;
        if let Some((image, origin)) = capture_window_print(hwnd) {
            return Ok(make_frame(image, origin));
        }
        if !targets::is_window_usable(hwnd) {
            return Err(format!("Target window '{name}' is not open."));
        }
        let (client_x, client_y, client_w, client_h) = targets::client_geometry(hwnd)
            .ok_or_else(|| "Could not read the window client geometry.".to_string())?;
        if client_x <= SENTINEL_OFFSCREEN || client_y <= SENTINEL_OFFSCREEN {
            return Err(format!("Target window '{name}' is not open."));
        }
        let image = capture_screen_region(client_x, client_y, client_w as i32, client_h as i32)?;
        return Ok(make_frame(image, [client_x, client_y]));
    }
    if name == FULL_MONITOR_TARGET {
        let [left, top, width, height] = targets::full_virtual_rect();
        let image = capture_screen_region(left, top, width, height)?;
        return Ok(make_frame(image, [left, top]));
    }
    if targets::is_monitor_target(name) {
        let [left, top, width, height] = targets::monitor_rect(name)
            .ok_or_else(|| format!("Monitor target '{name}' is not available."))?;
        let image = capture_screen_region(left, top, width, height)?;
        return Ok(make_frame(image, [left, top]));
    }
    Err(format!("Target '{name}' is not available."))
}

fn resolve_scaled_region(trigger: &MacroTrigger, image_w: i32, image_h: i32) -> Option<[i32; 4]> {
    let region = trigger.region?;
    let [rx, ry, rw, rh] = region;
    let (rx, ry, rw, rh) = if targets::is_window_target(&trigger.target_window) {
        let (sx, sy) =
            dpi::scale_factors(trigger.window_size, Some([image_w as u32, image_h as u32]));
        (
            (rx as f64 * sx) as i32,
            (ry as f64 * sy) as i32,
            ((rw as f64 * sx) as i32).max(1),
            ((rh as f64 * sy) as i32).max(1),
        )
    } else {
        (rx, ry, rw, rh)
    };
    Some([rx, ry, rw, rh])
}

pub fn resolve_trigger_region(
    frame: &CapturedFrame,
    trigger: &MacroTrigger,
) -> ([i32; 4], [i32; 2]) {
    let image_w = frame.image.width() as i32;
    let image_h = frame.image.height() as i32;
    let full_rect = [0, 0, image_w.max(1), image_h.max(1)];
    if image_w <= 0 || image_h <= 0 || trigger.scan_whole_screen {
        return (full_rect, frame.origin);
    }
    let Some([rx, ry, rw, rh]) = resolve_scaled_region(trigger, image_w, image_h) else {
        return (full_rect, frame.origin);
    };
    let rel_x = rx.max(0);
    let rel_y = ry.max(0);
    let rel_w = rw.min(image_w - rel_x);
    let rel_h = rh.min(image_h - rel_y);
    if rel_w > 0 && rel_h > 0 {
        return (
            [rel_x, rel_y, rel_w, rel_h],
            [frame.origin[0] + rel_x, frame.origin[1] + rel_y],
        );
    }
    (full_rect, frame.origin)
}

pub fn crop_frame(frame: &CapturedFrame, rect: [i32; 4]) -> Option<Arc<RgbImage>> {
    let image_w = frame.image.width() as i64;
    let image_h = frame.image.height() as i64;
    let [x, y, width, height] = rect;
    let x0 = (x as i64).max(0);
    let y0 = (y as i64).max(0);
    let x1 = (x as i64 + width as i64).min(image_w);
    let y1 = (y as i64 + height as i64).min(image_h);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    if x0 == 0 && y0 == 0 && x1 == image_w && y1 == image_h {
        return Some(Arc::clone(&frame.image));
    }
    let cropped = image::imageops::crop_imm(
        frame.image.as_ref(),
        x0 as u32,
        y0 as u32,
        (x1 - x0) as u32,
        (y1 - y0) as u32,
    )
    .to_image();
    Some(Arc::new(cropped))
}

pub fn coordinate_scale(frame: &CapturedFrame, trigger: &MacroTrigger) -> (f64, f64) {
    if targets::is_monitor_target(&trigger.target_window) {
        return (1.0, 1.0);
    }
    dpi::scale_factors(
        trigger.window_size,
        Some([frame.image.width(), frame.image.height()]),
    )
}

pub fn fallback_point(frame: &CapturedFrame, trigger: &MacroTrigger) -> [i32; 2] {
    let image_w = frame.image.width() as i32;
    let image_h = frame.image.height() as i32;
    // PORT NOTE: The fallback uses the resolved (scaled) region even when
    // scan_whole_screen is set or the region extends past the capture.
    if let Some([rx, ry, rw, rh]) = resolve_scaled_region(trigger, image_w, image_h) {
        return [frame.origin[0] + rx + rw / 2, frame.origin[1] + ry + rh / 2];
    }
    [frame.origin[0] + image_w / 2, frame.origin[1] + image_h / 2]
}

pub fn full_frame(image: RgbImage, origin: [i32; 2]) -> CapturedFrame {
    make_frame(image, origin)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trigger(target: &str) -> MacroTrigger {
        MacroTrigger {
            target_window: target.to_string(),
            ..MacroTrigger::default()
        }
    }

    #[test]
    fn window_region_scales_with_window_size() {
        let frame = full_frame(RgbImage::new(2000, 1000), [-100, -50]);
        let mut trig = trigger("Untitled - Notepad");
        trig.region = Some([10, 20, 30, 40]);
        trig.window_size = Some([1000, 500]);
        let (rect, base) = resolve_trigger_region(&frame, &trig);
        assert_eq!(rect, [20, 40, 60, 80]);
        assert_eq!(base, [-80, -10]);
    }

    #[test]
    fn monitor_region_is_not_scaled() {
        let frame = full_frame(RgbImage::new(2000, 1000), [-100, -50]);
        let mut trig = trigger("Default Monitor");
        trig.region = Some([10, 20, 30, 40]);
        trig.window_size = Some([1000, 500]);
        let (rect, base) = resolve_trigger_region(&frame, &trig);
        assert_eq!(rect, [10, 20, 30, 40]);
        assert_eq!(base, [-90, -30]);
    }

    #[test]
    fn whole_screen_scan_ignores_region() {
        let frame = full_frame(RgbImage::new(200, 100), [10, 20]);
        let mut trig = trigger("Untitled - Notepad");
        trig.region = Some([10, 20, 30, 40]);
        trig.scan_whole_screen = true;
        let (rect, base) = resolve_trigger_region(&frame, &trig);
        assert_eq!(rect, [0, 0, 200, 100]);
        assert_eq!(base, [10, 20]);
    }

    #[test]
    fn region_clamps_to_captured_bounds() {
        let frame = full_frame(RgbImage::new(200, 100), [0, 0]);
        let mut trig = trigger(FULL_MONITOR_TARGET);
        trig.region = Some([190, 90, 50, 50]);
        let (rect, base) = resolve_trigger_region(&frame, &trig);
        assert_eq!(rect, [190, 90, 10, 10]);
        assert_eq!(base, [190, 90]);

        trig.region = Some([500, 500, 10, 10]);
        let (rect, base) = resolve_trigger_region(&frame, &trig);
        assert_eq!(rect, [0, 0, 200, 100]);
        assert_eq!(base, [0, 0]);
    }

    #[test]
    fn crop_frame_clamps_rectangles() {
        let frame = full_frame(RgbImage::new(100, 80), [5, 6]);
        let cropped = crop_frame(&frame, [-10, -10, 50, 50]).expect("cropped");
        assert_eq!((cropped.width(), cropped.height()), (40, 40));
        assert!(crop_frame(&frame, [200, 200, 10, 10]).is_none());
        assert!(crop_frame(&frame, [0, 0, 0, 0]).is_none());
    }

    #[test]
    fn crop_frame_reuses_full_frame() {
        let frame = full_frame(RgbImage::from_pixel(20, 10, image::Rgb([1, 2, 3])), [4, 5]);
        let same = crop_frame(&frame, [0, 0, 20, 10]).expect("full frame");
        assert!(Arc::ptr_eq(&same, &frame.image));
        let clamped = crop_frame(&frame, [-5, -5, 40, 40]).expect("clamped full frame");
        assert!(Arc::ptr_eq(&clamped, &frame.image));
        let partial = crop_frame(&frame, [0, 0, 19, 10]).expect("partial frame");
        assert!(!Arc::ptr_eq(&partial, &frame.image));
        assert_eq!((partial.width(), partial.height()), (19, 10));
    }

    #[test]
    fn coordinate_scale_only_scales_window_targets() {
        let frame = full_frame(RgbImage::new(2000, 1000), [0, 0]);
        let mut window_trig = trigger("Untitled - Notepad");
        window_trig.window_size = Some([1000, 500]);
        assert_eq!(coordinate_scale(&frame, &window_trig), (2.0, 2.0));

        let mut monitor_trig = trigger("Default Monitor");
        monitor_trig.window_size = Some([1000, 500]);
        assert_eq!(coordinate_scale(&frame, &monitor_trig), (1.0, 1.0));
    }

    #[test]
    fn fallback_point_uses_region_center_or_image_center() {
        let frame = full_frame(RgbImage::new(200, 100), [100, 200]);
        let mut trig = trigger("Default Monitor");
        trig.region = Some([10, 20, 30, 40]);
        assert_eq!(fallback_point(&frame, &trig), [125, 240]);

        trig.region = None;
        assert_eq!(fallback_point(&frame, &trig), [200, 250]);
    }
}
