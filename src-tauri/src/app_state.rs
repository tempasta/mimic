use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::Result;
use tauri::AppHandle;
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW};
use windows::core::w;

use crate::logging::LogBuffer;
use crate::models::ipc::{RecoveryInfo, UpdaterState};
use crate::models::profile::{Profile, StateFile};
use crate::models::settings::AppSettings;
use crate::models::stats::StatsFile;
use crate::models::theme::{self, ThemeDefinition};
use crate::runner::{HotkeyManager, RunnerManager};
use crate::storage::StorageService;
use crate::vision::{CaptureCache, OverlayRegistry};

pub const SINGLE_INSTANCE_PORT: u16 = 48765;

pub fn acquire_single_instance() -> Option<TcpListener> {
    TcpListener::bind(("127.0.0.1", SINGLE_INSTANCE_PORT)).ok()
}

pub fn show_already_running() {
    unsafe {
        let _ = MessageBoxW(
            None,
            w!("Mimic is already running."),
            w!("Already Running"),
            MB_OK | MB_ICONWARNING,
        );
    }
}

#[derive(Debug, Clone)]
pub struct UndoSnapshot {
    pub state: StateFile,
    pub active_profile: String,
    pub macro_name: Option<String>,
}

pub struct AppState {
    pub storage: Arc<StorageService>,
    pub state: Mutex<StateFile>,
    pub selected_macro: Mutex<Option<String>>,
    pub dirty: AtomicBool,
    pub undo_stack: Mutex<Vec<UndoSnapshot>>,
    pub redo_stack: Mutex<Vec<UndoSnapshot>>,
    pub settings: Mutex<AppSettings>,
    pub stats: Mutex<StatsFile>,
    pub logs: Mutex<LogBuffer>,
    pub themes: Vec<ThemeDefinition>,
    pub active_theme: Mutex<ThemeDefinition>,
    pub runner: Arc<RunnerManager>,
    pub capture: Arc<CaptureCache>,
    pub hotkeys: Arc<HotkeyManager>,
    pub overlays: Mutex<OverlayRegistry>,
    pub visualizer_enabled: AtomicBool,
    pub recovery_available: AtomicBool,
    pub single_instance: Mutex<Option<TcpListener>>,
    pub app_handle: Mutex<Option<AppHandle>>,
    pub updater: Mutex<UpdaterState>,
}

impl AppState {
    pub fn new(app_handle: Option<AppHandle>) -> Result<Self> {
        let storage = Arc::new(StorageService::new()?);
        let settings = crate::storage::settings_store::load_settings().unwrap_or_default();
        let state = crate::storage::state_store::load_state().unwrap_or_default();
        let stats = crate::storage::stats_store::load_stats().unwrap_or_default();
        let themes = theme::all_themes();
        let active_theme = theme::get_theme(&settings.theme);
        let capture = Arc::new(CaptureCache::new());
        capture.set_interval(settings.capture_interval);
        let recovery_available = crate::storage::recovery::load_recovery()
            .ok()
            .flatten()
            .is_some();
        Ok(Self {
            storage,
            state: Mutex::new(state),
            selected_macro: Mutex::new(None),
            dirty: AtomicBool::new(false),
            undo_stack: Mutex::new(Vec::new()),
            redo_stack: Mutex::new(Vec::new()),
            settings: Mutex::new(settings),
            stats: Mutex::new(stats),
            logs: Mutex::new(LogBuffer::default()),
            themes,
            active_theme: Mutex::new(active_theme),
            runner: Arc::new(RunnerManager::new()),
            capture,
            hotkeys: Arc::new(HotkeyManager::new()),
            overlays: Mutex::new(OverlayRegistry::default()),
            visualizer_enabled: AtomicBool::new(false),
            recovery_available: AtomicBool::new(recovery_available),
            single_instance: Mutex::new(None),
            app_handle: Mutex::new(app_handle),
            updater: Mutex::new(UpdaterState::default()),
        })
    }

    pub fn active_profile_name(&self) -> String {
        self.state
            .lock()
            .map(|state| state.active_profile.clone())
            .unwrap_or_else(|_| "Default".to_string())
    }

    pub fn active_profile(&self) -> Profile {
        self.state
            .lock()
            .ok()
            .and_then(|state| {
                let active = state.active_profile.clone();
                state
                    .profiles
                    .iter()
                    .find(|profile| profile.name == active)
                    .cloned()
                    .or_else(|| state.profiles.first().cloned())
            })
            .unwrap_or_else(|| Profile::new("Default"))
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty.load(Ordering::SeqCst)
    }

    pub fn set_dirty(&self, dirty: bool) {
        self.dirty.store(dirty, Ordering::SeqCst);
    }

    pub fn recovery_info(&self) -> RecoveryInfo {
        RecoveryInfo {
            available: self.recovery_available.load(Ordering::SeqCst),
        }
    }

    pub fn set_single_instance(&self, listener: TcpListener) {
        if let Ok(mut guard) = self.single_instance.lock() {
            *guard = Some(listener);
        }
    }

    pub fn shutdown(&self) {
        self.visualizer_enabled.store(false, Ordering::SeqCst);
        self.runner.stop_all();
        self.hotkeys.stop();
        self.capture.stop_all();
        if let Ok(settings) = self.settings.lock() {
            let _ = crate::storage::settings_store::save_settings(&settings);
        }
        if let Ok(stats) = self.stats.lock() {
            let _ = crate::storage::stats_store::save_stats(&stats);
        }
    }
}
