//! Vision subsystem: capture cache, overlay registry, and health checks.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use image::RgbImage;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::app_state::AppState;
use crate::error::{ApiError, CmdResult};
use crate::models::constants::FULL_MONITOR_TARGET;
use crate::models::ipc::OverlayPayload;
use crate::models::profile::Macro;

pub mod capture;
pub mod dpi;
pub mod matcher;
pub mod ocr;
pub mod overlays;
pub mod targets;
pub mod visualizer;

const MIN_CAPTURE_INTERVAL: f64 = 0.02;
const FRESHNESS_FACTOR: f64 = 3.0;
const FRESHNESS_FLOOR: f64 = 0.4;

struct CachedEntry {
    frame: Option<Arc<capture::CapturedFrame>>,
    updated_at: Instant,
}

struct CaptureThread {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

/// Shared background capture cache.
///
/// Every target gets one background thread that refreshes its frame at the
/// configured interval. `get_frame` returns a cached frame while it is fresh
/// (`max(interval * 3, 0.4)` seconds), otherwise it captures synchronously so
/// the caller never scans stale pixels.
pub struct CaptureCache {
    pub interval: Mutex<f64>,
    shared_interval: Arc<Mutex<f64>>,
    frames: Arc<Mutex<HashMap<String, CachedEntry>>>,
    threads: Mutex<HashMap<String, CaptureThread>>,
}

impl CaptureCache {
    pub fn new() -> Self {
        let interval = 0.12;
        Self {
            interval: Mutex::new(interval),
            shared_interval: Arc::new(Mutex::new(interval)),
            frames: Arc::new(Mutex::new(HashMap::new())),
            threads: Mutex::new(HashMap::new()),
        }
    }

    pub fn set_interval(&self, interval: f64) {
        let clamped = interval.max(MIN_CAPTURE_INTERVAL);
        if let Ok(mut value) = self.interval.lock() {
            *value = clamped;
        }
        if let Ok(mut value) = self.shared_interval.lock() {
            *value = clamped;
        }
    }

    fn current_interval(&self) -> f64 {
        self.interval
            .lock()
            .map(|value| *value)
            .unwrap_or(0.12)
            .max(MIN_CAPTURE_INTERVAL)
    }

    pub fn stop_all(&self) {
        if let Ok(mut threads) = self.threads.lock() {
            for (_, thread) in threads.drain() {
                thread.stop.store(true, Ordering::SeqCst);
                // PORT NOTE: Python uses daemon threads and never joins. The
                // stop flag is checked between captures, so dropping the
                // handle here avoids blocking app close on a slow capture.
                drop(thread.handle);
            }
        }
        if let Ok(mut frames) = self.frames.lock() {
            frames.clear();
        }
    }

    pub fn invalidate(&self, target: Option<&str>) {
        if let Ok(mut frames) = self.frames.lock() {
            match target {
                Some(name) => {
                    frames.remove(name.trim());
                }
                None => frames.clear(),
            }
        }
    }

    fn ensure_thread(&self, target: &str) {
        let mut threads = match self.threads.lock() {
            Ok(value) => value,
            Err(_) => return,
        };
        if let Some(entry) = threads.get(target) {
            let alive = entry
                .handle
                .as_ref()
                .is_some_and(|handle| !handle.is_finished());
            if alive && !entry.stop.load(Ordering::SeqCst) {
                return;
            }
        }
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let frames = Arc::clone(&self.frames);
        let interval = Arc::clone(&self.shared_interval);
        let key = target.to_string();
        let thread_name: String = target.chars().take(16).collect();
        let spawned = std::thread::Builder::new()
            .name(format!("capture-{thread_name}"))
            .spawn(move || {
                while !stop_thread.load(Ordering::SeqCst) {
                    let frame = capture::capture_target(&key).ok().map(Arc::new);
                    if stop_thread.load(Ordering::SeqCst) {
                        break;
                    }
                    if let Ok(mut map) = frames.lock() {
                        map.insert(
                            key.clone(),
                            CachedEntry {
                                frame,
                                updated_at: Instant::now(),
                            },
                        );
                    }
                    let wait = interval
                        .lock()
                        .map(|value| *value)
                        .unwrap_or(0.12)
                        .max(MIN_CAPTURE_INTERVAL);
                    sleep_interruptible(wait, &stop_thread);
                }
            });
        match spawned {
            Ok(handle) => {
                threads.insert(
                    target.to_string(),
                    CaptureThread {
                        stop,
                        handle: Some(handle),
                    },
                );
            }
            Err(_) => {
                // The synchronous capture path in `get_frame` still works.
            }
        }
    }

