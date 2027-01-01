//! Scan visualizer frame computation.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;
use std::time::Instant;

use tauri::{AppHandle, Emitter, Manager};

use crate::app_state::AppState;
use crate::models::constants::FULL_MONITOR_TARGET;
use crate::models::ipc::{RunnerState, VisualizerFrame, VisualizerFrames};
use crate::models::profile::Macro;

use super::{dpi, targets};

pub const MATCH_TTL_SECONDS: f64 = 2.5;

struct MatchEntry {
    rect: [i32; 4],
    score: f64,
    recorded_at: Instant,
}

fn matches() -> &'static Mutex<HashMap<String, MatchEntry>> {
    static MATCHES: OnceLock<Mutex<HashMap<String, MatchEntry>>> = OnceLock::new();
    MATCHES.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn record_match(macro_name: &str, rect: [i32; 4], score: f64) {
    if let Ok(mut map) = matches().lock() {
        map.insert(
            macro_name.to_string(),
            MatchEntry {
                rect,
                score,
                recorded_at: Instant::now(),
            },
        );
    }
}

pub fn clear_match(macro_name: &str) {
    if let Ok(mut map) = matches().lock() {
        map.remove(macro_name);
    }
}

pub fn last_match(macro_name: &str) -> Option<([i32; 4], f64)> {
    let entry = {
        let map = matches().lock().ok()?;
        let entry = map.get(macro_name)?;
        (entry.rect, entry.score, entry.recorded_at)
    };
    if entry.2.elapsed().as_secs_f64() > MATCH_TTL_SECONDS {
        return None;
    }
    Some((entry.0, entry.1))
}

const ON_COLORS: [&str; 6] = [
    "--status-active",
    "--accent-primary",
    "--status-warning",
    "--accent-purple",
    "--accent-cyan",
    "--action-window",
];

fn scan_box(macro_def: &Macro) -> Option<([i32; 4], String)> {
    let trigger = &macro_def.trigger;
    if trigger.mode == "delay" {
        return None;
    }
    if trigger.scan_whole_screen {
        if trigger.mode != "image" && trigger.mode != "text" {
            return None;
        }
        let (rect, score) = last_match(&macro_def.name)?;
        let detail = if trigger.mode == "image" {
            format!("match {score:.2}")
        } else {
            "text match".to_string()
        };
        return Some((rect, detail));
    }

    let targeted = targets::is_window_target(&trigger.target_window);
    let geometry = if targeted {
        let hwnd = targets::resolve_window_handle(&trigger.target_window)?;
        targets::client_geometry(hwnd)
    } else {
        None
    };

    if let Some([rx, ry, rw, rh]) = trigger.region {
        let detail = if trigger.mode == "text" || trigger.mode == "text_absent" {
            "text".to_string()
        } else {
            String::new()
        };
        if targeted {
            let (client_x, client_y, client_w, client_h) = geometry?;
            let (scale_x, scale_y) =
                dpi::scale_factors(trigger.window_size, Some([client_w, client_h]));
            let x = client_x + (rx as f64 * scale_x) as i32;
            let y = client_y + (ry as f64 * scale_y) as i32;
            let width = ((rw as f64 * scale_x) as i32).max(1);
            let height = ((rh as f64 * scale_y) as i32).max(1);
            return Some(([x, y, width, height], detail));
        }
        // PORT NOTE: Python drew monitor-relative regions without the monitor
        // origin. Rust translates them to absolute screen coordinates.
        let (origin_x, origin_y) = if trigger.target_window.trim() == FULL_MONITOR_TARGET {
            (0, 0)
        } else {
            targets::monitor_rect(&trigger.target_window)
                .map(|rect| (rect[0], rect[1]))
                .unwrap_or((0, 0))
        };
        return Some(([origin_x + rx, origin_y + ry, rw, rh], detail));
    }

    if targeted {
        if let Some((client_x, client_y, client_w, client_h)) = geometry {
            return Some((
                [client_x, client_y, client_w as i32, client_h as i32],
                "window scan".to_string(),
            ));
        }
        let hwnd = targets::resolve_window_handle(&trigger.target_window)?;
        let [left, top, width, height] = targets::window_rect(hwnd)?;
        return Some((
            [left, top, width.max(10), height.max(10)],
            "window scan".to_string(),
        ));
    }
    None
}

