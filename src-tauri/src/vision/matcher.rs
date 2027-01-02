//! Pure-Rust template matching with OpenCV TM_CCOEFF_NORMED semantics.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use image::RgbImage;
use rayon::prelude::*;

const COARSE_AREA_LIMIT: usize = 400_000;
const COARSE_GATE_OFFSET: f64 = 0.12;
const COARSE_PAD: i64 = 10;
const MULTI_SCALE_FACTORS: [f64; 2] = [0.9, 1.1];

struct CachedTemplate {
    mtime: SystemTime,
    len: u64,
    image: Arc<RgbImage>,
    prepared: [Option<Arc<PreparedTemplate>>; 2],
}

fn template_cache() -> &'static Mutex<HashMap<PathBuf, CachedTemplate>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedTemplate>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn clear_template_cache() {
    if let Ok(mut cache) = template_cache().lock() {
        cache.clear();
    }
}

fn load_cached_image(path: &Path) -> Result<(PathBuf, SystemTime, u64, Arc<RgbImage>), String> {
    if path.as_os_str().is_empty() {
        return Err("Template path is empty.".to_string());
    }
    let absolute = std::fs::canonicalize(path).map_err(|error| error.to_string())?;
    let metadata = std::fs::metadata(&absolute).map_err(|error| error.to_string())?;
    let mtime = metadata.modified().map_err(|error| error.to_string())?;
    let len = metadata.len();
    if let Ok(cache) = template_cache().lock() {
        if let Some(entry) = cache.get(&absolute) {
            if entry.mtime == mtime && entry.len == len {
                return Ok((absolute, mtime, len, Arc::clone(&entry.image)));
            }
        }
    }
    let image = image::open(&absolute)
        .map_err(|error| error.to_string())?
        .to_rgb8();
    let image = Arc::new(image);
    if let Ok(mut cache) = template_cache().lock() {
        cache.insert(
            absolute.clone(),
            CachedTemplate {
                mtime,
                len,
                image: Arc::clone(&image),
                prepared: [None, None],
            },
        );
    }
    Ok((absolute, mtime, len, image))
}

pub fn load_template_arc(path: &Path) -> Result<Arc<RgbImage>, String> {
    load_cached_image(path).map(|(_, _, _, image)| image)
}

pub fn load_template(path: &Path) -> Result<RgbImage, String> {
    load_template_arc(path).map(|image| image.as_ref().clone())
}

pub fn load_prepared_template(
    path: &Path,
    grayscale: bool,
) -> Result<Arc<PreparedTemplate>, String> {
    let (absolute, mtime, len, image) = load_cached_image(path)?;
    let index = usize::from(grayscale);
    if let Ok(cache) = template_cache().lock() {
        if let Some(entry) = cache.get(&absolute) {
            if entry.mtime == mtime && entry.len == len {
                if let Some(prepared) = &entry.prepared[index] {
                    return Ok(Arc::clone(prepared));
                }
            }
        }
    }
    let prepared = Arc::new(PreparedTemplate::from_rgb(
        image.as_ref(),
        grayscale,
        Some(Arc::clone(&image)),
    ));
    if let Ok(mut cache) = template_cache().lock() {
        if let Some(entry) = cache.get_mut(&absolute) {
            if entry.mtime == mtime && entry.len == len {
                if let Some(existing) = &entry.prepared[index] {
                    return Ok(Arc::clone(existing));
                }
                entry.prepared[index] = Some(Arc::clone(&prepared));
                return Ok(prepared);
            }
        }
    }
    Ok(prepared)
}

#[derive(Clone)]
struct MatchImage {
    width: usize,
    height: usize,
    channels: usize,
    planes: Vec<Vec<f32>>,
}

