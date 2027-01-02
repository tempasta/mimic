//! Deterministic synthetic cases shared by the parity and benchmark binaries.
//!
//! Every image is generated from a fixed LCG seed and a planted patch so that
//! coordinates and confidence values are reproducible across runs and machines.

#![allow(dead_code)]

use std::sync::Arc;

use image::imageops::FilterType;
use image::{Rgb, RgbImage};
use mimic_lib::vision::capture::{crop_frame, full_frame};
use mimic_lib::vision::matcher::find_template;

/// Confidence threshold used by every parity case and benchmark.
pub const CONFIDENCE: f64 = 0.8;

/// One benchmark/parity case: a deterministic screen image, a template image,
/// and the matcher flags under test.
#[derive(Clone)]
pub struct BenchCase {
    pub name: String,
    pub mode: &'static str,
    pub scene: Arc<RgbImage>,
    pub template: Arc<RgbImage>,
    pub grayscale: bool,
    pub multi_scale: bool,
    /// Origin of `scene` in virtual-screen coordinates (non-zero for window crops).
    pub origin: [i32; 2],
    pub note: &'static str,
}

impl BenchCase {
    pub fn run(&self) -> Option<(f64, [i32; 2])> {
        find_template(
            self.scene.as_ref(),
            self.template.as_ref(),
            CONFIDENCE,
            self.grayscale,
            self.multi_scale,
        )
    }
}

/// Recorded pre-optimization result for one case. `result` is `None` for a
/// no-match case.
#[derive(Clone, Copy, Debug)]
pub struct Golden {
    pub case: &'static str,
    pub result: Option<([i32; 2], f64)>,
}

struct BuiltScene {
    screen: Arc<RgbImage>,
    template: Arc<RgbImage>,
    origin: [i32; 2],
    note: &'static str,
}

fn noise_image(width: u32, height: u32, seed: u64) -> RgbImage {
    let mut state = seed;
    let mut image = RgbImage::new(width, height);
    for pixel in image.pixels_mut() {
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) as u8
        };
        *pixel = Rgb([next(), next(), next()]);
    }
    image
}

fn plant_patch(scene: &mut RgbImage, patch: &RgbImage, x: u32, y: u32) {
    for (px, py, pixel) in patch.enumerate_pixels() {
        scene.put_pixel(x + px, y + py, *pixel);
    }
}

fn small_region_scene() -> BuiltScene {
    let mut screen = noise_image(320, 240, 0x5A11_0001);
    let template = noise_image(32, 32, 0x5A11_1001);
    plant_patch(&mut screen, &template, 140, 90);
    BuiltScene {
        screen: Arc::new(screen),
        template: Arc::new(template),
        origin: [0, 0],
        note: "320x240 region, 32x32 patch at [140,90]",
    }
}

fn target_window_scene() -> BuiltScene {
    let mut frame_image = noise_image(800, 600, 0x5A11_0002);
    let template = noise_image(32, 32, 0x5A11_1002);
    let frame_x = 360;
    let frame_y = 240;
    plant_patch(&mut frame_image, &template, frame_x, frame_y);

    let frame = full_frame(frame_image, [100, 50]);
    let region = [160, 100, 480, 360];
    let cropped = crop_frame(&frame, region).expect("synthetic window frame crop must succeed");
    let origin = [frame.origin[0] + region[0], frame.origin[1] + region[1]];
    BuiltScene {
        screen: Arc::new(cropped.as_ref().clone()),
        template: Arc::new(template),
        origin,
        note: "800x600 window frame, 480x360 crop [160,100], patch at frame [360,240]",
    }
}

fn full_monitor_scene() -> BuiltScene {
    let mut screen = noise_image(1024, 768, 0x5A11_0003);
    let template = noise_image(32, 32, 0x5A11_1003);
    plant_patch(&mut screen, &template, 512, 384);
    BuiltScene {
        screen: Arc::new(screen),
        template: Arc::new(template),
        origin: [0, 0],
        note: "1024x768 full monitor (>400k area, exercises coarse path), patch at [512,384]",
    }
}

fn scaled_scene(width: u32, height: u32, filter: FilterType, note: &'static str) -> BuiltScene {
    let base = small_region_scene();
    let resized = image::imageops::resize(base.screen.as_ref(), width, height, filter);
    BuiltScene {
        screen: Arc::new(resized),
        template: base.template,
        origin: [0, 0],
        note,
    }
}

fn no_match_scene() -> BuiltScene {
    let screen = noise_image(320, 240, 0x5A11_0004);
    let template = noise_image(32, 32, 0x5A11_1004);
    BuiltScene {
        screen: Arc::new(screen),
        template: Arc::new(template),
        origin: [0, 0],
        note: "320x240 unrelated noise template (no-match)",
    }
}

fn add_modes(
    cases: &mut Vec<BenchCase>,
    prefix: &str,
    scene: &BuiltScene,
    modes: &[(&'static str, bool, bool)],
) {
    for &(mode_name, grayscale, multi_scale) in modes {
        cases.push(BenchCase {
            name: format!("{prefix}_{mode_name}"),
            mode: mode_name,
            scene: Arc::clone(&scene.screen),
            template: Arc::clone(&scene.template),
            grayscale,
            multi_scale,
            origin: scene.origin,
            note: scene.note,
        });
    }
}

/// Build every parity/benchmark case in a stable order.
pub fn build_cases() -> Vec<BenchCase> {
    let small = small_region_scene();
    let window = target_window_scene();
    let monitor = full_monitor_scene();
    let scale_90 = scaled_scene(
        288,
        216,
        FilterType::Triangle,
        "320x240 scene resized by 0.9 (288x216), 32x32 patch -> 90% template path",
    );
    let scale_110 = scaled_scene(
        352,
        264,
        FilterType::Triangle,
        "320x240 scene resized by 1.1 (352x264), 32x32 patch -> 110% template path",
    );
    let no_match = no_match_scene();

    let mut cases = Vec::new();
    let all_modes = [
        ("gray_native", true, false),
        ("gray_multi", true, true),
        ("color_native", false, false),
        ("color_multi", false, true),
    ];
    for (prefix, scene) in [
        ("small_region", &small),
        ("target_window", &window),
        ("full_monitor", &monitor),
    ] {
        add_modes(&mut cases, prefix, scene, &all_modes);
    }
    let multi_modes = [("gray_multi", true, true), ("color_multi", false, true)];
    add_modes(&mut cases, "scale_90", &scale_90, &multi_modes);
    add_modes(&mut cases, "scale_110", &scale_110, &multi_modes);
    let no_match_modes = [("gray_native", true, false), ("color_multi", false, true)];
    add_modes(&mut cases, "no_match", &no_match, &no_match_modes);
    cases
}
