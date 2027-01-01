//! Pure-Rust template matching. Implemented by the vision track.

use std::path::Path;

use image::RgbImage;

pub fn load_template(_path: &Path) -> Result<RgbImage, String> {
    Err("template loading is implemented by the vision track".to_string())
}

pub fn find_template(
    _screen: &RgbImage,
    _template: &RgbImage,
    _confidence: f64,
    _grayscale: bool,
    _multi_scale: bool,
) -> Option<(f64, [i32; 2])> {
    None
}
