use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use image::{RgbImage, imageops};
use tauri::{AppHandle, Emitter, State};

use crate::app_state::{AppState, UndoSnapshot};
use crate::error::{ApiError, CmdResult};
use crate::models::constants::FULL_MONITOR_TARGET;
use crate::models::ipc::{
    AppSnapshot, MatchResult, OverlayPayload, RegionCaptureResult, RegionPurpose, TargetOption,
    TargetStatus, VisualizerFrames, WindowInfo,
};
use crate::models::profile::Macro;
use crate::paths;
use crate::vision::capture::{self, CapturedFrame};
use crate::vision::{matcher, ocr, overlays, targets, visualizer};

#[tauri::command(rename_all = "snake_case")]
pub fn list_windows() -> CmdResult<Vec<String>> {
    Ok(targets::list_windows())
}

#[tauri::command(rename_all = "snake_case")]
pub fn list_windows_detailed() -> CmdResult<Vec<WindowInfo>> {
    Ok(targets::list_windows_detailed())
}

#[tauri::command(rename_all = "snake_case")]
pub fn list_targets() -> CmdResult<Vec<TargetOption>> {
    Ok(targets::list_targets())
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_target_status(target: String) -> CmdResult<TargetStatus> {
    let reason = targets::check_target_ready(&target);
    let ok = reason.is_none();
    Ok(TargetStatus {
        ok,
        label: if ok {
            "target found".to_string()
        } else {
            "target not found".to_string()
        },
        reason,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_window_origin(target: String) -> CmdResult<Option<[i32; 2]>> {
    Ok(targets::get_window_origin(&target))
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_window_client_size(target: String) -> CmdResult<Option<[u32; 2]>> {
    Ok(targets::get_window_client_size(&target))
}

fn find_macro(state: &AppState, profile_name: &str, macro_name: &str) -> CmdResult<Macro> {
    let state_file = state
        .state
        .lock()
        .map_err(|_| ApiError::other("state lock poisoned"))?;
    let profile = state_file
        .profiles
        .iter()
        .find(|profile| profile.name == profile_name)
        .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?;
    profile
        .macros
        .iter()
        .find(|macro_def| macro_def.name == macro_name)
        .cloned()
        .ok_or_else(|| ApiError::not_found(format!("Macro '{macro_name}' not found.")))
}

fn encode_png_base64(image: &RgbImage) -> Option<String> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    image.write_to(&mut cursor, image::ImageFormat::Png).ok()?;
    Some(base64::engine::general_purpose::STANDARD.encode(cursor.into_inner()))
}

fn crop_view(view: &RgbImage, rect: [i32; 4]) -> Option<RgbImage> {
    let width = view.width() as i64;
    let height = view.height() as i64;
    let [x, y, w, h] = rect;
    let x0 = (x as i64).max(0);
    let y0 = (y as i64).max(0);
    let x1 = (x as i64 + w as i64).min(width);
    let y1 = (y as i64 + h as i64).min(height);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some(
        imageops::crop_imm(
            view,
            x0 as u32,
            y0 as u32,
            (x1 - x0) as u32,
            (y1 - y0) as u32,
        )
        .to_image(),
    )
}

fn run_test_match(
    macro_def: &Macro,
    capture: Arc<crate::vision::CaptureCache>,
    grayscale: bool,
    multi_scale: bool,
) -> MatchResult {
    let trigger = &macro_def.trigger;
    let mut result = MatchResult {
        mode: trigger.mode.clone(),
        found: false,
        confidence: 0.0,
        position: None,
        crop_png_base64: None,
        template_png_base64: None,
        error: None,
    };
    if trigger.mode == "delay" {
        result.found = true;
        result.error = Some("Delay triggers always fire.".to_string());
        return result;
    }

    let target = trigger.target_window.trim();
    let frame: Arc<CapturedFrame> = match capture.get_frame(target) {
        Some(frame) => frame,
        None => {
            if targets::is_window_target(target) && targets::resolve_window_handle(target).is_none()
            {
                result.error = Some(format!("Target window '{target}' is not open."));
                return result;
            }
            match capture::capture_target(target) {
                Ok(frame) => Arc::new(frame),
                Err(reason) => {
                    result.error = Some(format!("Capture failed: {reason}"));
                    return result;
                }
            }
        }
    };

    let (region, base) = capture::resolve_trigger_region(&frame, trigger);
    let Some(view) = capture::crop_frame(&frame, region) else {
        result.error = Some("Capture failed: search region is empty.".to_string());
        return result;
    };
    let view: &RgbImage = view.as_ref();

    if trigger.mode == "image" || trigger.mode == "image_absent" {
        let template_paths = trigger.all_template_refs();
        if template_paths.is_empty() {
            result.error = Some("No template image configured.".to_string());
            return result;
        }
        let prepared_screen = matcher::PreparedScreen::new(view, grayscale);
        type TemplateMatchCandidate = ((f64, [i32; 2]), Arc<matcher::PreparedTemplate>);
        let mut best: Option<TemplateMatchCandidate> = None;
        for path in template_paths {
            let Ok(template) = matcher::load_prepared_template(&paths::abs_path(path), grayscale)
            else {
                continue;
            };
            let Some(found) =
                matcher::find_template_prepared(&prepared_screen, &template, 0.0, multi_scale)
            else {
                continue;
            };
            if best
                .as_ref()
                .is_none_or(|(best_match, _)| found.0 > best_match.0)
            {
                best = Some((found, template));
            }
        }
        let Some(((score, position), template)) = best else {
            result.error = Some("Template could not be matched.".to_string());
            return result;
        };
        let (tw, th) = template.dimensions();
        let tw = tw as i32;
        let th = th as i32;
        let x = position[0];
        let y = position[1];
        result.confidence = score;
        result.found = score >= trigger.confidence;
        result.template_png_base64 = template.rgb_image().and_then(encode_png_base64);
        result.position = Some([base[0] + x + tw / 2, base[1] + y + th / 2]);
        let pad = 30;
        let crop_rect = [
            x - pad,
            y - pad,
            (tw + pad * 2).max(1),
            (th + pad * 2).max(1),
        ];
        result.crop_png_base64 = crop_view(view, crop_rect)
            .as_ref()
            .and_then(encode_png_base64);
        return result;
    }

    // text / text_absent
    let target_text = trigger.target_text.trim().to_string();
    if target_text.is_empty() {
        result.error = Some("No text configured.".to_string());
        return result;
    }
    // PORT NOTE: Test Match OCRs the grayscale view without the 1.5x upscale
    // used by the worker.
    let data = match ocr::ocr_words(view, false) {
        Ok(data) => data,
        Err(reason) => {
            result.error = Some(format!("OCR failed: {reason}"));
            return result;
        }
    };
    let pattern = if trigger.regex {
        match ocr::compile_regex(&target_text) {
            Ok(pattern) => Some(pattern),
            Err(error) => {
                result.error = Some(format!("Invalid regex: {error}"));
                return result;
            }
        }
    } else {
        None
    };
    let target_lower = target_text.to_lowercase();
    for word in &data.words {
        let text = word.text.trim();
        if text.is_empty() {
            continue;
        }
        let hit = match &pattern {
            Some(pattern) => pattern.is_match(text),
            None => {
                let word_lower = text.to_lowercase();
                target_lower.contains(&word_lower) || word_lower.contains(&target_lower)
            }
        };
        if hit {
            result.found = true;
            result.confidence = 1.0;
            result.position = Some([
                base[0] + word.left + word.width / 2,
                base[1] + word.top + word.height / 2,
            ]);
            break;
        }
    }
    if trigger.mode == "text_absent" {
        result.found = !result.found;
    }
    if result.error.is_none() && !result.found && trigger.mode == "text" {
        result.error = Some("Text not found on screen.".to_string());
    }
    result
}

#[tauri::command(rename_all = "snake_case")]
pub async fn test_match(
    state: State<'_, AppState>,
    profile_name: String,
    macro_name: String,
) -> CmdResult<MatchResult> {
    let macro_def = find_macro(&state, &profile_name, &macro_name)?;
    let capture = Arc::clone(&state.capture);
    let (grayscale, multi_scale) = state
        .settings
        .lock()
        .map(|settings| (settings.grayscale_matching, settings.multi_scale_matching))
        .unwrap_or((true, true));
    tauri::async_runtime::spawn_blocking(move || {
        run_test_match(&macro_def, capture, grayscale, multi_scale)
    })
    .await
    .map_err(|error| ApiError::other(error.to_string()))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn health_check(
    state: State<'_, AppState>,
    profile_name: String,
    macro_name: String,
) -> CmdResult<Vec<String>> {
    let macro_def = find_macro(&state, &profile_name, &macro_name)?;
    let base_dir = state.storage.base_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::vision::health_check_macro(&macro_def, &base_dir)
    })
    .await
    .map_err(|error| ApiError::other(error.to_string()))
}

async fn run_picker(
    state: &State<'_, AppState>,
    app: &AppHandle,
    mode: &str,
    background: Option<(Arc<RgbImage>, String)>,
) -> CmdResult<(u64, Option<OverlayPayload>)> {
    let (request_id, receiver) = state
        .overlays
        .lock()
        .map_err(|_| ApiError::other("overlay lock poisoned"))?
        .register();
    if let Some((image, data_url)) = background {
        if let Ok(mut registry) = state.overlays.lock() {
            registry.set_background(request_id, image, data_url);
        }
    }
    let label = format!("overlay-{mode}-{request_id}");
    if let Err(error) = overlays::create_overlay_window(app, &label, mode, Some(request_id), false)
    {
        if let Ok(mut registry) = state.overlays.lock() {
            registry.cancel(request_id);
        }
        return Err(ApiError::other(error));
    }
    let app_wait = app.clone();
    let label_wait = label.clone();
    let payload = tauri::async_runtime::spawn_blocking(move || {
        overlays::wait_for_overlay(&app_wait, &label_wait, receiver)
    })
    .await
    .map_err(|error| ApiError::other(error.to_string()))?;
    overlays::close_overlay(app, &label);
    if let Ok(mut registry) = state.overlays.lock() {
        registry.cancel(request_id);
    }
    Ok((request_id, payload.filter(|payload| !payload.cancelled)))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn pick_window_interactive(
    state: State<'_, AppState>,
    app: AppHandle,
) -> CmdResult<Option<String>> {
    let _hider = overlays::MainWindowHider::new(&app);
    let (request_id, payload) = run_picker(&state, &app, "window", None).await?;
    if let Ok(mut registry) = state.overlays.lock() {
        registry.clear_background(request_id);
    }
    let Some(payload) = payload else {
        return Ok(None);
    };
    // PORT NOTE: give the destroyed overlay window time to leave the desktop
    // before asking which third-party window is under the picked point.
    tauri::async_runtime::spawn_blocking(|| std::thread::sleep(Duration::from_millis(80)))
        .await
        .map_err(|error| ApiError::other(error.to_string()))?;
    let Some(hwnd) = targets::window_at_point(payload.x, payload.y) else {
        return Ok(None);
    };
    let title = targets::window_title(hwnd);
    if title.is_empty() {
        return Ok(None);
    }
    Ok(Some(title))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn pick_point_interactive(
    state: State<'_, AppState>,
    app: AppHandle,
) -> CmdResult<Option<[i32; 2]>> {
    let _hider = overlays::MainWindowHider::new(&app);
    let (request_id, payload) = run_picker(&state, &app, "point", None).await?;
    if let Ok(mut registry) = state.overlays.lock() {
        registry.clear_background(request_id);
    }
    let Some(payload) = payload else {
        return Ok(None);
    };
    Ok(Some([payload.x, payload.y]))
}

fn emit_profiles_changed(state: &AppState, app: &AppHandle) {
    let snapshot = state.state.lock().ok().map(|state_file| AppSnapshot {
        active_profile: state_file.active_profile.clone(),
        state: state_file.clone(),
        dirty: state.is_dirty(),
    });
    if let Some(snapshot) = snapshot {
        let _ = app.emit("profiles-changed", snapshot);
    }
}

fn emit_log(state: &AppState, app: &AppHandle, message: String, macro_name: Option<String>) {
    let entry = crate::logging::log(state, message, macro_name);
    let _ = app.emit("log-entry", entry);
}

#[tauri::command(rename_all = "snake_case")]
pub async fn pick_region_interactive(
    state: State<'_, AppState>,
    app: AppHandle,
    profile_name: String,
    macro_name: String,
    purpose: RegionPurpose,
) -> CmdResult<Option<RegionCaptureResult>> {
    let macro_def = find_macro(&state, &profile_name, &macro_name)?;
    let _hider = overlays::MainWindowHider::new(&app);
    // PORT NOTE: capture the virtual screen before opening the picker so the
    // overlay can paint the frozen desktop as its background. This also makes
    // the crop independent of transparent webview compositing.
    let frame =
        tauri::async_runtime::spawn_blocking(|| capture::capture_target(FULL_MONITOR_TARGET))
            .await
            .map_err(|error| ApiError::other(error.to_string()))?
            .map_err(ApiError::other)?;
    let data_url = encode_png_base64(&frame.image)
        .ok_or_else(|| ApiError::other("Could not encode region picker background.".to_string()))?;
    let (request_id, payload) = run_picker(
        &state,
        &app,
        "region",
        Some((Arc::clone(&frame.image), data_url)),
    )
    .await?;
    if let Ok(mut registry) = state.overlays.lock() {
        registry.take_background(request_id);
    }
    let Some(payload) = payload else {
        return Ok(None);
    };
    let width = payload.width.unwrap_or(0) as i32;
    let height = payload.height.unwrap_or(0) as i32;
    if width < 5 || height < 5 {
        return Ok(None);
    }
    let abs_rect = [payload.x, payload.y, width, height];
    let frame_rect = [
        abs_rect[0] - frame.origin[0],
        abs_rect[1] - frame.origin[1],
        width,
        height,
    ];
    let Some(cropped) = capture::crop_frame(&frame, frame_rect) else {
        return Ok(None);
    };

    let target = targets::monitor_stable_from_display(macro_def.trigger.target_window.trim());
    let mut stored_rect = abs_rect;
    let mut window_size = macro_def.trigger.window_size;
    if targets::is_window_target(&target) {
        if let Some((cx, cy, cw, ch)) =
            targets::resolve_window_handle(&target).and_then(targets::client_geometry)
        {
            stored_rect = [
                (abs_rect[0] - cx).max(0),
                (abs_rect[1] - cy).max(0),
                width,
                height,
            ];
            window_size = Some([cw, ch]);
        }
    } else if targets::is_monitor_target(&target) && target != FULL_MONITOR_TARGET {
        if let Some([mx, my, _, _]) = targets::monitor_rect(&target) {
            stored_rect = [
                (abs_rect[0] - mx).max(0),
                (abs_rect[1] - my).max(0),
                width,
                height,
            ];
        }
    }

    let dir = paths::profile_asset_dir(&profile_name);
    std::fs::create_dir_all(&dir).map_err(ApiError::from)?;
    let prefix = match purpose {
        RegionPurpose::Trigger => macro_name.replace(' ', "_"),
        RegionPurpose::ExtraTemplate => "extra".to_string(),
    };
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    let filename = format!("{prefix}_{millis}.png");
    let save_path = paths::unique_path(&dir, &filename);
    cropped
        .save(&save_path)
        .map_err(|error| ApiError::io(error.to_string()))?;
    let rel = paths::rel_path(&save_path);
    let template_name = match purpose {
        RegionPurpose::Trigger => macro_name.clone(),
        RegionPurpose::ExtraTemplate => save_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("extra.png")
            .to_string(),
    };

    let updated_macro = {
        let mut state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let snapshot_state = state_file.clone();
        let snapshot_active = snapshot_state.active_profile.clone();
        let profile = state_file
            .profiles
            .iter_mut()
            .find(|profile| profile.name == profile_name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{profile_name}' not found.")))?;
        let target_macro = profile
            .macros
            .iter_mut()
            .find(|macro_def| macro_def.name == macro_name)
            .ok_or_else(|| ApiError::not_found(format!("Macro '{macro_name}' not found.")))?;
        match purpose {
            RegionPurpose::Trigger => {
                let snapshot = UndoSnapshot {
                    state: snapshot_state,
                    active_profile: snapshot_active,
                    macro_name: Some(macro_name.clone()),
                };
                if let Ok(mut undo) = state.undo_stack.lock() {
                    undo.push(snapshot);
                }
                if let Ok(mut redo) = state.redo_stack.lock() {
                    redo.clear();
                }
                target_macro.trigger.region = Some(stored_rect);
                target_macro.trigger.template_path = rel.clone();
                target_macro.trigger.window_size = window_size;
            }
            RegionPurpose::ExtraTemplate => {
                if !target_macro.trigger.template_paths.contains(&rel) {
                    target_macro.trigger.template_paths.push(rel.clone());
                }
            }
        }
        target_macro.clone()
    };
    state.set_dirty(true);
    emit_profiles_changed(&state, &app);
    if purpose == RegionPurpose::Trigger {
        emit_log(
            &state,
            &app,
            format!(
                "Captured region ({}, {}, {}, {}) -> {}",
                stored_rect[0], stored_rect[1], stored_rect[2], stored_rect[3], rel
            ),
            Some(macro_name.clone()),
        );
    }

    Ok(Some(RegionCaptureResult {
        path: rel,
        rect: stored_rect,
        window_size,
        width: width as u32,
        height: height as u32,
        template_name,
        updated_macro: if purpose == RegionPurpose::Trigger {
            Some(updated_macro)
        } else {
            None
        },
    }))
}

#[tauri::command(rename_all = "snake_case")]
pub fn submit_overlay_result(
    state: State<'_, AppState>,
    request_id: u64,
    payload: OverlayPayload,
) -> CmdResult<()> {
    let mut registry = state
        .overlays
        .lock()
        .map_err(|_| ApiError::other("overlay lock poisoned"))?;
    registry.complete(request_id, payload);
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_overlay_background(
    state: State<'_, AppState>,
    request_id: u64,
) -> CmdResult<Option<String>> {
    let registry = state
        .overlays
        .lock()
        .map_err(|_| ApiError::other("overlay lock poisoned"))?;
    Ok(registry.background(request_id))
}

#[tauri::command(rename_all = "snake_case")]
pub fn add_template_image(profile_name: String, source_path: String) -> CmdResult<String> {
    crate::storage::assets::add_template_image(&profile_name, &source_path).map_err(ApiError::from)
}

fn mime_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("bmp") => "image/bmp",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        _ => "image/png",
    }
}

/// Read a stored template image and return it as a base64 data URL.
///
/// Returns `Ok(None)` when the path is empty, missing, or unreadable.
#[tauri::command(rename_all = "snake_case")]
pub fn read_template_preview(path: String) -> CmdResult<Option<String>> {
    let resolved = paths::abs_path(&path);
    if resolved.as_os_str().is_empty() {
        return Ok(None);
    }
    let bytes = match std::fs::read(&resolved) {
        Ok(bytes) => bytes,
        Err(_) => return Ok(None),
    };
    let mime = mime_for_path(&resolved);
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(Some(format!("data:{mime};base64,{encoded}")))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_scan_visualizer(
    state: State<'_, AppState>,
    app: AppHandle,
    enabled: bool,
) -> CmdResult<bool> {
    state.visualizer_enabled.store(enabled, Ordering::SeqCst);
    if enabled {
        if let Err(error) = overlays::create_overlay_window(
            &app,
            overlays::VISUALIZER_LABEL,
            "visualizer",
            None,
            true,
        ) {
            state.visualizer_enabled.store(false, Ordering::SeqCst);
            return Err(ApiError::other(error));
        }
        visualizer::start_visualizer(app.clone());
        let frames = visualizer::compute_frames(&state);
        let _ = app.emit(
            "visualizer-frames",
            VisualizerFrames {
                enabled: true,
                frames,
            },
        );
    } else {
        let app_stop = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            visualizer::stop_visualizer();
            overlays::close_overlay(&app_stop, overlays::VISUALIZER_LABEL);
        })
        .await
        .map_err(|error| ApiError::other(error.to_string()))?;
        let _ = app.emit(
            "visualizer-frames",
            VisualizerFrames {
                enabled: false,
                frames: Vec::new(),
            },
        );
    }
    Ok(enabled)
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_scan_visualizer_enabled(state: State<'_, AppState>) -> CmdResult<bool> {
    Ok(state.visualizer_enabled.load(Ordering::SeqCst))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn temp_dir(label: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mimic-vision-cmd-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn mime_types_follow_extension() {
        assert_eq!(mime_for_path(Path::new("a/b/template.png")), "image/png");
        assert_eq!(mime_for_path(Path::new("a/b/TEMPLATE.PNG")), "image/png");
        assert_eq!(mime_for_path(Path::new("a/b/template.jpg")), "image/jpeg");
        assert_eq!(mime_for_path(Path::new("a/b/template.jpeg")), "image/jpeg");
        assert_eq!(mime_for_path(Path::new("a/b/template.bmp")), "image/bmp");
        assert_eq!(mime_for_path(Path::new("a/b/template.gif")), "image/gif");
        assert_eq!(mime_for_path(Path::new("a/b/template.webp")), "image/webp");
        assert_eq!(mime_for_path(Path::new("a/b/template.tiff")), "image/png");
        assert_eq!(mime_for_path(Path::new("a/b/template")), "image/png");
    }

    #[test]
    fn read_template_preview_returns_data_url_for_existing_files() {
        let dir = temp_dir("preview");
        let png = dir.join("template.png");
        std::fs::write(&png, b"abc").expect("write png");
        let preview = read_template_preview(png.to_string_lossy().to_string())
            .expect("command result")
            .expect("preview");
        assert_eq!(preview, "data:image/png;base64,YWJj");

        let jpg = dir.join("template.jpg");
        std::fs::write(&jpg, b"xyz").expect("write jpg");
        let preview = read_template_preview(jpg.to_string_lossy().to_string())
            .expect("command result")
            .expect("preview");
        assert_eq!(preview, "data:image/jpeg;base64,eHl6");

        let other = dir.join("template.bin");
        std::fs::write(&other, b"q").expect("write bin");
        let preview = read_template_preview(other.to_string_lossy().to_string())
            .expect("command result")
            .expect("preview");
        assert_eq!(preview, "data:image/png;base64,cQ==");

        let empty = dir.join("empty.png");
        std::fs::write(&empty, b"").expect("write empty");
        let preview = read_template_preview(empty.to_string_lossy().to_string())
            .expect("command result")
            .expect("preview");
        assert_eq!(preview, "data:image/png;base64,");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_template_preview_returns_none_for_missing_paths() {
        assert!(
            read_template_preview(String::new())
                .expect("command result")
                .is_none()
        );
        let dir = temp_dir("missing");
        let missing = dir.join("missing.png");
        assert!(
            read_template_preview(missing.to_string_lossy().to_string())
                .expect("command result")
                .is_none()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn crop_view_clamps_to_image_bounds() {
        let image = RgbImage::from_pixel(100, 80, Rgb([1, 2, 3]));
        let cropped = crop_view(&image, [-10, -10, 50, 50]).expect("cropped");
        assert_eq!(cropped.dimensions(), (40, 40));
        assert!(crop_view(&image, [200, 200, 10, 10]).is_none());
        assert!(crop_view(&image, [0, 0, 0, 10]).is_none());
    }

    #[test]
    fn encode_png_base64_round_trips() {
        let image = RgbImage::from_pixel(4, 4, Rgb([10, 20, 30]));
        let encoded = encode_png_base64(&image).expect("encoded");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .expect("decode");
        let decoded = image::load_from_memory(&bytes).expect("load").to_rgb8();
        assert_eq!(decoded.dimensions(), (4, 4));
        assert_eq!(decoded.get_pixel(0, 0), &Rgb([10, 20, 30]));
    }

    #[test]
    fn delay_trigger_test_match_always_fires() {
        let mut macro_def = Macro::default_enabled("Delay");
        macro_def.trigger.mode = "delay".to_string();
        let result = run_test_match(
            &macro_def,
            Arc::new(crate::vision::CaptureCache::new()),
            true,
            true,
        );
        assert_eq!(result.mode, "delay");
        assert!(result.found);
        assert_eq!(result.confidence, 0.0);
        assert_eq!(result.error.as_deref(), Some("Delay triggers always fire."));
        assert!(result.position.is_none());
    }
}
