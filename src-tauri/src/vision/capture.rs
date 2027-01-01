//! Win32 capture, PrintWindow, BitBlt, and capture cache. Implemented by the vision track.

use std::sync::Arc;
use std::time::Instant;

use image::RgbImage;

use crate::models::trigger::MacroTrigger;

pub struct CapturedFrame {
    pub image: Arc<RgbImage>,
    pub origin: [i32; 2],
    pub captured_at: Instant,
}

pub fn capture_target(_target: &str) -> Result<CapturedFrame, String> {
    Err("capture is implemented by the vision track".to_string())
}

pub fn resolve_trigger_region(
    _frame: &CapturedFrame,
    _trigger: &MacroTrigger,
) -> ([i32; 4], [i32; 2]) {
    ([0, 0, 1, 1], [0, 0])
}

pub fn crop_frame(_frame: &CapturedFrame, _rect: [i32; 4]) -> Option<Arc<RgbImage>> {
    None
}

pub fn coordinate_scale(_frame: &CapturedFrame, _trigger: &MacroTrigger) -> (f64, f64) {
    (1.0, 1.0)
}