fn frame_for(
    macro_def: &Macro,
    index: usize,
    runner: &crate::models::ipc::RunnerSnapshot,
    profile_name: &str,
) -> Option<VisualizerFrame> {
    let (rect, detail) = scan_box(macro_def)?;
    let worker = runner
        .workers
        .iter()
        .find(|worker| worker.profile_name == profile_name && worker.macro_name == macro_def.name)
        .or_else(|| {
            runner
                .workers
                .iter()
                .find(|worker| worker.macro_name == macro_def.name)
        });
    let state = worker
        .map(|worker| worker.state)
        .unwrap_or(RunnerState::Off);
    let cooldown = worker
        .map(|worker| worker.cooldown_remaining.max(0.0))
        .unwrap_or(0.0);
    let (badge, color_token, dashed, line_width) = match state {
        RunnerState::Run => ("RUN".to_string(), "--status-active".to_string(), false, 3),
        RunnerState::Cd => (
            format!("CD ({cooldown:.1}s)"),
            "--status-warning".to_string(),
            true,
            2,
        ),
        RunnerState::On => (
            "ON".to_string(),
            ON_COLORS[index % ON_COLORS.len()].to_string(),
            false,
            2,
        ),
        RunnerState::Off => ("OFF".to_string(), "--text-muted".to_string(), true, 2),
    };
    let mut label = format!("[{badge}] {}", macro_def.name);
    if !detail.is_empty() {
        label.push_str(" - ");
        label.push_str(&detail);
    }
    Some(VisualizerFrame {
        macro_name: macro_def.name.clone(),
        state,
        cooldown,
        rect,
        label,
        detail: if detail.is_empty() {
            None
        } else {
            Some(detail)
        },
        color_token,
        dashed,
        line_width,
    })
}

pub fn compute_frames(state: &AppState) -> Vec<VisualizerFrame> {
    let profile = state.active_profile();
    let runner = state.runner.snapshot();
    let mut frames = Vec::new();
    for (index, macro_def) in profile.macros.iter().enumerate() {
        if let Some(frame) = frame_for(macro_def, index, &runner, &profile.name) {
            frames.push(frame);
        }
    }
    frames
}

struct VisualizerTask {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

fn visualizer_task() -> &'static Mutex<Option<VisualizerTask>> {
    static TASK: OnceLock<Mutex<Option<VisualizerTask>>> = OnceLock::new();
    TASK.get_or_init(|| Mutex::new(None))
}

