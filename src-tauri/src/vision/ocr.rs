//! Optional Tesseract CLI OCR integration.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use image::{GrayImage, RgbImage};
use regex::RegexBuilder;

const UPSCALE_WIDTH_THRESHOLD: u32 = 400;
const UPSCALE_FACTOR: f64 = 1.5;

#[derive(Debug, Clone)]
pub struct OcrWord {
    pub text: String,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone)]
pub struct OcrWords {
    pub words: Vec<OcrWord>,
    pub scale: f64,
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn create() -> Result<Self, String> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("mimic-ocr-{}-{}", std::process::id(), sequence));
        std::fs::create_dir_all(&path).map_err(|error| error.to_string())?;
        Ok(Self { path })
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn to_grayscale(image: &RgbImage) -> GrayImage {
    let mut gray = GrayImage::new(image.width(), image.height());
    for (source, target) in image.pixels().zip(gray.pixels_mut()) {
        // OpenCV COLOR_BGR2GRAY fixed-point coefficients.
        let value = (u32::from(source[0]) * 4899
            + u32::from(source[1]) * 9617
            + u32::from(source[2]) * 1868
            + 8192)
            >> 14;
        *target = image::Luma([value as u8]);
    }
    gray
}

fn preprocess(image: &RgbImage, upscale: bool) -> (GrayImage, f64) {
    let gray = to_grayscale(image);
    if upscale && gray.width() < UPSCALE_WIDTH_THRESHOLD {
        let new_width = ((gray.width() as f64 * UPSCALE_FACTOR).round() as u32).max(1);
        let new_height = ((gray.height() as f64 * UPSCALE_FACTOR).round() as u32).max(1);
        let resized = image::imageops::resize(
            &gray,
            new_width,
            new_height,
            image::imageops::FilterType::CatmullRom,
        );
        (resized, UPSCALE_FACTOR)
    } else {
        (gray, 1.0)
    }
}

fn write_input(dir: &TempDir, gray: &GrayImage) -> Result<PathBuf, String> {
    let path = dir.path.join("input.png");
    gray.save(&path).map_err(|error| error.to_string())?;
    Ok(path)
}

fn run_tesseract(input: &Path, output_base: &Path, mode: &str) -> Result<String, String> {
    let output = Command::new("tesseract")
        .arg(input)
        .arg(output_base)
        .arg("-c")
        .arg("tessedit_create_tsv=1")
        .arg(mode)
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let status = output
            .status
            .code()
            .map(|code| code.to_string())
            .unwrap_or_else(|| "unknown".to_string());
        if stderr.is_empty() {
            return Err(format!("tesseract exited with status {status}."));
        }
        return Err(format!("tesseract exited with status {status}: {stderr}"));
    }
    let mut path = output_base.as_os_str().to_os_string();
    path.push(format!(".{mode}"));
    std::fs::read_to_string(PathBuf::from(path)).map_err(|error| error.to_string())
}

fn run_tesseract_text(input: &Path, output_base: &Path) -> Result<String, String> {
    let output = Command::new("tesseract")
        .arg(input)
        .arg(output_base)
        .arg("txt")
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let status = output
            .status
            .code()
            .map(|code| code.to_string())
            .unwrap_or_else(|| "unknown".to_string());
        if stderr.is_empty() {
            return Err(format!("tesseract exited with status {status}."));
        }
        return Err(format!("tesseract exited with status {status}: {stderr}"));
    }
    let mut path = output_base.as_os_str().to_os_string();
    path.push(".txt");
    std::fs::read_to_string(PathBuf::from(path)).map_err(|error| error.to_string())
}

fn parse_tsv(content: &str) -> Vec<OcrWord> {
    let mut words = Vec::new();
    for line in content.lines().skip(1) {
        let fields: Vec<&str> = line.splitn(12, '\t').collect();
        if fields.len() < 12 {
            continue;
        }
        let text = fields[11].trim();
        if text.is_empty() {
            continue;
        }
        let left = fields[6].parse::<i32>().unwrap_or(0);
        let top = fields[7].parse::<i32>().unwrap_or(0);
        let width = fields[8].parse::<i32>().unwrap_or(0);
        let height = fields[9].parse::<i32>().unwrap_or(0);
        words.push(OcrWord {
            text: text.to_string(),
            left,
            top,
            width,
            height,
        });
    }
    words
}

/// Run OCR and return TSV words. Coordinates are in the preprocessed image
/// space; divide by `scale` to map back to `image` pixels.
pub fn ocr_words(image: &RgbImage, upscale: bool) -> Result<OcrWords, String> {
    let (gray, scale) = preprocess(image, upscale);
    let dir = TempDir::create()?;
    let input = write_input(&dir, &gray)?;
    let output_base = dir.path.join("output");
    let content = run_tesseract(&input, &output_base, "tsv")?;
    Ok(OcrWords {
        words: parse_tsv(&content),
        scale,
    })
}