impl MatchImage {
    fn from_rgb(image: &RgbImage, grayscale: bool) -> Self {
        let width = image.width() as usize;
        let height = image.height() as usize;
        let pixel_count = width.saturating_mul(height);
        if grayscale {
            let mut plane = Vec::with_capacity(pixel_count);
            for pixel in image.pixels() {
                // OpenCV COLOR_BGR2GRAY fixed-point coefficients.
                let value = (u32::from(pixel[0]) * 4899
                    + u32::from(pixel[1]) * 9617
                    + u32::from(pixel[2]) * 1868
                    + 8192)
                    >> 14;
                plane.push(value as f32);
            }
            Self {
                width,
                height,
                channels: 1,
                planes: vec![plane],
            }
        } else {
            let mut planes = vec![
                Vec::with_capacity(pixel_count),
                Vec::with_capacity(pixel_count),
                Vec::with_capacity(pixel_count),
            ];
            for pixel in image.pixels() {
                planes[0].push(f32::from(pixel[0]));
                planes[1].push(f32::from(pixel[1]));
                planes[2].push(f32::from(pixel[2]));
            }
            Self {
                width,
                height,
                channels: 3,
                planes,
            }
        }
    }

    fn crop(&self, x: usize, y: usize, width: usize, height: usize) -> Self {
        let mut planes = Vec::with_capacity(self.channels);
        for plane in &self.planes {
            let mut out = Vec::with_capacity(width * height);
            for row in y..y + height {
                let start = row * self.width + x;
                out.extend_from_slice(&plane[start..start + width]);
            }
            planes.push(out);
        }
        Self {
            width,
            height,
            channels: self.channels,
            planes,
        }
    }

    fn resize_box_half(&self) -> Self {
        let new_width = (self.width / 2).max(1);
        let new_height = (self.height / 2).max(1);
        let mut planes = Vec::with_capacity(self.channels);
        for plane in &self.planes {
            let mut out = vec![0.0f32; new_width * new_height];
            for y in 0..new_height {
                let sy0 = (y * 2).min(self.height - 1);
                let sy1 = (sy0 + 1).min(self.height - 1);
                for x in 0..new_width {
                    let sx0 = (x * 2).min(self.width - 1);
                    let sx1 = (sx0 + 1).min(self.width - 1);
                    let sum = plane[sy0 * self.width + sx0]
                        + plane[sy0 * self.width + sx1]
                        + plane[sy1 * self.width + sx0]
                        + plane[sy1 * self.width + sx1];
                    out[y * new_width + x] = sum / 4.0;
                }
            }
            planes.push(out);
        }
        Self {
            width: new_width,
            height: new_height,
            channels: self.channels,
            planes,
        }
    }

    fn resize_template(&self, factor: f64) -> Self {
        let new_width = ((self.width as f64 * factor).round() as usize).max(1);
        let new_height = ((self.height as f64 * factor).round() as usize).max(1);
        if new_width == self.width && new_height == self.height {
            return self.clone();
        }
        if factor < 1.0 {
            self.resize_area(new_width, new_height)
        } else {
            self.resize_bilinear(new_width, new_height)
        }
    }

    fn resize_area(&self, new_width: usize, new_height: usize) -> Self {
        let mut planes = Vec::with_capacity(self.channels);
        for plane in &self.planes {
            let mut out = vec![0.0f32; new_width * new_height];
            for y in 0..new_height {
                let start_y = y as f64 * self.height as f64 / new_height as f64;
                let end_y = (y + 1) as f64 * self.height as f64 / new_height as f64;
                let first_y = start_y.floor() as usize;
                let last_y = (end_y.ceil() as usize).min(self.height);
                for x in 0..new_width {
                    let start_x = x as f64 * self.width as f64 / new_width as f64;
                    let end_x = (x + 1) as f64 * self.width as f64 / new_width as f64;
                    let first_x = start_x.floor() as usize;
                    let last_x = (end_x.ceil() as usize).min(self.width);
                    let mut total = 0.0f64;
                    let mut weight_sum = 0.0f64;
                    for sy in first_y..last_y {
                        let wy = (end_y.min(sy as f64 + 1.0) - start_y.max(sy as f64)).max(0.0);
                        for sx in first_x..last_x {
                            let wx = (end_x.min(sx as f64 + 1.0) - start_x.max(sx as f64)).max(0.0);
                            let weight = wx * wy;
                            total += f64::from(plane[sy * self.width + sx]) * weight;
                            weight_sum += weight;
                        }
                    }
                    out[y * new_width + x] = if weight_sum > 0.0 {
                        (total / weight_sum) as f32
                    } else {
                        0.0
                    };
                }
            }
            planes.push(out);
        }
        Self {
            width: new_width,
            height: new_height,
            channels: self.channels,
            planes,
        }
    }