/// Start emitting `visualizer-frames` every 150 ms until stopped.
pub fn start_visualizer(app: AppHandle) {
    stop_visualizer();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let spawned = std::thread::Builder::new()
        .name("scan-visualizer".to_string())
        .spawn(move || {
            while !stop_thread.load(Ordering::SeqCst) {
                let enabled = app
                    .state::<AppState>()
                    .visualizer_enabled
                    .load(Ordering::SeqCst);
                let frames = if enabled {
                    let state = app.state::<AppState>();
                    compute_frames(&state)
                } else {
                    Vec::new()
                };
                let _ = app.emit("visualizer-frames", VisualizerFrames { enabled, frames });
                let deadline = Instant::now() + Duration::from_millis(150);
                while !stop_thread.load(Ordering::SeqCst) && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        });
    if let Ok(handle) = spawned {
        if let Ok(mut slot) = visualizer_task().lock() {
            *slot = Some(VisualizerTask {
                stop,
                handle: Some(handle),
            });
        }
    }
}

/// Stop the visualizer emitter thread.
pub fn stop_visualizer() {
    if let Ok(mut slot) = visualizer_task().lock() {
        if let Some(mut task) = slot.take() {
            task.stop.store(true, Ordering::SeqCst);
            if let Some(handle) = task.handle.take() {
                let _ = handle.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ipc::{RunnerSnapshot, WorkerStatus};

    fn monitor_macro(name: &str, mode: &str) -> Macro {
        let mut macro_def = Macro::default_enabled(name);
        macro_def.trigger.mode = mode.to_string();
        macro_def.trigger.target_window = FULL_MONITOR_TARGET.to_string();
        macro_def.trigger.region = Some([10, 20, 30, 40]);
        macro_def
    }

    fn worker(macro_name: &str, state: RunnerState, cooldown: f64) -> RunnerSnapshot {
        RunnerSnapshot {
            paused: false,
            workers: vec![WorkerStatus {
                profile_name: "Main".to_string(),
                macro_name: macro_name.to_string(),
                state,
                cooldown_remaining: cooldown,
                cooldown_until_ms: None,
                running_actions: false,
                last_run: None,
            }],
        }
    }

    #[test]
    fn delay_macros_are_never_drawn() {
        assert!(scan_box(&monitor_macro("Delay", "delay")).is_none());
    }

    #[test]
    fn monitor_region_uses_stored_coordinates_for_full_monitor() {
        let boxed = scan_box(&monitor_macro("Image", "image")).expect("box");
        assert_eq!(boxed.0, [10, 20, 30, 40]);
        assert_eq!(boxed.1, "");

        let text_box = scan_box(&monitor_macro("Text", "text_absent")).expect("box");
        assert_eq!(text_box.0, [10, 20, 30, 40]);
        assert_eq!(text_box.1, "text");
    }

    #[test]
    fn whole_screen_scan_requires_a_fresh_match() {
        clear_match("vis-test-image");
        let mut image_macro = monitor_macro("vis-test-image", "image");
        image_macro.trigger.scan_whole_screen = true;
        assert!(scan_box(&image_macro).is_none());

        record_match("vis-test-image", [100, 200, 50, 40], 0.934);
        let boxed = scan_box(&image_macro).expect("box");
        assert_eq!(boxed.0, [100, 200, 50, 40]);
        assert_eq!(boxed.1, "match 0.93");

        clear_match("vis-test-image");
        assert!(scan_box(&image_macro).is_none());
    }

    #[test]
    fn whole_screen_text_scan_uses_text_detail() {
        let mut text_macro = monitor_macro("vis-test-text", "text");
        text_macro.trigger.scan_whole_screen = true;
        record_match("vis-test-text", [5, 6, 7, 8], 1.0);
        let boxed = scan_box(&text_macro).expect("box");
        assert_eq!(boxed.1, "text match");
        clear_match("vis-test-text");
    }

    #[test]
    fn whole_screen_absent_modes_are_not_drawn() {
        let mut absent = monitor_macro("vis-test-absent", "image_absent");
        absent.trigger.scan_whole_screen = true;
        record_match("vis-test-absent", [1, 2, 3, 4], 0.9);
        assert!(scan_box(&absent).is_none());
        clear_match("vis-test-absent");
    }

    #[test]
    fn frame_labels_and_state_colors_follow_contract() {
        let macro_def = monitor_macro("Test Macro", "image");
        let run = frame_for(
            &macro_def,
            0,
            &worker("Test Macro", RunnerState::Run, 0.0),
            "Main",
        )
        .expect("frame");
        assert_eq!(run.label, "[RUN] Test Macro");
        assert_eq!(run.color_token, "--status-active");
        assert!(!run.dashed);
        assert_eq!(run.line_width, 3);
        assert!(run.detail.is_none());

        let cd = frame_for(
            &macro_def,
            0,
            &worker("Test Macro", RunnerState::Cd, 1.24),
            "Main",
        )
        .expect("frame");
        assert_eq!(cd.label, "[CD (1.2s)] Test Macro");
        assert_eq!(cd.color_token, "--status-warning");
        assert!(cd.dashed);

        let off = frame_for(&macro_def, 0, &RunnerSnapshot::default(), "Main").expect("frame");
        assert_eq!(off.label, "[OFF] Test Macro");
        assert_eq!(off.color_token, "--text-muted");
        assert!(off.dashed);

        let text_macro = monitor_macro("Text Macro", "text");
        let on = frame_for(
            &text_macro,
            1,
            &worker("Text Macro", RunnerState::On, 0.0),
            "Main",
        )
        .expect("frame");
        assert_eq!(on.label, "[ON] Text Macro - text");
        assert_eq!(on.color_token, ON_COLORS[1]);
        assert_eq!(on.detail.as_deref(), Some("text"));
    }
}
