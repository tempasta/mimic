use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use image::RgbImage;
use tauri::{AppHandle, Emitter, Manager};

use crate::app_state::AppState;
use crate::models::ipc::{MacroRunEvent, MacroStateEvent, RunnerState};
use crate::models::profile::Macro;
use crate::models::trigger::MacroTrigger;
use crate::paths;
use crate::runner::conditions::ConditionSpec;
use crate::runner::log_state;
use crate::storage::stats_store;
use crate::vision::CaptureCache;
use crate::vision::capture::{self, CapturedFrame};
use crate::vision::matcher;
use crate::vision::ocr;
use crate::vision::targets;
use crate::vision::visualizer;

pub const MATCH_TTL: f64 = 2.5;
pub const MISSING_TARGET_LOG_INTERVAL: f64 = 3.0;
const STATS_SAVE_DEBOUNCE_SECONDS: f64 = 5.0;

static STATS_LAST_SAVE: Mutex<f64> = Mutex::new(0.0);

pub(crate) fn now_epoch() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64())
        .unwrap_or(0.0)
}

pub(crate) fn fmt_py_float(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 {
        format!("{:.1}", value)
    } else {
        format!("{}", value)
    }
}

fn maybe_save_stats(state: &AppState, now: f64) {
    let Ok(mut last_save) = STATS_LAST_SAVE.lock() else {
        return;
    };
    if now - *last_save < STATS_SAVE_DEBOUNCE_SECONDS {
        return;
    }
    let snapshot = match state.stats.lock() {
        Ok(stats) => stats.clone(),
        Err(_) => return,
    };
    if stats_store::save_stats(&snapshot).is_ok() {
        *last_save = now;
    }
}

type ViewImage = (Arc<RgbImage>, [i32; 2]);
type ImageCandidate = (f64, [i32; 2], u32, u32);

#[derive(Clone)]
pub(crate) struct WorkerControl {
    pub stop: Arc<AtomicBool>,
    pub paused: Arc<AtomicBool>,
    pub running: Arc<AtomicBool>,
    pub active: Arc<AtomicBool>,
    pub cooldown_until: Arc<Mutex<f64>>,
    pub last_run: Arc<Mutex<Option<f64>>>,
}

impl WorkerControl {
    pub fn new() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            paused: Arc::new(AtomicBool::new(false)),
            running: Arc::new(AtomicBool::new(false)),
            active: Arc::new(AtomicBool::new(true)),
            cooldown_until: Arc::new(Mutex::new(0.0)),
            last_run: Arc::new(Mutex::new(None)),
        }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.running.store(false, Ordering::SeqCst);
        if let Ok(mut until) = self.cooldown_until.lock() {
            *until = 0.0;
        }
    }

    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::SeqCst) && !self.stop.load(Ordering::SeqCst)
    }

    pub fn cooldown_until(&self) -> f64 {
        self.cooldown_until
            .lock()
            .map(|value| *value)
            .unwrap_or(0.0)
    }

    pub fn set_cooldown(&self, until: f64) {
        if let Ok(mut value) = self.cooldown_until.lock() {
            *value = until;
        }
    }

    pub fn cooldown_remaining(&self, now: f64) -> f64 {
        if !self.is_active() {
            return 0.0;
        }
        (self.cooldown_until() - now).max(0.0)
    }

    pub fn last_run(&self) -> Option<f64> {
        self.last_run.lock().ok().and_then(|value| *value)
    }

    pub fn state(&self, now: f64) -> RunnerState {
        if !self.is_active() {
            return RunnerState::Off;
        }
        if self.running.load(Ordering::SeqCst) {
            return RunnerState::Run;
        }
        if self.cooldown_remaining(now) > 0.0 {
            return RunnerState::Cd;
        }
        RunnerState::On
    }
}

impl Default for WorkerControl {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) struct Worker {
    pub(crate) profile_name: String,
    pub(crate) macro_def: Macro,
    pub(crate) control: WorkerControl,
    pub(crate) app: Option<AppHandle>,
    pub(crate) capture: Arc<CaptureCache>,
    pub(crate) variables: HashMap<String, String>,
    pub(crate) last_ocr: Option<Instant>,
    pub(crate) last_missing_target_log: f64,
    pub(crate) once: bool,
    pub(crate) stop_notice: Option<String>,
}

impl Worker {
    pub fn new(
        profile_name: String,
        macro_def: Macro,
        control: WorkerControl,
        app: Option<AppHandle>,
        capture: Arc<CaptureCache>,
        once: bool,
    ) -> Self {
        Self {
            profile_name,
            macro_def,
            control,
            app,
            capture,
            variables: HashMap::new(),
            last_ocr: None,
            last_missing_target_log: 0.0,
            once,
            stop_notice: None,
        }
    }