    fn resize_bilinear(&self, new_width: usize, new_height: usize) -> Self {
        let mut planes = Vec::with_capacity(self.channels);
        for plane in &self.planes {
            let mut out = vec![0.0f32; new_width * new_height];
            for y in 0..new_height {
                let sy = ((y as f64 + 0.5) * self.height as f64 / new_height as f64 - 0.5)
                    .clamp(0.0, (self.height - 1) as f64);
                let y0 = sy.floor() as usize;
                let y1 = (y0 + 1).min(self.height - 1);
                let fy = (sy - y0 as f64) as f32;
                for x in 0..new_width {
                    let sx = ((x as f64 + 0.5) * self.width as f64 / new_width as f64 - 0.5)
                        .clamp(0.0, (self.width - 1) as f64);
                    let x0 = sx.floor() as usize;
                    let x1 = (x0 + 1).min(self.width - 1);
                    let fx = (sx - x0 as f64) as f32;
                    let top =
                        plane[y0 * self.width + x0] * (1.0 - fx) + plane[y0 * self.width + x1] * fx;
                    let bottom =
                        plane[y1 * self.width + x0] * (1.0 - fx) + plane[y1 * self.width + x1] * fx;
                    out[y * new_width + x] = top * (1.0 - fy) + bottom * fy;
                }
            }
            planes.push(out);
        }
        Self {
            width: new_width,
            height: new_height,
            channels: self.channels,
            planes,
        }
    }
}

struct PreparedVariant {
    image: MatchImage,
    template_planes: Vec<Vec<f64>>,
    template_norm: f64,
}

impl PreparedVariant {
    fn from_match_image(image: MatchImage) -> Self {
        let template_pixels = (image.width * image.height) as f64;
        let mut template_planes: Vec<Vec<f64>> = Vec::with_capacity(image.channels);
        let mut template_norm = 0.0f64;
        for channel in 0..image.channels {
            let plane = &image.planes[channel];
            let mean = plane.iter().map(|value| f64::from(*value)).sum::<f64>() / template_pixels;
            let demeaned: Vec<f64> = plane.iter().map(|value| f64::from(*value) - mean).collect();
            template_norm += demeaned.iter().map(|value| value * value).sum::<f64>();
            template_planes.push(demeaned);
        }
        Self {
            image,
            template_planes,
            template_norm,
        }
    }
}

struct PreparedTemplateVariant {
    base: PreparedVariant,
    half: OnceLock<PreparedVariant>,
}

impl PreparedTemplateVariant {
    fn from_match_image(image: MatchImage) -> Self {
        Self {
            base: PreparedVariant::from_match_image(image),
            half: OnceLock::new(),
        }
    }

    fn half(&self) -> &PreparedVariant {
        self.half
            .get_or_init(|| PreparedVariant::from_match_image(self.base.image.resize_box_half()))
    }
}

pub struct PreparedTemplate {
    width: u32,
    height: u32,
    grayscale: bool,
    image: Option<Arc<RgbImage>>,
    base: PreparedTemplateVariant,
    scale_09: OnceLock<PreparedTemplateVariant>,
    scale_11: OnceLock<PreparedTemplateVariant>,
}

