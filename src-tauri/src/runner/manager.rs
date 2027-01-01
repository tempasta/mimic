//! Runner manager: worker lifecycle, pause state, and start-all planning.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use tauri::{AppHandle, Emitter};

use crate::app_state::AppState;
use crate::error::ApiError;
use crate::models::ipc::{
    AppSnapshot, BlockedMacro, MacroStateEvent, RunnerSnapshot, RunnerState, StartAllPlan,
    StartAllResult, WorkerStatus,
};
use crate::models::profile::Macro;
use crate::paths;
use crate::runner::log_state;
use crate::runner::worker::{Worker, WorkerControl, now_epoch};
use crate::vision::{health_check_macro, targets};

struct WorkerHandle {
    control: WorkerControl,
}

pub struct RunnerManager {
    workers: Mutex<BTreeMap<(String, String), WorkerHandle>>,
    paused: AtomicBool,
    app_handle: Mutex<Option<AppHandle>>,
}

impl Default for RunnerManager {
    fn default() -> Self {
        Self::new()
    }
}

impl RunnerManager {
    pub fn new() -> Self {
        Self {
            workers: Mutex::new(BTreeMap::new()),
            paused: AtomicBool::new(false),
            app_handle: Mutex::new(None),
        }
    }

    fn remember_app(&self, state: &AppState) {
        let handle = state.app_handle.lock().ok().and_then(|guard| guard.clone());
        if let Ok(mut slot) = self.app_handle.lock() {
            if handle.is_some() {
                *slot = handle;
            }
        }
    }

    fn emit_paused(&self, paused: bool) {
        let app = self.app_handle.lock().ok().and_then(|guard| guard.clone());
        if let Some(app) = app {
            let _ = app.emit("runner-paused", serde_json::json!({ "paused": paused }));
        }
    }

    fn emit_profiles_changed(state: &AppState) {
        let snapshot = match state.state.lock() {
            Ok(state_file) => AppSnapshot {
                state: state_file.clone(),
                dirty: state.is_dirty(),
                active_profile: state_file.active_profile.clone(),
            },
            Err(_) => return,
        };
        let app = state.app_handle.lock().ok().and_then(|guard| guard.clone());
        if let Some(app) = app {
            let _ = app.emit("profiles-changed", &snapshot);
        }
    }

    fn mark_macro_enabled(
        state: &AppState,
        profile_name: &str,
        macro_name: &str,
    ) -> Result<bool, ApiError> {
        let mut state_file = state
            .state
            .lock()
            .map_err(|_| ApiError::other("state lock poisoned"))?;
        let profile = state_file
            .profiles
            .iter_mut()
            .find(|profile| profile.name == profile_name)
            .ok_or_else(|| ApiError::not_found(format!("Profile '{}' not found.", profile_name)))?;
        let macro_def = profile
            .macros
            .iter_mut()
            .find(|macro_def| macro_def.name == macro_name)
            .ok_or_else(|| ApiError::not_found(format!("Macro '{}' not found.", macro_name)))?;
        if macro_def.enabled {
            return Ok(false);
        }
        macro_def.enabled = true;
        Ok(true)
    }

    fn emit_worker_off(&self, profile_name: &str, macro_name: &str, control: &WorkerControl) {
        let Some(app) = self.app_handle.lock().ok().and_then(|guard| guard.clone()) else {
            return;
        };
        let now = now_epoch();
        let event = MacroStateEvent {
            profile_name: profile_name.to_string(),
            macro_name: macro_name.to_string(),
            state: RunnerState::Off,
            cooldown_remaining: 0.0,
            cooldown_until_ms: None,
            running_actions: false,
            last_run: control.last_run(),
            timestamp: now,
        };
        let _ = app.emit("macro-state-changed", &event);
    }

    pub fn snapshot(&self) -> RunnerSnapshot {
        let now = now_epoch();
        let mut workers = Vec::new();
        if let Ok(map) = self.workers.lock() {
            for ((profile_name, macro_name), handle) in map.iter() {
                if !handle.control.is_active() {
                    continue;
                }
                let until = handle.control.cooldown_until();
                workers.push(WorkerStatus {
                    profile_name: profile_name.clone(),
                    macro_name: macro_name.clone(),
                    state: handle.control.state(now),
                    cooldown_remaining: handle.control.cooldown_remaining(now),
                    cooldown_until_ms: if until > 0.0 {
                        Some((until * 1000.0) as u64)
                    } else {
                        None
                    },
                    running_actions: handle.control.running.load(Ordering::SeqCst),
                    last_run: handle.control.last_run(),
                });
            }
        }
        RunnerSnapshot {
            paused: self.paused.load(Ordering::SeqCst),
            workers,
        }
    }