    pub(crate) fn log(&self, message: impl Into<String>) {
        if let Some(app) = &self.app {
            let state = app.state::<AppState>();
            log_state(&state, message, Some(self.macro_def.name.clone()));
        }
    }

    pub(crate) fn emit_state(&self, state: RunnerState) {
        let Some(app) = &self.app else {
            return;
        };
        let now = now_epoch();
        let until = self.control.cooldown_until();
        let remaining = self.control.cooldown_remaining(now);
        let event = MacroStateEvent {
            profile_name: self.profile_name.clone(),
            macro_name: self.macro_def.name.clone(),
            state,
            cooldown_remaining: remaining,
            cooldown_until_ms: if until > 0.0 {
                Some((until * 1000.0) as u64)
            } else {
                None
            },
            running_actions: self.control.running.load(Ordering::SeqCst),
            last_run: self.control.last_run(),
            timestamp: now,
        };
        let _ = app.emit("macro-state-changed", &event);
    }

    fn set_running_actions(&self, active: bool) {
        let previous = self.control.running.swap(active, Ordering::SeqCst);
        if previous != active {
            self.emit_state(self.control.state(now_epoch()));
        }
    }

    /// Notify the frontend once that this macro stopped because of a runtime
    /// problem. `level` is "error" or "warning".
    fn emit_stopped(&self, reason: &str, level: &str) {
        let Some(app) = &self.app else {
            return;
        };
        let _ = app.emit(
            "macro-stopped",
            serde_json::json!({
                "profile_name": self.profile_name.clone(),
                "macro_name": self.macro_def.name.clone(),
                "reason": reason,
                "level": level,
                "timestamp": now_epoch(),
            }),
        );
    }

    fn notify_stopped_once(&mut self, reason: String, level: &str) {
        if self.stop_notice.is_some() {
            return;
        }
        self.stop_notice = Some(reason.clone());
        self.emit_stopped(&reason, level);
    }

    /// Stop the worker on a fatal runtime error or warning and notify the UI.
    ///
    /// PORT NOTE: Missing targets and action tracebacks are logged and the
    /// thread exits, with an explicit `macro-stopped` event so the frontend
    /// can surface a toast.
    fn fatal_stop(&mut self, log_message: String, reason: String, level: &str) {
        if self.stop_notice.is_none() {
            self.log(log_message);
        }
        self.notify_stopped_once(reason, level);
        self.control.stop();
    }

    fn record_run(&self, ok: bool, seconds: f64) {
        let now = now_epoch();
        if ok {
            if let Ok(mut slot) = self.control.last_run.lock() {
                *slot = Some(now);
            }
        }
        let Some(app) = &self.app else {
            return;
        };
        let state = app.state::<AppState>();
        let entry = match state.stats.lock() {
            Ok(mut stats) => Some(stats_store::record_run(
                &mut stats,
                &self.profile_name,
                &self.macro_def.name,
                ok,
                seconds,
                now,
            )),
            Err(_) => None,
        };
        if let Some(entry) = entry {
            maybe_save_stats(&state, now);
            let event = MacroRunEvent {
                profile_name: self.profile_name.clone(),
                macro_name: self.macro_def.name.clone(),
                ok,
                seconds: seconds.max(0.0),
                last_run: now,
                stats: entry,
            };
            let _ = app.emit("macro-run-recorded", &event);
        }
    }

    fn target_missing(&mut self, trigger: &MacroTrigger) -> bool {
        let Some(problem) = targets::check_target_ready(&trigger.target_window) else {
            return false;
        };
        let now = now_epoch();
        if now - self.last_missing_target_log >= MISSING_TARGET_LOG_INTERVAL {
            self.last_missing_target_log = now;
            if self.stop_notice.is_none() {
                let name = self.macro_def.name.clone();
                self.log(format!("[{}] {} Stopping.", name, problem));
            }
        }
        self.notify_stopped_once(problem, "warning");
        self.control.stop();
        true
    }