impl PreparedTemplate {
    fn from_rgb(template: &RgbImage, grayscale: bool, image: Option<Arc<RgbImage>>) -> Self {
        let width = template.width();
        let height = template.height();
        let match_image = MatchImage::from_rgb(template, grayscale);
        Self {
            width,
            height,
            grayscale,
            image,
            base: PreparedTemplateVariant::from_match_image(match_image),
            scale_09: OnceLock::new(),
            scale_11: OnceLock::new(),
        }
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn grayscale(&self) -> bool {
        self.grayscale
    }

    pub fn rgb_image(&self) -> Option<&RgbImage> {
        self.image.as_deref()
    }

    fn scale(&self, factor: f64) -> &PreparedTemplateVariant {
        let slot = if factor < 1.0 {
            &self.scale_09
        } else {
            &self.scale_11
        };
        slot.get_or_init(|| {
            PreparedTemplateVariant::from_match_image(self.base.base.image.resize_template(factor))
        })
    }
}

pub struct PreparedScreen {
    grayscale: bool,
    full: MatchImage,
    half: OnceLock<MatchImage>,
}

impl PreparedScreen {
    pub fn new(screen: &RgbImage, grayscale: bool) -> Self {
        Self {
            grayscale,
            full: MatchImage::from_rgb(screen, grayscale),
            half: OnceLock::new(),
        }
    }

    pub fn grayscale(&self) -> bool {
        self.grayscale
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.full.width as u32, self.full.height as u32)
    }

    fn half(&self) -> &MatchImage {
        self.half.get_or_init(|| self.full.resize_box_half())
    }
}

#[derive(Default)]
struct MatchScratch {
    column_sums: Vec<f64>,
    column_sq_sums: Vec<f64>,
    window_sums: Vec<f64>,
}

thread_local! {
    static MATCH_SCRATCH: RefCell<MatchScratch> = RefCell::new(MatchScratch::default());
}