    pub fn get_frame(&self, target: &str) -> Option<Arc<capture::CapturedFrame>> {
        let trimmed = target.trim();
        let key = if trimmed.is_empty() {
            FULL_MONITOR_TARGET.to_string()
        } else {
            trimmed.to_string()
        };
        self.ensure_thread(&key);
        let interval = self.current_interval();
        let freshness = (interval * FRESHNESS_FACTOR).max(FRESHNESS_FLOOR);
        if let Ok(frames) = self.frames.lock() {
            if let Some(entry) = frames.get(&key) {
                // PORT NOTE: a cached None is never returned directly. Python
                // only serves fresh non-None frames from the cache and
                // retries the capture synchronously otherwise.
                if entry.frame.is_some() && entry.updated_at.elapsed().as_secs_f64() <= freshness {
                    return entry.frame.clone();
                }
            }
        }
        let frame = capture::capture_target(&key).ok().map(Arc::new);
        // PORT NOTE: a None frame is stored too, so a target that vanished is
        // never served from a stale successful capture.
        if let Ok(mut frames) = self.frames.lock() {
            frames.insert(
                key,
                CachedEntry {
                    frame: frame.clone(),
                    updated_at: Instant::now(),
                },
            );
        }
        frame
    }
}

impl Default for CaptureCache {
    fn default() -> Self {
        Self::new()
    }
}

fn sleep_interruptible(seconds: f64, stop: &AtomicBool) {
    let deadline = Instant::now() + Duration::from_secs_f64(seconds.max(0.0));
    while !stop.load(Ordering::SeqCst) && Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        std::thread::sleep(remaining.min(Duration::from_millis(10)));
    }
}

/// Pending interactive overlay picker requests keyed by request id.
pub struct OverlayRegistry {
    pub next_id: u64,
    pending: HashMap<u64, Sender<OverlayPayload>>,
    backgrounds: HashMap<u64, (Arc<RgbImage>, String)>,
}

impl Default for OverlayRegistry {
    fn default() -> Self {
        Self {
            next_id: 1,
            pending: HashMap::new(),
            backgrounds: HashMap::new(),
        }
    }
}

impl OverlayRegistry {
    pub fn register(&mut self) -> (u64, Receiver<OverlayPayload>) {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        let (sender, receiver) = mpsc::channel();
        self.pending.insert(id, sender);
        (id, receiver)
    }

    pub fn complete(&mut self, request_id: u64, payload: OverlayPayload) -> bool {
        match self.pending.remove(&request_id) {
            Some(sender) => sender.send(payload).is_ok(),
            None => false,
        }
    }