/// Run plain-text OCR (conditions and `capture_text`).
pub fn ocr_text(image: &RgbImage) -> Result<String, String> {
    let (gray, _scale) = preprocess(image, true);
    let dir = TempDir::create()?;
    let input = write_input(&dir, &gray)?;
    let output_base = dir.path.join("output");
    run_tesseract_text(&input, &output_base)
}

/// Match one OCR word against `target_text`.
///
/// Plain text uses bidirectional case-insensitive substring matching. Regex
/// mode is case-insensitive. Invalid regex returns `Err("Invalid regex: ...")`.
pub fn word_matches(word: &str, target_text: &str, regex: bool) -> Result<bool, String> {
    if regex {
        let compiled = compile_regex(target_text)?;
        Ok(compiled.is_match(word))
    } else {
        let word_lower = word.to_lowercase();
        let target_lower = target_text.to_lowercase();
        Ok(target_lower.contains(&word_lower) || word_lower.contains(&target_lower))
    }
}

/// Compile a case-insensitive trigger regex.
pub fn compile_regex(pattern: &str) -> Result<regex::Regex, String> {
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .map_err(|error| format!("Invalid regex: {error}"))
}

pub fn find_text(image: &RgbImage, target_text: &str, regex: bool) -> Result<bool, String> {
    let target = target_text.trim();
    if target.is_empty() {
        return Ok(false);
    }
    let pattern = if regex {
        // Validate before invoking tesseract so an invalid pattern is reported
        // even when OCR is unavailable.
        Some(
            RegexBuilder::new(target)
                .case_insensitive(true)
                .build()
                .map_err(|_| format!("Invalid regex: {target}"))?,
        )
    } else {
        None
    };
    let data = ocr_words(image, true).map_err(|reason| format!("OCR failed: {reason}"))?;
    for word in &data.words {
        let text = word.text.trim();
        if text.is_empty() {
            continue;
        }
        let hit = match &pattern {
            Some(pattern) => pattern.is_match(text),
            None => {
                let word_lower = text.to_lowercase();
                let target_lower = target.to_lowercase();
                target_lower.contains(&word_lower) || word_lower.contains(&target_lower)
            }
        };
        if hit {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn plain_text_match_is_bidirectional_and_case_insensitive() {
        assert!(word_matches("Hello", "ell", false).expect("match"));
        assert!(word_matches("He", "hello", false).expect("match"));
        assert!(word_matches("WORLD", "world", false).expect("match"));
        assert!(!word_matches("foo", "bar", false).expect("match"));
        // An empty word is a substring of any target; callers skip empty
        // OCR tokens before calling this helper.
        assert!(word_matches("", "anything", false).expect("match"));
    }

    #[test]
    fn regex_match_is_case_insensitive() {
        assert!(word_matches("abc123", r"^ABC\d+$", true).expect("match"));
        assert!(!word_matches("abc", r"^XYZ$", true).expect("match"));
    }

    #[test]
    fn invalid_regex_reports_error() {
        let error = word_matches("abc", "(", true).expect_err("invalid regex");
        assert!(error.starts_with("Invalid regex:"), "{error}");
        let error = compile_regex("[").expect_err("invalid regex");
        assert!(error.starts_with("Invalid regex:"), "{error}");
    }

    #[test]
    fn parses_tsv_words_and_skips_empty_text() {
        let content = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
5\t1\t1\t1\t1\t1\t10\t20\t30\t40\t95\tHello\n\
5\t1\t1\t1\t1\t2\t50\t20\t10\t10\t90\t \n\
4\t1\t1\t1\t1\t0\t0\t0\t100\t50\t-1\t\n";
        let words = parse_tsv(content);
        assert_eq!(words.len(), 1);
        assert_eq!(words[0].text, "Hello");
        assert_eq!(
            (words[0].left, words[0].top, words[0].width, words[0].height),
            (10, 20, 30, 40)
        );
    }

    #[test]
    fn grayscale_matches_opencv_coefficients() {
        let mut image = RgbImage::new(3, 1);
        image.put_pixel(0, 0, Rgb([255, 0, 0]));
        image.put_pixel(1, 0, Rgb([0, 255, 0]));
        image.put_pixel(2, 0, Rgb([0, 0, 255]));
        let gray = to_grayscale(&image);
        assert_eq!(gray.get_pixel(0, 0)[0], 76);
        assert_eq!(gray.get_pixel(1, 0)[0], 150);
        assert_eq!(gray.get_pixel(2, 0)[0], 29);
    }

    #[test]
    fn narrow_images_upscale_by_one_and_a_half() {
        let narrow = RgbImage::new(100, 50);
        let (gray, scale) = preprocess(&narrow, true);
        assert_eq!((gray.width(), gray.height()), (150, 75));
        assert_eq!(scale, 1.5);

        let wide = RgbImage::new(400, 50);
        let (gray, scale) = preprocess(&wide, true);
        assert_eq!((gray.width(), gray.height()), (400, 50));
        assert_eq!(scale, 1.0);

        let (gray, scale) = preprocess(&narrow, false);
        assert_eq!((gray.width(), gray.height()), (100, 50));
        assert_eq!(scale, 1.0);
    }
}