    pub fn stop_all(&self) {
        let removed: Vec<((String, String), WorkerHandle)> = match self.workers.lock() {
            Ok(mut map) => std::mem::take(&mut *map).into_iter().collect(),
            Err(_) => Vec::new(),
        };
        for ((profile_name, macro_name), handle) in removed {
            handle.control.stop();
            self.emit_worker_off(&profile_name, &macro_name, &handle.control);
        }
        let was_paused = self.paused.swap(false, Ordering::SeqCst);
        if was_paused {
            self.emit_paused(false);
        }
    }

    pub fn stop_macro(&self, profile_name: &str, macro_name: &str) {
        let removed = match self.workers.lock() {
            Ok(mut map) => map.remove(&(profile_name.to_string(), macro_name.to_string())),
            Err(_) => None,
        };
        if let Some(handle) = removed {
            handle.control.stop();
            self.emit_worker_off(profile_name, macro_name, &handle.control);
        }
    }

    pub(crate) fn is_enabled(&self, profile_name: &str, macro_name: &str) -> bool {
        self.workers
            .lock()
            .ok()
            .and_then(|map| {
                map.get(&(profile_name.to_string(), macro_name.to_string()))
                    .map(|handle| handle.control.is_active())
            })
            .unwrap_or(false)
    }

    fn find_macro(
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
            .ok_or_else(|| ApiError::not_found(format!("Profile '{}' not found.", profile_name)))?;
        profile
            .macros
            .iter()
            .find(|macro_def| macro_def.name == macro_name)
            .cloned()
            .ok_or_else(|| ApiError::not_found(format!("Macro '{}' not found.", macro_name)))
    }

    fn spawn_worker(&self, state: &AppState, profile_name: &str, macro_def: &Macro, once: bool) {
        self.stop_macro(profile_name, &macro_def.name);
        let control = WorkerControl::new();
        control
            .paused
            .store(self.paused.load(Ordering::SeqCst), Ordering::SeqCst);
        let app = state.app_handle.lock().ok().and_then(|guard| guard.clone());
        self.remember_app(state);
        let capture = state.capture.clone();
        let key = (profile_name.to_string(), macro_def.name.clone());
        if let Ok(mut map) = self.workers.lock() {
            map.insert(
                key.clone(),
                WorkerHandle {
                    control: control.clone(),
                },
            );
        }
        let worker_control = control.clone();
        let worker = Worker::new(
            profile_name.to_string(),
            macro_def.clone(),
            worker_control,
            app,
            capture,
            once,
        );
        let spawn_result = thread::Builder::new()
            .name(format!("macro-{}", macro_def.name))
            .spawn(move || worker.run());
        if spawn_result.is_err() {
            control.stop();
            if let Ok(mut map) = self.workers.lock() {
                map.remove(&key);
            }
        }
    }

    pub fn start_macro(
        &self,
        state: &AppState,
        profile_name: &str,
        macro_name: &str,
    ) -> Result<RunnerSnapshot, ApiError> {
        let mut macro_def = Self::find_macro(state, profile_name, macro_name)?;
        if let Some(reason) = targets::check_target_ready(&macro_def.trigger.target_window) {
            return Err(ApiError::blocked(reason));
        }
        if Self::mark_macro_enabled(state, profile_name, macro_name)? {
            macro_def.enabled = true;
            state.set_dirty(true);
            Self::emit_profiles_changed(state);
        }
        self.remember_app(state);
        self.spawn_worker(state, profile_name, &macro_def, false);
        Ok(self.snapshot())
    }

    pub fn toggle_macro(
        &self,
        state: &AppState,
        profile_name: &str,
        macro_name: &str,
    ) -> Result<RunnerSnapshot, ApiError> {
        if self.is_enabled(profile_name, macro_name) {
            self.stop_macro(profile_name, macro_name);
            return Ok(self.snapshot());
        }
        self.start_macro(state, profile_name, macro_name)
    }