    pub fn cancel(&mut self, request_id: u64) {
        self.pending.remove(&request_id);
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    pub fn set_background(&mut self, request_id: u64, image: Arc<RgbImage>, data_url: String) {
        self.backgrounds.insert(request_id, (image, data_url));
    }

    pub fn background(&self, request_id: u64) -> Option<String> {
        self.backgrounds
            .get(&request_id)
            .map(|(_, data_url)| data_url.clone())
    }

    pub fn take_background(&mut self, request_id: u64) -> Option<Arc<RgbImage>> {
        self.backgrounds.remove(&request_id).map(|(image, _)| image)
    }

    pub fn clear_background(&mut self, request_id: u64) {
        self.backgrounds.remove(&request_id);
    }
}

/// Health check for one macro, matching Python `_health_issues` order.
pub fn health_check_macro(macro_def: &Macro, base_dir: &Path) -> Vec<String> {
    let mut issues = Vec::new();
    let trigger = &macro_def.trigger;
    if macro_def.actions.is_empty() {
        issues.push("No actions configured.".to_string());
    }
    if trigger.mode == "image" || trigger.mode == "image_absent" {
        let paths = trigger.all_templates();
        if paths.is_empty() {
            issues.push("No template image configured.".to_string());
        }
        for path in paths {
            if !resolve_image_path(&path, base_dir).exists() {
                issues.push(format!("Missing image: {path}"));
            }
        }
    }
    if (trigger.mode == "text" || trigger.mode == "text_absent")
        && trigger.target_text.trim().is_empty()
    {
        issues.push("No target text configured.".to_string());
    }
    let target = trigger.target_window.trim();
    if !target.is_empty() && targets::is_window_target(target) {
        match targets::check_target_ready(target) {
            Some(reason) => issues.push(reason),
            None => match targets::get_window_client_size(target) {
                Some([current_w, current_h]) => {
                    if let Some([saved_w, saved_h]) = trigger.window_size {
                        if !dpi::aspect_ratio_matches(
                            Some([saved_w, saved_h]),
                            Some([current_w, current_h]),
                            0.01,
                        ) {
                            issues.push(format!(
                                "Window resolution changed: saved {saved_w}x{saved_h}, current {current_w}x{current_h} (aspect ratio differs; re-capture region)"
                            ));
                        }
                    }
                }
                None => {
                    if trigger.window_size.is_some() {
                        issues.push("Could not read the target window client size.".to_string());
                    }
                }
            },
        }
    }
    issues
}

pub const PROPOSAL_RESIZE_WINDOW: &str = "resize_window";

/// A structured, automatable fix offered by the health check dialog.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HealthProposal {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub description: String,
    pub current_value: String,
    pub target_value: String,
}

/// Result of applying one health proposal.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HealthResolutionResult {
    pub applied: bool,
    pub message: String,
    pub remaining_issues: Vec<String>,
}

/// Build structured fix proposals for a macro's health check issues.
///
/// PORT NOTE: Python only lists health issues. Proposals are an additive
/// helper that maps known issue patterns to concrete, confirmable actions.
pub fn health_proposals_for_macro(macro_def: &Macro, _base_dir: &Path) -> Vec<HealthProposal> {
    let mut proposals = Vec::new();
    let trigger = &macro_def.trigger;
    let target = trigger.target_window.trim();
    if target.is_empty() || !targets::is_window_target(target) {
        return proposals;
    }
    if targets::check_target_ready(target).is_some() {
        return proposals;
    }
    let Some([current_w, current_h]) = targets::get_window_client_size(target) else {
        return proposals;
    };
    let Some([saved_w, saved_h]) = trigger.window_size else {
        return proposals;
    };
    if saved_w == 0 || saved_h == 0 {
        return proposals;
    }
    if dpi::aspect_ratio_matches(Some([saved_w, saved_h]), Some([current_w, current_h]), 0.01) {
        return proposals;
    }
    proposals.push(HealthProposal {
        id: format!("resize_window:{saved_w}x{saved_h}"),
        kind: PROPOSAL_RESIZE_WINDOW.to_string(),
        title: "Resize target window".to_string(),
        description: format!(
            "Resize '{target}' so its client area matches the saved resolution {saved_w}x{saved_h}."
        ),
        current_value: format!("{current_w}x{current_h}"),
        target_value: format!("{saved_w}x{saved_h}"),
    });
    proposals
}

/// Apply a health proposal by id. Recomputes proposals first so stale or
/// unknown ids are rejected instead of resizing with client supplied values.
pub fn apply_health_proposal_for_macro(
    macro_def: &Macro,
    base_dir: &Path,
    proposal_id: &str,
) -> Result<HealthResolutionResult, String> {
    let proposals = health_proposals_for_macro(macro_def, base_dir);
    let Some(proposal) = proposals.iter().find(|item| item.id == proposal_id) else {
        return Err(format!("Health proposal '{proposal_id}' is not available."));
    };
    match proposal.kind.as_str() {
        PROPOSAL_RESIZE_WINDOW => {
            let target = macro_def.trigger.target_window.trim();
            let Some([saved_w, saved_h]) = macro_def.trigger.window_size else {
                return Err("No saved window size for this macro.".to_string());
            };
            match targets::resize_window_client_size(target, saved_w, saved_h) {
                Ok(()) => Ok(HealthResolutionResult {
                    applied: true,
                    message: format!("Resized '{target}' to {saved_w}x{saved_h}."),
                    remaining_issues: health_check_macro(macro_def, base_dir),
                }),
                Err(reason) => Ok(HealthResolutionResult {
                    applied: false,
                    message: format!("Could not resize '{target}': {reason}"),
                    remaining_issues: health_check_macro(macro_def, base_dir),
                }),
            }
        }
        other => Err(format!("Unsupported health proposal kind '{other}'.")),
    }
}

