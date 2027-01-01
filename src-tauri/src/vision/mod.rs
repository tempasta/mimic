use std::sync::Mutex;

pub mod capture;
pub mod dpi;
pub mod matcher;
pub mod ocr;
pub mod overlays;
pub mod targets;
pub mod visualizer;

pub struct CaptureCache {
    pub interval: Mutex<f64>,
}

impl CaptureCache {
    pub fn new() -> Self {
        Self {
            interval: Mutex::new(0.12),
        }
    }

    pub fn set_interval(&self, interval: f64) {
        if let Ok(mut value) = self.interval.lock() {
            *value = interval.max(0.02);
        }
    }

    pub fn stop_all(&self) {}

    pub fn get_frame(&self, _target: &str) -> Option<std::sync::Arc<capture::CapturedFrame>> {
        None
    }
}

impl Default for CaptureCache {
    fn default() -> Self {
        Self::new()
    }
}

pub struct OverlayRegistry {
    pub next_id: u64,
}

impl Default for OverlayRegistry {
    fn default() -> Self {
        Self { next_id: 1 }
    }
}

pub fn health_check_macro(
    _macro_def: &crate::models::profile::Macro,
    _base_dir: &std::path::Path,
) -> Vec<String> {
    Vec::new()
}