fn match_full(screen: &MatchImage, tpl: &PreparedVariant) -> Option<(usize, usize, f64)> {
    let tpl_image = &tpl.image;
    if tpl_image.width == 0
        || tpl_image.height == 0
        || screen.width < tpl_image.width
        || screen.height < tpl_image.height
        || screen.channels != tpl_image.channels
    {
        return None;
    }
    let tw = tpl_image.width;
    let th = tpl_image.height;
    let sw = screen.width;
    let sh = screen.height;
    let channels = tpl_image.channels;
    let template_pixels = (tw * th) as f64;
    let template_planes = &tpl.template_planes;
    let template_norm = tpl.template_norm;

    let max_y = sh - th;
    let max_x = sw - tw;
    let block_rows = 32usize;
    let starts: Vec<usize> = (0..=max_y).step_by(block_rows).collect();
    let blocks: Vec<Option<(usize, usize, f64)>> = starts
        .par_iter()
        .map(|&start_y| {
            let end_y = (start_y + block_rows - 1).min(max_y);
            MATCH_SCRATCH.with(|cell| {
                let Ok(mut scratch) = cell.try_borrow_mut() else {
                    return None;
                };
                let MatchScratch {
                    column_sums,
                    column_sq_sums,
                    window_sums,
                } = &mut *scratch;
                column_sums.clear();
                column_sums.resize(channels * sw, 0.0);
                column_sq_sums.clear();
                column_sq_sums.resize(sw, 0.0);
                window_sums.clear();
                window_sums.resize(channels, 0.0);
                for row in start_y..start_y + th {
                    for channel in 0..channels {
                        let plane = &screen.planes[channel];
                        let src = &plane[row * sw..(row + 1) * sw];
                        let dst = &mut column_sums[channel * sw..(channel + 1) * sw];
                        for (sum, value) in dst.iter_mut().zip(src.iter()) {
                            *sum += f64::from(*value);
                        }
                    }
                    for (x, sq_sum) in column_sq_sums.iter_mut().enumerate() {
                        let mut sq = 0.0f64;
                        for channel in 0..channels {
                            let value = f64::from(screen.planes[channel][row * sw + x]);
                            sq += value * value;
                        }
                        *sq_sum += sq;
                    }
                }

                let mut best: Option<(usize, usize, f64)> = None;
                for y in start_y..=end_y {
                    for (channel, sum) in window_sums.iter_mut().enumerate() {
                        let col = &column_sums[channel * sw..(channel + 1) * sw];
                        *sum = col[0..tw].iter().sum::<f64>();
                    }
                    let mut window_sq = column_sq_sums[0..tw].iter().sum::<f64>();
                    for x in 0..=max_x {
                        if x > 0 {
                            let outgoing = x - 1;
                            let incoming = outgoing + tw;
                            for (channel, sum) in window_sums.iter_mut().enumerate() {
                                let col = &column_sums[channel * sw..(channel + 1) * sw];
                                *sum += col[incoming] - col[outgoing];
                            }
                            window_sq += column_sq_sums[incoming] - column_sq_sums[outgoing];
                        }
                        let mean_sq = window_sums
                            .iter()
                            .map(|sum| sum * sum / template_pixels)
                            .sum::<f64>();
                        let energy = (window_sq - mean_sq).max(0.0);
                        let denominator = (energy * template_norm).sqrt();
                        let score = if denominator <= 1e-12 {
                            0.0
                        } else {
                            let mut numerator = 0.0f64;
                            for (channel, tpl_plane) in template_planes.iter().enumerate() {
                                let screen_plane = &screen.planes[channel];
                                for ty in 0..th {
                                    let tpl_row = &tpl_plane[ty * tw..(ty + 1) * tw];
                                    let screen_row =
                                        &screen_plane[(y + ty) * sw + x..(y + ty) * sw + x + tw];
                                    for (t_value, s_value) in tpl_row.iter().zip(screen_row.iter())
                                    {
                                        numerator += t_value * f64::from(*s_value);
                                    }
                                }
                            }
                            numerator / denominator
                        };
                        if best.is_none_or(|(_, _, best_score)| score > best_score) {
                            best = Some((x, y, score));
                        }
                    }
                    if y < end_y {
                        for channel in 0..channels {
                            let plane = &screen.planes[channel];
                            let outgoing = &plane[y * sw..(y + 1) * sw];
                            let incoming = &plane[(y + th) * sw..(y + th + 1) * sw];
                            let dst = &mut column_sums[channel * sw..(channel + 1) * sw];
                            for (sum, (out_value, in_value)) in
                                dst.iter_mut().zip(outgoing.iter().zip(incoming.iter()))
                            {
                                *sum += f64::from(*in_value) - f64::from(*out_value);
                            }
                        }
                        for (x, sq_sum) in column_sq_sums.iter_mut().enumerate() {
                            let mut outgoing_sq = 0.0f64;
                            let mut incoming_sq = 0.0f64;
                            for channel in 0..channels {
                                let out_value = f64::from(screen.planes[channel][y * sw + x]);
                                let in_value = f64::from(screen.planes[channel][(y + th) * sw + x]);
                                outgoing_sq += out_value * out_value;
                                incoming_sq += in_value * in_value;
                            }
                            *sq_sum += incoming_sq - outgoing_sq;
                        }
                    }
                }
                best
            })
        })
        .collect();

    let mut overall: Option<(usize, usize, f64)> = None;
    for block in blocks.into_iter().flatten() {
        if overall.is_none_or(|(_, _, score)| block.2 > score) {
            overall = Some(block);
        }
    }
    overall
}