fn find_macro_for_health(
    state: &AppState,
    profile_name: &str,
    macro_name: &str,
) -> Result<Macro, ApiError> {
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

/// List structured fix proposals for a macro health check.
///
/// PORT NOTE: register this command in `lib.rs` `generate_handler!` (or move
/// the wrapper into `commands/vision.rs`) to expose it over Tauri IPC.
#[tauri::command(rename_all = "snake_case")]
pub async fn health_check_proposals(
    state: State<'_, AppState>,
    profile_name: String,
    macro_name: String,
) -> CmdResult<Vec<HealthProposal>> {
    let macro_def = find_macro_for_health(&state, &profile_name, &macro_name)?;
    let base_dir = state.storage.base_dir.clone();
    tauri::async_runtime::spawn_blocking(move || health_proposals_for_macro(&macro_def, &base_dir))
        .await
        .map_err(|error| ApiError::other(error.to_string()))
}

/// Apply one structured health proposal and return the refreshed issues.
///
/// PORT NOTE: register this command in `lib.rs` `generate_handler!` (or move
/// the wrapper into `commands/vision.rs`) to expose it over Tauri IPC.
#[tauri::command(rename_all = "snake_case")]
pub async fn apply_health_proposal(
    state: State<'_, AppState>,
    profile_name: String,
    macro_name: String,
    proposal_id: String,
) -> CmdResult<HealthResolutionResult> {
    let macro_def = find_macro_for_health(&state, &profile_name, &macro_name)?;
    let base_dir = state.storage.base_dir.clone();
    let target = macro_def.trigger.target_window.trim().to_string();
    let worker_macro = macro_def.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        apply_health_proposal_for_macro(&worker_macro, &base_dir, &proposal_id)
    })
    .await
    .map_err(|error| ApiError::other(error.to_string()))?
    .map_err(ApiError::other)?;
    if result.applied {
        state.capture.invalidate(Some(&target));
    }
    Ok(result)
}

