//! DPI awareness and physical-pixel coordinate helpers.

use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, PROCESS_PER_MONITOR_DPI_AWARE,
    SetProcessDpiAwareness, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::SetProcessDPIAware;

/// Make the process per-monitor DPI aware before Tauri creates any windows.
///
/// Fallback chain matches the contract: V2 context, then per-monitor aware,
/// then the legacy system-DPI-aware entry point.
pub fn set_dpi_awareness() {
    // PORT NOTE: awareness may already be fixed by the host process; each
    // failure simply falls through to the next available API.
    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_ok() {
            return;
        }
        if SetProcessDpiAwareness(PROCESS_PER_MONITOR_DPI_AWARE).is_ok() {
            return;
        }
        let _ = SetProcessDPIAware();
    }
}

/// Return x/y scale factors between the authored and current window size.
pub fn scale_factors(saved: Option<[u32; 2]>, current: Option<[u32; 2]>) -> (f64, f64) {
    match (saved, current) {
        (Some([sw, sh]), Some([cw, ch])) if sw > 0 && sh > 0 && cw > 0 && ch > 0 => {
            (cw as f64 / sw as f64, ch as f64 / sh as f64)
        }
        _ => (1.0, 1.0),
    }
}

/// True when two sizes share an aspect ratio (for example 1920x1080 and 1280x720).
pub fn aspect_ratio_matches(
    saved: Option<[u32; 2]>,
    current: Option<[u32; 2]>,
    tolerance: f64,
) -> bool {
    match (saved, current) {
        (Some([sw, sh]), Some([cw, ch])) if sw > 0 && sh > 0 && cw > 0 && ch > 0 => {
            let saved_ratio = sw as f64 / sh as f64;
            let current_ratio = cw as f64 / ch as f64;
            (current_ratio - saved_ratio).abs() <= tolerance * saved_ratio.max(1.0)
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_factors_uses_saved_and_current_sizes() {
        assert_eq!(
            scale_factors(Some([1000, 500]), Some([2000, 750])),
            (2.0, 1.5)
        );
        assert_eq!(
            scale_factors(Some([1000, 500]), Some([1000, 500])),
            (1.0, 1.0)
        );
    }

    #[test]
    fn scale_factors_falls_back_for_missing_or_zero_sizes() {
        assert_eq!(scale_factors(None, Some([100, 100])), (1.0, 1.0));
        assert_eq!(scale_factors(Some([100, 100]), None), (1.0, 1.0));
        assert_eq!(scale_factors(Some([0, 100]), Some([100, 100])), (1.0, 1.0));
        assert_eq!(scale_factors(Some([100, 100]), Some([100, 0])), (1.0, 1.0));
    }

    #[test]
    fn aspect_ratio_matches_equal_ratios() {
        assert!(aspect_ratio_matches(
            Some([1920, 1080]),
            Some([1280, 720]),
            0.01
        ));
        assert!(aspect_ratio_matches(
            Some([1920, 1080]),
            Some([1920, 1081]),
            0.01
        ));
    }

    #[test]
    fn aspect_ratio_rejects_changed_ratios() {
        assert!(!aspect_ratio_matches(
            Some([1920, 1080]),
            Some([1280, 800]),
            0.01
        ));
        assert!(!aspect_ratio_matches(
            Some([1280, 720]),
            Some([1024, 768]),
            0.01
        ));
    }

    #[test]
    fn aspect_ratio_matches_missing_sizes() {
        assert!(aspect_ratio_matches(None, Some([100, 100]), 0.01));
        assert!(aspect_ratio_matches(Some([100, 100]), None, 0.01));
        assert!(aspect_ratio_matches(Some([0, 100]), Some([100, 100]), 0.01));
    }
}