    pub fn run_once(
        &self,
        state: &AppState,
        profile_name: &str,
        macro_name: &str,
    ) -> Result<RunnerSnapshot, ApiError> {
        let macro_def = Self::find_macro(state, profile_name, macro_name)?;
        if let Some(reason) = targets::check_target_ready(&macro_def.trigger.target_window) {
            return Err(ApiError::blocked(reason));
        }
        self.remember_app(state);
        self.spawn_worker(state, profile_name, &macro_def, true);
        log_state(
            state,
            format!("Run-once started for '{}'.", macro_def.name),
            None,
        );
        Ok(self.snapshot())
    }

    fn build_start_all_plan(
        &self,
        state: &AppState,
        profile_name: &str,
        log_blocked: bool,
    ) -> (StartAllPlan, usize) {
        self.remember_app(state);
        let macros: Vec<Macro> = match state.state.lock() {
            Ok(state_file) => state_file
                .profiles
                .iter()
                .find(|profile| profile.name == profile_name)
                .map(|profile| {
                    profile
                        .macros
                        .iter()
                        .filter(|macro_def| macro_def.enabled)
                        .cloned()
                        .collect()
                })
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        let enabled_count = macros.len();
        let base_dir = paths::base_dir();
        let mut blocked = Vec::new();
        let mut runnable = Vec::new();
        let mut health_issues = Vec::new();
        for macro_def in macros {
            if let Some(reason) = targets::check_target_ready(&macro_def.trigger.target_window) {
                if log_blocked {
                    log_state(
                        state,
                        format!("Not started '{}': {}", macro_def.name, reason),
                        None,
                    );
                }
                blocked.push(BlockedMacro {
                    macro_name: macro_def.name,
                    reason,
                });
                continue;
            }
            for issue in health_check_macro(&macro_def, &base_dir) {
                health_issues.push(format!("{}: {}", macro_def.name, issue));
            }
            runnable.push(macro_def.name);
        }
        (
            StartAllPlan {
                blocked,
                runnable,
                health_issues,
            },
            enabled_count,
        )
    }

    pub fn prepare_start_all(&self, state: &AppState, profile_name: &str) -> StartAllPlan {
        self.build_start_all_plan(state, profile_name, true).0
    }

    pub fn start_all(
        &self,
        state: &AppState,
        profile_name: &str,
        proceed_with_issues: bool,
    ) -> Result<StartAllResult, ApiError> {
        let (plan, enabled_count) = self.build_start_all_plan(state, profile_name, false);
        if plan.runnable.is_empty() {
            return Ok(StartAllResult {
                started: 0,
                enabled_count,
                snapshot: self.snapshot(),
            });
        }
        if !plan.health_issues.is_empty() && !proceed_with_issues {
            return Err(ApiError::needs_confirmation(
                "Issues were found. Start all enabled macros anyway?",
                plan.health_issues,
            ));
        }
        self.remember_app(state);
        let mut started = 0usize;
        for name in &plan.runnable {
            if let Ok(macro_def) = Self::find_macro(state, profile_name, name) {
                self.spawn_worker(state, profile_name, &macro_def, false);
                started += 1;
            }
        }
        log_state(
            state,
            format!("Started {} of {} enabled macro(s).", started, enabled_count),
            None,
        );
        Ok(StartAllResult {
            started,
            enabled_count,
            snapshot: self.snapshot(),
        })
    }

    pub fn set_pause_all(&self, paused: bool) -> RunnerSnapshot {
        let previous = self.paused.swap(paused, Ordering::SeqCst);
        if let Ok(map) = self.workers.lock() {
            for handle in map.values() {
                handle.control.paused.store(paused, Ordering::SeqCst);
            }
        }
        if previous != paused {
            self.emit_paused(paused);
        }
        self.snapshot()
    }

    pub fn toggle_pause_all(&self) -> RunnerSnapshot {
        let paused = !self.paused.load(Ordering::SeqCst);
        self.set_pause_all(paused)
    }

    pub fn macro_state(&self, profile_name: &str, macro_name: &str) -> RunnerState {
        let now = now_epoch();
        self.workers
            .lock()
            .ok()
            .and_then(|map| {
                map.get(&(profile_name.to_string(), macro_name.to_string()))
                    .map(|handle| handle.control.state(now))
            })
            .unwrap_or(RunnerState::Off)
    }
}