fn resolve_image_path(path: &str, base_dir: &Path) -> PathBuf {
    let candidate = PathBuf::from(path);
    if candidate.is_absolute() {
        candidate
    } else {
        base_dir.join(candidate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::action::Action;

    fn macro_with_actions(name: &str, action_count: usize) -> Macro {
        let mut macro_def = Macro::default_enabled(name);
        for _ in 0..action_count {
            macro_def
                .actions
                .push(Action::new("wait", Default::default()));
        }
        macro_def
    }

    #[test]
    fn capture_cache_interval_has_a_minimum() {
        let cache = CaptureCache::new();
        cache.set_interval(0.001);
        let interval = *cache.interval.lock().expect("interval lock");
        assert!((interval - 0.02).abs() < 1e-12);
        cache.set_interval(0.25);
        assert!((*cache.interval.lock().expect("interval lock") - 0.25).abs() < 1e-12);
        cache.stop_all();
    }

    #[test]
    fn overlay_registry_completes_and_cancels_requests() {
        let mut registry = OverlayRegistry::default();
        let (id, receiver) = registry.register();
        assert_eq!(id, 1);
        assert_eq!(registry.pending_count(), 1);
        let payload = OverlayPayload {
            kind: "point".to_string(),
            x: 10,
            y: 20,
            width: None,
            height: None,
            cancelled: false,
        };
        assert!(registry.complete(id, payload));
        let received = receiver.recv().expect("payload");
        assert_eq!((received.x, received.y), (10, 20));
        assert_eq!(registry.pending_count(), 0);
        assert!(!registry.complete(id, received));

        let (cancel_id, _receiver) = registry.register();
        registry.cancel(cancel_id);
        assert_eq!(registry.pending_count(), 0);
    }

    #[test]
    fn health_check_reports_missing_actions_and_templates_in_order() {
        let macro_def = macro_with_actions("empty", 0);
        let issues = health_check_macro(&macro_def, Path::new("."));
        assert_eq!(
            issues,
            vec![
                "No actions configured.".to_string(),
                "No template image configured.".to_string()
            ]
        );
    }

    #[test]
    fn health_check_reports_missing_image_paths() {
        let dir = std::env::temp_dir().join(format!("mimic-health-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let existing_rel = "data/assets/test/here.png";
        let existing = dir.join(existing_rel);
        std::fs::create_dir_all(existing.parent().expect("parent")).expect("create dir");
        std::fs::write(&existing, b"png").expect("write image");

        let mut macro_def = macro_with_actions("images", 1);
        macro_def.trigger.mode = "image".to_string();
        macro_def.trigger.template_path = existing_rel.to_string();
        macro_def.trigger.template_paths = vec!["data/assets/test/missing.png".to_string()];
        let issues = health_check_macro(&macro_def, &dir);
        assert_eq!(
            issues,
            vec!["Missing image: data/assets/test/missing.png".to_string()]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn health_check_reports_empty_text_target() {
        let mut macro_def = macro_with_actions("text", 1);
        macro_def.trigger.mode = "text_absent".to_string();
        macro_def.trigger.target_text = "   ".to_string();
        assert_eq!(
            health_check_macro(&macro_def, Path::new(".")),
            vec!["No target text configured.".to_string()]
        );
    }

    #[test]
    fn health_check_reports_missing_window_target() {
        let mut macro_def = macro_with_actions("window", 1);
        macro_def.trigger.mode = "text".to_string();
        macro_def.trigger.target_text = "Ready".to_string();
        macro_def.trigger.target_window = "MimicMissingWindow_XYZ".to_string();
        assert_eq!(
            health_check_macro(&macro_def, Path::new(".")),
            vec!["Target window 'MimicMissingWindow_XYZ' is not open.".to_string()]
        );
    }

    #[test]
    fn health_check_accepts_monitor_targets() {
        let mut macro_def = macro_with_actions("monitor", 1);
        macro_def.trigger.mode = "text".to_string();
        macro_def.trigger.target_text = "Ready".to_string();
        macro_def.trigger.target_window = FULL_MONITOR_TARGET.to_string();
        macro_def.trigger.region = Some([0, 0, 10, 10]);
        assert!(health_check_macro(&macro_def, Path::new(".")).is_empty());
    }

    #[test]
    fn health_proposals_skip_monitor_and_missing_targets() {
        let mut macro_def = macro_with_actions("monitor", 1);
        macro_def.trigger.mode = "text".to_string();
        macro_def.trigger.target_text = "Ready".to_string();
        macro_def.trigger.target_window = FULL_MONITOR_TARGET.to_string();
        macro_def.trigger.window_size = Some([1280, 720]);
        assert!(health_proposals_for_macro(&macro_def, Path::new(".")).is_empty());

        macro_def.trigger.target_window = "MimicMissingWindow_XYZ".to_string();
        assert!(health_proposals_for_macro(&macro_def, Path::new(".")).is_empty());
    }

    #[test]
    fn apply_health_proposal_rejects_unknown_ids() {
        let mut macro_def = macro_with_actions("monitor", 1);
        macro_def.trigger.mode = "text".to_string();
        macro_def.trigger.target_text = "Ready".to_string();
        macro_def.trigger.target_window = FULL_MONITOR_TARGET.to_string();
        assert_eq!(
            apply_health_proposal_for_macro(&macro_def, Path::new("."), "missing"),
            Err("Health proposal 'missing' is not available.".to_string())
        );
    }

    #[test]
    fn vision_sources_have_no_em_dashes() {
        let sources = [
            include_str!("mod.rs"),
            include_str!("capture.rs"),
            include_str!("dpi.rs"),
            include_str!("matcher.rs"),
            include_str!("ocr.rs"),
            include_str!("overlays.rs"),
            include_str!("targets.rs"),
            include_str!("visualizer.rs"),
            include_str!("../commands/vision.rs"),
        ];
        for source in sources {
            assert!(!source.contains('\u{2014}'));
        }
    }
}