fn match_single_scale(
    screen: &PreparedScreen,
    tpl: &PreparedTemplateVariant,
    confidence: f64,
    coarse: bool,
) -> Option<(usize, usize, f64)> {
    let tpl_image = &tpl.base.image;
    if tpl_image.width == 0
        || tpl_image.height == 0
        || screen.full.width < tpl_image.width
        || screen.full.height < tpl_image.height
    {
        return None;
    }
    if coarse && screen.full.width * screen.full.height > COARSE_AREA_LIMIT {
        let small_screen = screen.half();
        let small_tpl = tpl.half();
        let small_tpl_image = &small_tpl.image;
        if small_screen.width >= small_tpl_image.width
            && small_screen.height >= small_tpl_image.height
        {
            if let Some((sx, sy, score)) = match_full(small_screen, small_tpl) {
                if score >= confidence - COARSE_GATE_OFFSET {
                    let cx = (sx as f64 / 0.5) as i64;
                    let cy = (sy as f64 / 0.5) as i64;
                    let screen_w = screen.full.width as i64;
                    let screen_h = screen.full.height as i64;
                    let tpl_w = tpl_image.width as i64;
                    let tpl_h = tpl_image.height as i64;
                    let x0 = (cx - COARSE_PAD).max(0);
                    let y0 = (cy - COARSE_PAD).max(0);
                    let x1 = (cx + tpl_w + COARSE_PAD).min(screen_w);
                    let y1 = (cy + tpl_h + COARSE_PAD).min(screen_h);
                    let crop_w = (x1 - x0).max(0) as usize;
                    let crop_h = (y1 - y0).max(0) as usize;
                    if crop_w >= tpl_image.width && crop_h >= tpl_image.height {
                        let crop = screen.full.crop(x0 as usize, y0 as usize, crop_w, crop_h);
                        if let Some((rx, ry, refined)) = match_full(&crop, &tpl.base) {
                            if refined >= confidence {
                                return Some((x0 as usize + rx, y0 as usize + ry, refined));
                            }
                        }
                    }
                    // PORT NOTE: Short-circuit a failed refine instead of
                    // retrying the full-resolution screen.
                    return None;
                }
            }
        }
    }
    match_full(&screen.full, &tpl.base).filter(|(_, _, score)| *score >= confidence)
}

pub fn find_template_prepared(
    screen: &PreparedScreen,
    template: &PreparedTemplate,
    confidence: f64,
    multi_scale: bool,
) -> Option<(f64, [i32; 2])> {
    if template.width == 0
        || template.height == 0
        || screen.full.width < template.width as usize
        || screen.full.height < template.height as usize
    {
        return None;
    }
    if multi_scale {
        if let Some((x, y, score)) = match_single_scale(screen, &template.base, confidence, true) {
            return Some((score, [x as i32, y as i32]));
        }
        let mut best: Option<(usize, usize, f64)> = None;
        for factor in MULTI_SCALE_FACTORS {
            let resized = template.scale(factor);
            if let Some((x, y, score)) = match_single_scale(screen, resized, confidence, true) {
                if best.is_none_or(|(_, _, best_score)| score > best_score) {
                    best = Some((x, y, score));
                }
            }
        }
        return best.map(|(x, y, score)| (score, [x as i32, y as i32]));
    }
    match_single_scale(screen, &template.base, confidence, true)
        .map(|(x, y, score)| (score, [x as i32, y as i32]))
}

