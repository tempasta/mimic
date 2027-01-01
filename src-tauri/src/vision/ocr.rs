//! Optional Tesseract CLI OCR integration. Implemented by the vision track.

use image::RgbImage;

pub fn ocr_text(_image: &RgbImage) -> Result<String, String> {
    Err("OCR is implemented by the vision track".to_string())
}

pub fn find_text(_image: &RgbImage, _target_text: &str, _regex: bool) -> Result<bool, String> {
    Err("OCR is implemented by the vision track".to_string())
}