    pub(crate) fn wait_with_stop(&self, seconds: f64) -> bool {
        let deadline = Instant::now() + Duration::from_secs_f64(seconds.max(0.0));
        while Instant::now() < deadline {
            if self.control.stop.load(Ordering::SeqCst) {
                return false;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            let sleep = remaining.min(Duration::from_millis(50));
            if sleep.is_zero() {
                break;
            }
            thread::sleep(sleep);
        }
        true
    }

    pub(crate) fn matching_options(&self) -> (bool, bool) {
        if let Some(app) = &self.app {
            let state = app.state::<AppState>();
            if let Ok(settings) = state.settings.lock() {
                return (settings.grayscale_matching, settings.multi_scale_matching);
            }
        }
        (true, true)
    }

    pub(crate) fn get_frame(&self, target: &str) -> Result<Option<Arc<CapturedFrame>>, String> {
        if let Some(frame) = self.capture.get_frame(target) {
            return Ok(Some(frame));
        }
        capture::capture_target(target).map(|frame| Some(Arc::new(frame)))
    }

    pub(crate) fn view(&self, trigger: &MacroTrigger) -> Result<Option<ViewImage>, String> {
        let Some(frame) = self.get_frame(&trigger.target_window)? else {
            return Ok(None);
        };
        let (rect, base) = capture::resolve_trigger_region(&frame, trigger);
        if let Some(cropped) = capture::crop_frame(&frame, rect) {
            Ok(Some((cropped, base)))
        } else {
            Ok(Some((frame.image.clone(), frame.origin)))
        }
    }

    pub(crate) fn fallback_point(&self, trigger: &MacroTrigger) -> [i32; 2] {
        let Ok(Some(frame)) = self.get_frame(&trigger.target_window) else {
            return [0, 0];
        };
        let (width, height) = frame.image.dimensions();
        let [ox, oy] = frame.origin;
        if let Some([rx, ry, rw, rh]) = trigger.region {
            let (sx, sy) = if trigger.is_monitor_target() {
                (1.0, 1.0)
            } else {
                capture::coordinate_scale(&frame, trigger)
            };
            let rx = (rx as f64 * sx) as i32;
            let ry = (ry as f64 * sy) as i32;
            let mut rw = (rw as f64 * sx) as i32;
            let mut rh = (rh as f64 * sy) as i32;
            if !trigger.is_monitor_target() {
                rw = rw.max(1);
                rh = rh.max(1);
            }
            return [ox + rx + rw / 2, oy + ry + rh / 2];
        }
        [ox + width as i32 / 2, oy + height as i32 / 2]
    }

    pub(crate) fn find_image(&mut self, trigger: &MacroTrigger) -> Option<[i32; 2]> {
        let name = self.macro_def.name.clone();
        let template_paths = trigger.all_template_refs();
        if template_paths.is_empty() {
            self.fatal_stop(
                format!("[{}] No template image configured.", name),
                "No template image configured.".to_string(),
                "warning",
            );
            return None;
        }
        let (view_image, base) = match self.view(trigger) {
            Ok(Some(value)) => value,
            Ok(None) => {
                visualizer::clear_match(&name);
                return None;
            }
            Err(error) => {
                self.fatal_stop(
                    format!("[{}] Capture failed: {}", name, error),
                    format!("Capture failed: {error}"),
                    "error",
                );
                return None;
            }
        };
        let (grayscale, multi_scale) = self.matching_options();
        let prepared_screen = matcher::PreparedScreen::new(&view_image, grayscale);
        let mut candidates: Vec<Option<ImageCandidate>> = Vec::new();
        for path in template_paths {
            let template = match matcher::load_prepared_template(&paths::abs_path(path), grayscale)
            {
                Ok(template) => template,
                Err(_) => {
                    let basename = Path::new(path)
                        .file_name()
                        .and_then(|value| value.to_str())
                        .unwrap_or(path);
                    self.fatal_stop(
                        format!("[{}] Template missing: {}", name, basename),
                        format!("Template missing: {basename}"),
                        "warning",
                    );
                    visualizer::clear_match(&name);
                    return None;
                }
            };
            let (tw, th) = template.dimensions();
            let found = matcher::find_template_prepared(
                &prepared_screen,
                &template,
                trigger.confidence,
                multi_scale,
            );
            candidates.push(found.map(|(score, pos)| (score, pos, tw, th)));
        }
        let chosen = if trigger.match_mode == "all" {
            if candidates.is_empty() || candidates.iter().any(|item| item.is_none()) {
                visualizer::clear_match(&name);
                return None;
            }
            candidates[0].as_ref().copied()
        } else {
            let mut best: Option<ImageCandidate> = None;
            for candidate in candidates.into_iter().flatten() {
                if best.is_none_or(|current| candidate.0 > current.0) {
                    best = Some(candidate);
                }
            }
            best
        };
        let Some((score, pos, tw, th)) = chosen else {
            visualizer::clear_match(&name);
            return None;
        };
        let x = base[0] + pos[0];
        let y = base[1] + pos[1];
        let width = tw as i32;
        let height = th as i32;
        visualizer::record_match(&name, [x, y, width, height], score);
        Some([x + width / 2, y + height / 2])
    }

    pub(crate) fn find_text(&mut self, trigger: &MacroTrigger) -> Option<[i32; 2]> {
        let name = self.macro_def.name.clone();
        let target = trigger.target_text.trim().to_string();
        if target.is_empty() {
            return None;
        }
        let now = Instant::now();
        let throttle = (trigger.poll_interval * 2.0).max(0.4);
        if let Some(last) = self.last_ocr {
            if now.duration_since(last).as_secs_f64() < throttle {
                return None;
            }
        }
        self.last_ocr = Some(now);
        let (view_image, _base) = match self.view(trigger) {
            Ok(Some(value)) => value,
            Ok(None) => {
                visualizer::clear_match(&name);
                return None;
            }
            Err(error) => {
                self.fatal_stop(
                    format!("[{}] Capture failed: {}", name, error),
                    format!("Capture failed: {error}"),
                    "error",
                );
                visualizer::clear_match(&name);
                return None;
            }
        };
        match ocr::find_text(&view_image, &target, trigger.regex) {
            Ok(true) => Some(self.fallback_point(trigger)),
            Ok(false) => {
                visualizer::clear_match(&name);
                None
            }
            Err(error) => {
                if error.starts_with("Invalid regex:") {
                    self.fatal_stop(
                        format!("[{}] Invalid regex: {}", name, target),
                        format!("Invalid regex: {target}"),
                        "warning",
                    );
                } else {
                    let reason = error.strip_prefix("OCR failed: ").unwrap_or(&error);
                    self.fatal_stop(
                        format!("[{}] OCR failed: {}", name, reason),
                        format!("OCR failed: {reason}"),
                        "error",
                    );
                }
                visualizer::clear_match(&name);
                None
            }
        }
    }

    pub(crate) fn wait_for_trigger(&mut self, trigger: &MacroTrigger) -> Option<[i32; 2]> {
        if trigger.mode == "delay" {
            return if self.wait_with_stop(trigger.delay_seconds) {
                Some([0, 0])
            } else {
                None
            };
        }
        let mut poll = trigger.poll_interval.max(0.05);
        let max_poll = poll.max(2.0);
        while !self.control.stop.load(Ordering::SeqCst) {
            if self.control.paused.load(Ordering::SeqCst) {
                if !self.wait_with_stop(0.1) {
                    return None;
                }
                continue;
            }
            if self.target_missing(trigger) {
                return None;
            }
            let found = match trigger.mode.as_str() {
                "image" => self.find_image(trigger),
                "image_absent" => {
                    if self.find_image(trigger).is_none() {
                        return Some(self.fallback_point(trigger));
                    }
                    None
                }
                "text" => self.find_text(trigger),
                "text_absent" => {
                    if self.find_text(trigger).is_none() {
                        return Some(self.fallback_point(trigger));
                    }
                    None
                }
                _ => None,
            };
            if let Some(position) = found {
                return Some(position);
            }
            if !self.wait_with_stop(poll) {
                return None;
            }
            poll = max_poll.min(poll * 1.4);
        }
        None
    }

    pub(crate) fn ocr_view_text(&mut self, view: &RgbImage) -> String {
        let name = self.macro_def.name.clone();
        match ocr::ocr_text(view) {
            Ok(text) => text,
            Err(error) => {
                self.log(format!("[{}] OCR failed: {}", name, error));
                String::new()
            }
        }
    }

    pub(crate) fn capture_ocr_text(&mut self) -> String {
        let trigger = self.macro_def.trigger.clone();
        match self.view(&trigger) {
            Ok(Some((view, _))) => self.ocr_view_text(&view),
            _ => String::new(),
        }
    }

    pub(crate) fn condition_finder(&mut self, spec: &ConditionSpec) -> bool {
        let trigger = self.macro_def.trigger.clone();
        let (view, _base) = match self.view(&trigger) {
            Ok(Some(value)) => value,
            _ => return false,
        };
        if spec.check == "text" {
            let text = self.ocr_view_text(&view);
            if spec.target_text.is_empty() {
                return false;
            }
            return text
                .to_lowercase()
                .contains(&spec.target_text.to_lowercase());
        }
        let path = if !spec.template_path.is_empty() {
            spec.template_path.clone()
        } else {
            trigger.template_path.clone()
        };
        let name = self.macro_def.name.clone();
        if path.is_empty() {
            self.log(format!("[{}] Condition template missing: (none).", name));
            return false;
        }
        let (grayscale, multi_scale) = self.matching_options();
        let template = match matcher::load_prepared_template(&paths::abs_path(&path), grayscale) {
            Ok(template) => template,
            Err(_) => {
                self.log(format!("[{}] Condition template missing: {}.", name, path));
                return false;
            }
        };
        let prepared_screen = matcher::PreparedScreen::new(&view, grayscale);
        matcher::find_template_prepared(&prepared_screen, &template, spec.confidence, multi_scale)
            .is_some()
    }

    pub(crate) fn run(mut self) {
        let name = self.macro_def.name.clone();
        let trigger = self.macro_def.trigger.clone();
        let method = trigger.input_method.clone();
        let mut iteration: u32 = 0;
        let start_time = Instant::now();
        self.log(format!(
            "[{}] ON (loop={}, cooldown={}s, input={}).",
            name,
            if trigger.loop_enabled { "ON" } else { "OFF" },
            fmt_py_float(trigger.cooldown_seconds),
            method
        ));
        self.emit_state(RunnerState::On);

        while !self.control.stop.load(Ordering::SeqCst) {
            if trigger.max_cycles > 0 && iteration >= trigger.max_cycles {
                self.log(format!(
                    "[{}] Reached max cycles ({}).",
                    name, trigger.max_cycles
                ));
                break;
            }
            if trigger.stop_after_seconds > 0.0
                && start_time.elapsed().as_secs_f64() >= trigger.stop_after_seconds
            {
                self.log(format!(
                    "[{}] Reached time limit ({}s).",
                    name,
                    fmt_py_float(trigger.stop_after_seconds)
                ));
                break;
            }
            if self.target_missing(&trigger) {
                break;
            }

            iteration += 1;
            let Some(matched_pos) = self.wait_for_trigger(&trigger) else {
                break;
            };
            if self.control.stop.load(Ordering::SeqCst) {
                break;
            }

            self.set_running_actions(true);
            self.log(format!(
                "[{}] RUN cycle #{} ({} action(s))...",
                name,
                iteration,
                self.macro_def.actions.len()
            ));
            let cycle_start = Instant::now();
            self.variables.clear();
            let result = self.execute_actions(matched_pos, &trigger);
            let seconds = cycle_start.elapsed().as_secs_f64();
            self.record_run(result.is_ok(), seconds);
            self.set_running_actions(false);

            if let Err(error) = result {
                self.fatal_stop(
                    format!("[{}] Action failed: {} Stopping.", name, error),
                    format!("Action failed: {error}"),
                    "error",
                );
                break;
            }

            if self.control.stop.load(Ordering::SeqCst) {
                break;
            }
            if trigger.fire_once {
                self.log(format!("[{}] Fire-once trigger matched; stopping.", name));
                break;
            }
            if self.once {
                self.log(format!("[{}] Run-once complete.", name));
                break;
            }

            let cooldown = trigger.cooldown_seconds.max(0.0);
            if cooldown > 0.0 {
                let until = now_epoch() + cooldown;
                self.control.set_cooldown(until);
                self.emit_state(RunnerState::Cd);
                self.log(format!("[{}] CD for {}s...", name, fmt_py_float(cooldown)));
                if !self.wait_with_stop(cooldown) {
                    break;
                }
                self.control.set_cooldown(0.0);
                self.emit_state(RunnerState::On);
            }

            if !trigger.loop_enabled || self.control.stop.load(Ordering::SeqCst) {
                break;
            }
            if !self.wait_with_stop(trigger.loop_delay.max(0.05)) {
                break;
            }
        }

        self.control.set_cooldown(0.0);
        self.control.running.store(false, Ordering::SeqCst);
        self.control.stop.store(true, Ordering::SeqCst);
        self.control.active.store(false, Ordering::SeqCst);
        self.log(format!("[{}] OFF.", name));
        self.emit_state(RunnerState::Off);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_float_strings() {
        assert_eq!(fmt_py_float(2.0), "2.0");
        assert_eq!(fmt_py_float(2.5), "2.5");
        assert_eq!(fmt_py_float(0.0), "0.0");
    }

    #[test]
    fn computes_worker_states() {
        let control = WorkerControl::new();
        let now = 100.0;
        assert_eq!(control.state(now), RunnerState::On);
        control.running.store(true, Ordering::SeqCst);
        assert_eq!(control.state(now), RunnerState::Run);
        control.running.store(false, Ordering::SeqCst);
        control.set_cooldown(105.0);
        assert_eq!(control.state(now), RunnerState::Cd);
        assert_eq!(control.cooldown_remaining(now), 5.0);
        control.stop();
        assert_eq!(control.state(now), RunnerState::Off);
        assert_eq!(control.cooldown_remaining(now), 0.0);
    }
}