pub fn find_template(
    screen: &RgbImage,
    template: &RgbImage,
    confidence: f64,
    grayscale: bool,
    multi_scale: bool,
) -> Option<(f64, [i32; 2])> {
    if template.width() == 0
        || template.height() == 0
        || screen.width() < template.width()
        || screen.height() < template.height()
    {
        return None;
    }
    let prepared_screen = PreparedScreen::new(screen, grayscale);
    let prepared_template = PreparedTemplate::from_rgb(template, grayscale, None);
    find_template_prepared(
        &prepared_screen,
        &prepared_template,
        confidence,
        multi_scale,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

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

    fn to_rgb(image: &MatchImage) -> RgbImage {
        let mut out = RgbImage::new(image.width as u32, image.height as u32);
        for y in 0..image.height {
            for x in 0..image.width {
                let index = y * image.width + x;
                let red = image.planes[0][index].round().clamp(0.0, 255.0) as u8;
                let green = image.planes[1][index].round().clamp(0.0, 255.0) as u8;
                let blue = image.planes[2][index].round().clamp(0.0, 255.0) as u8;
                out.put_pixel(x as u32, y as u32, Rgb([red, green, blue]));
            }
        }
        out
    }

    fn scene_with_patch() -> (RgbImage, RgbImage) {
        let scene = noise_image(400, 300, 1234);
        let patch = image::imageops::crop_imm(&scene, 200, 100, 40, 40).to_image();
        (scene, patch)
    }

    fn resize_scene(image: &RgbImage, width: u32, height: u32, area: bool) -> RgbImage {
        let converted = MatchImage::from_rgb(image, false);
        let resized = if area {
            converted.resize_area(width as usize, height as usize)
        } else {
            converted.resize_bilinear(width as usize, height as usize)
        };
        to_rgb(&resized)
    }

    #[test]
    fn same_scale_match_is_found() {
        let (scene, patch) = scene_with_patch();
        let found = find_template(&scene, &patch, 0.8, true, false).expect("match");
        assert_eq!(found.1, [200, 100]);
        assert!(found.0 >= 0.8, "score {}", found.0);
    }

    #[test]
    fn grayscale_disabled_matches_too() {
        let (scene, patch) = scene_with_patch();
        let found = find_template(&scene, &patch, 0.8, false, false).expect("match");
        assert_eq!(found.1, [200, 100]);
        assert!(found.0 >= 0.8, "score {}", found.0);
    }

    #[test]
    fn larger_scene_needs_multi_scale() {
        let (scene, patch) = scene_with_patch();
        let big_scene = resize_scene(&scene, 440, 330, false);
        assert!(find_template(&big_scene, &patch, 0.8, true, false).is_none());
        let found = find_template(&big_scene, &patch, 0.8, true, true).expect("multi-scale match");
        assert!((found.1[0] - 220).abs() <= 2, "x {}", found.1[0]);
        assert!((found.1[1] - 110).abs() <= 2, "y {}", found.1[1]);
        assert!(found.0 >= 0.8, "score {}", found.0);
    }

    #[test]
    fn smaller_scene_needs_multi_scale() {
        let (scene, patch) = scene_with_patch();
        let small_scene = resize_scene(&scene, 360, 270, true);
        assert!(find_template(&small_scene, &patch, 0.8, true, false).is_none());
        let found =
            find_template(&small_scene, &patch, 0.8, true, true).expect("multi-scale match");
        assert!((found.1[0] - 180).abs() <= 2, "x {}", found.1[0]);
        assert!((found.1[1] - 90).abs() <= 2, "y {}", found.1[1]);
        assert!(found.0 >= 0.8, "score {}", found.0);
    }

    #[test]
    fn coarse_path_finds_match_on_large_screen() {
        let scene = noise_image(800, 600, 4321);
        let patch = image::imageops::crop_imm(&scene, 400, 300, 40, 40).to_image();
        let found = find_template(&scene, &patch, 0.8, true, false).expect("coarse match");
        assert_eq!(found.1, [400, 300]);
        assert!(found.0 >= 0.8, "score {}", found.0);
    }

    #[test]
    fn confidence_is_inclusive() {
        let (scene, patch) = scene_with_patch();
        let found = find_template(&scene, &patch, 0.8, true, false).expect("match");
        assert!(find_template(&scene, &patch, found.0, true, false).is_some());
        assert!(find_template(&scene, &patch, found.0 + 1e-6, true, false).is_none());
    }

    #[test]
    fn template_larger_than_screen_is_rejected() {
        let scene = noise_image(20, 20, 7);
        let template = noise_image(21, 10, 8);
        assert!(find_template(&scene, &template, 0.0, true, false).is_none());
    }

    #[test]
    fn unrelated_template_does_not_match() {
        let scene = noise_image(200, 200, 11);
        let template = noise_image(30, 30, 12);
        assert!(find_template(&scene, &template, 0.85, true, true).is_none());
    }

    #[test]
    fn flat_images_do_not_divide_by_zero() {
        let scene = RgbImage::from_pixel(100, 100, Rgb([10, 20, 30]));
        let template = RgbImage::from_pixel(10, 10, Rgb([10, 20, 30]));
        let found = find_template(&scene, &template, 0.0, true, false);
        assert_eq!(found.map(|value| value.1), Some([0, 0]));
        assert_eq!(found.map(|value| value.0), Some(0.0));
    }

    static CACHE_TEST_LOCK: Mutex<()> = Mutex::new(());

    fn temp_template_dir(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mimic-matcher-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn load_template_caches_by_path_and_mtime() {
        let _guard = CACHE_TEST_LOCK.lock().expect("cache test lock");
        let dir = temp_template_dir("load-cache");
        let path = dir.join("template.png");
        noise_image(8, 8, 3).save(&path).expect("save template");
        clear_template_cache();
        let first = load_template(&path).expect("first load");
        let second = load_template(&path).expect("second load");
        assert_eq!(first.as_raw(), second.as_raw());
        assert_eq!(first.dimensions(), (8, 8));
        let _ = std::fs::remove_dir_all(&dir);
        clear_template_cache();
    }

    #[test]
    fn prepared_template_cache_reuses_and_invalidates() {
        let _guard = CACHE_TEST_LOCK.lock().expect("cache test lock");
        let dir = temp_template_dir("prepared-cache");
        let path = dir.join("template.png");
        noise_image(8, 8, 3).save(&path).expect("save template");
        clear_template_cache();
        let first = load_prepared_template(&path, true).expect("first prepared load");
        let second = load_prepared_template(&path, true).expect("second prepared load");
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(first.dimensions(), (8, 8));
        let first_image = load_template_arc(&path).expect("first image load");
        noise_image(16, 16, 4)
            .save(&path)
            .expect("overwrite template");
        let third = load_prepared_template(&path, true).expect("third prepared load");
        assert!(!Arc::ptr_eq(&first, &third));
        assert_eq!(third.dimensions(), (16, 16));
        let second_image = load_template_arc(&path).expect("second image load");
        assert_eq!(second_image.dimensions(), (16, 16));
        assert!(!Arc::ptr_eq(&first_image, &second_image));
        let _ = std::fs::remove_dir_all(&dir);
        clear_template_cache();
    }

    #[test]
    fn prepared_template_cache_separates_grayscale_flags() {
        let _guard = CACHE_TEST_LOCK.lock().expect("cache test lock");
        let dir = temp_template_dir("prepared-grayscale");
        let path = dir.join("template.png");
        noise_image(8, 8, 5).save(&path).expect("save template");
        clear_template_cache();
        let gray = load_prepared_template(&path, true).expect("gray load");
        let color = load_prepared_template(&path, false).expect("color load");
        assert!(gray.grayscale());
        assert!(!color.grayscale());
        assert!(!Arc::ptr_eq(&gray, &color));
        assert_eq!(gray.dimensions(), color.dimensions());
        let gray_again = load_prepared_template(&path, true).expect("gray reload");
        assert!(Arc::ptr_eq(&gray, &gray_again));
        let _ = std::fs::remove_dir_all(&dir);
        clear_template_cache();
    }

    #[test]
    fn prepared_api_matches_find_template() {
        let (scene, patch) = scene_with_patch();
        for grayscale in [true, false] {
            for multi_scale in [true, false] {
                let direct = find_template(&scene, &patch, 0.8, grayscale, multi_scale);
                let prepared_screen = PreparedScreen::new(&scene, grayscale);
                let prepared_template = PreparedTemplate::from_rgb(&patch, grayscale, None);
                let prepared =
                    find_template_prepared(&prepared_screen, &prepared_template, 0.8, multi_scale);
                assert_eq!(
                    direct.map(|(score, pos)| (score.to_bits(), pos)),
                    prepared.map(|(score, pos)| (score.to_bits(), pos))
                );
            }
        }
        let big_scene = noise_image(800, 600, 4321);
        let big_patch = image::imageops::crop_imm(&big_scene, 400, 300, 40, 40).to_image();
        for grayscale in [true, false] {
            for multi_scale in [true, false] {
                let direct = find_template(&big_scene, &big_patch, 0.8, grayscale, multi_scale);
                let prepared_screen = PreparedScreen::new(&big_scene, grayscale);
                let prepared_template = PreparedTemplate::from_rgb(&big_patch, grayscale, None);
                let prepared =
                    find_template_prepared(&prepared_screen, &prepared_template, 0.8, multi_scale);
                assert_eq!(
                    direct.map(|(score, pos)| (score.to_bits(), pos)),
                    prepared.map(|(score, pos)| (score.to_bits(), pos))
                );
            }
        }
    }
}
