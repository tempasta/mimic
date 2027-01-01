//! Global hotkey polling via GetAsyncKeyState.
//!
//! Works system-wide without a message loop, so per-macro hotkeys and the
//! global pause key fire even while the app is not focused.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tauri::{AppHandle, Manager};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

use crate::app_state::AppState;
use crate::runner::log_state;
use crate::vision::targets;

const POLL_INTERVAL_MS: u64 = 40;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HotkeyKey {
    pub mods: Vec<String>,
    pub vk: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum HotkeyAction {
    Pause,
    ToggleMacro { profile: String, macro_name: String },
}

#[derive(Debug, Clone)]
struct Binding {
    key: HotkeyKey,
    action: HotkeyAction,
}

fn modifier_keys(name: &str) -> Option<&'static [i32]> {
    match name {
        "ctrl" | "control" => Some(&[0x11, 0xA2, 0xA3]),
        "alt" => Some(&[0x12, 0xA4, 0xA5]),
        "shift" => Some(&[0x10, 0xA0, 0xA1]),
        "win" => Some(&[0x5B, 0x5C]),
        _ => None,
    }
}

fn special_vk(name: &str) -> Option<i32> {
    let code = match name {
        "space" => 0x20,
        "tab" => 0x09,
        "enter" | "return" => 0x0D,
        "esc" | "escape" => 0x1B,
        "backspace" => 0x08,
        "delete" => 0x2E,
        "insert" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "up" => 0x26,
        "down" => 0x28,
        "left" => 0x25,
        "right" => 0x27,
        "pause" => 0x13,
        _ => {
            let digits = name.strip_prefix('f')?;
            let number: i32 = digits.parse().ok()?;
            if (1..=24).contains(&number) {
                return Some(0x6F + number);
            }
            return None;
        }
    };
    Some(code)
}

fn canonical_modifier(name: &str) -> Option<&'static str> {
    match name {
        "ctrl" | "control" => Some("ctrl"),
        "alt" => Some("alt"),
        "shift" => Some("shift"),
        "win" => Some("win"),
        _ => None,
    }
}

/// Parse a hotkey spec into canonical modifiers and a virtual-key code.
pub fn parse_hotkey(spec: &str) -> Option<HotkeyKey> {
    let parts: Vec<String> = spec
        .split('+')
        .map(|part| part.trim().to_lowercase())
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }
    let mut mods = Vec::new();
    let mut vk: Option<i32> = None;
    for part in parts {
        if let Some(canonical) = canonical_modifier(&part) {
            if !mods.iter().any(|existing| existing == canonical) {
                mods.push(canonical.to_string());
            }
        } else if let Some(code) = special_vk(&part) {
            vk = Some(code);
        } else if part.chars().count() == 1 && part.chars().all(|ch| ch.is_ascii_alphanumeric()) {
            let ch = part.chars().next()?;
            vk = Some(ch.to_ascii_uppercase() as i32);
        } else {
            return None;
        }
    }
    let vk = vk?;
    mods.sort();
    Some(HotkeyKey { mods, vk })
}

fn key_down(vk: i32) -> bool {
    // PORT NOTE: GetAsyncKeyState returns the high bit when the key is down.
    let state = unsafe { GetAsyncKeyState(vk) } as u16;
    state & 0x8000 != 0
}

fn modifiers_down(mods: &[String]) -> bool {
    mods.iter().all(|name| {
        modifier_keys(name)
            .map(|keys| keys.iter().any(|&vk| key_down(vk)))
            .unwrap_or(false)
    })
}

fn collect_bindings(app: &AppHandle) -> Vec<Binding> {
    let app_state = app.state::<AppState>();
    let pause_spec = app_state
        .settings
        .lock()
        .map(|settings| settings.pause_hotkey.trim().to_string())
        .unwrap_or_default();
    let profile_name = app_state.active_profile_name();
    let macros = app_state.active_profile().macros;

    let mut bindings: Vec<Binding> = Vec::new();
    let mut add = |spec: &str, action: HotkeyAction| {
        if let Some(key) = parse_hotkey(spec) {
            if let Some(existing) = bindings.iter_mut().find(|binding| binding.key == key) {
                existing.action = action;
            } else {
                bindings.push(Binding { key, action });
            }
        }
    };
    if !pause_spec.is_empty() {
        add(&pause_spec, HotkeyAction::Pause);
    }
    for macro_def in macros {
        let spec = macro_def.hotkey.trim();
        if !spec.is_empty() {
            add(
                spec,
                HotkeyAction::ToggleMacro {
                    profile: profile_name.clone(),
                    macro_name: macro_def.name,
                },
            );
        }
    }
    bindings
}

fn handle_action(app: &AppHandle, action: &HotkeyAction) {
    let app_state = app.state::<AppState>();
    let state: &AppState = &app_state;
    match action {
        HotkeyAction::Pause => {
            let snapshot = state.runner.toggle_pause_all();
            log_state(
                state,
                if snapshot.paused {
                    "Paused all macros."
                } else {
                    "Resumed all macros."
                },
                None,
            );
        }
        HotkeyAction::ToggleMacro {
            profile,
            macro_name,
        } => {
            let macro_def = state.state.lock().ok().and_then(|state_file| {
                state_file
                    .profiles
                    .iter()
                    .find(|profile_def| profile_def.name == *profile)
                    .and_then(|profile_def| {
                        profile_def
                            .macros
                            .iter()
                            .find(|macro_def| macro_def.name == *macro_name)
                            .cloned()
                    })
            });
            let Some(macro_def) = macro_def else {
                return;
            };
            let is_off = state.runner.macro_state(profile, macro_name)
                == crate::models::ipc::RunnerState::Off;
            if is_off {
                if let Some(reason) = targets::check_target_ready(&macro_def.trigger.target_window)
                {
                    log_state(
                        state,
                        format!("Hotkey: not starting '{}' - {}", macro_name, reason),
                        None,
                    );
                    return;
                }
            }
            if state.runner.is_enabled(profile, macro_name) {
                state.runner.stop_macro(profile, macro_name);
            } else {
                let _ = state.runner.start_macro(state, profile, macro_name);
            }
        }
    }
}

fn poll_loop(app: AppHandle, stop: Arc<AtomicBool>) {
    let mut pressed: HashMap<HotkeyKey, bool> = HashMap::new();
    while !stop.load(Ordering::SeqCst) {
        let bindings = collect_bindings(&app);
        for binding in &bindings {
            let active = key_down(binding.key.vk) && modifiers_down(&binding.key.mods);
            let was = pressed.get(&binding.key).copied().unwrap_or(false);
            if active && !was {
                handle_action(&app, &binding.action);
            }
            pressed.insert(binding.key.clone(), active);
        }
        pressed.retain(|key, _| bindings.iter().any(|binding| &binding.key == key));
        let mut slept = 0u64;
        while slept < POLL_INTERVAL_MS && !stop.load(Ordering::SeqCst) {
            let step = (POLL_INTERVAL_MS - slept).min(10);
            thread::sleep(Duration::from_millis(step));
            slept += step;
        }
    }
}

struct ThreadState {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

pub struct HotkeyManager {
    thread: Mutex<Option<ThreadState>>,
}

impl HotkeyManager {
    pub fn new() -> Self {
        Self {
            thread: Mutex::new(None),
        }
    }

    pub fn start(&self, app: AppHandle) {
        let Ok(mut slot) = self.thread.lock() else {
            return;
        };
        if let Some(existing) = slot.as_ref() {
            if existing
                .handle
                .as_ref()
                .is_some_and(|handle| !handle.is_finished())
            {
                return;
            }
        }
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();
        let handle = thread::Builder::new()
            .name("hotkeys".to_string())
            .spawn(move || poll_loop(app, stop_flag))
            .ok();
        *slot = Some(ThreadState { stop, handle });
    }

    pub fn stop(&self) {
        let taken = self.thread.lock().ok().and_then(|mut slot| slot.take());
        if let Some(mut state) = taken {
            state.stop.store(true, Ordering::SeqCst);
            if let Some(handle) = state.handle.take() {
                if handle.thread().id() != thread::current().id() {
                    let _ = handle.join();
                }
            }
        }
    }
}

impl Default for HotkeyManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hotkeys_like_python() {
        assert_eq!(
            parse_hotkey("ctrl+shift+f8"),
            Some(HotkeyKey {
                mods: vec!["ctrl".to_string(), "shift".to_string()],
                vk: 0x77
            })
        );
        assert_eq!(
            parse_hotkey("Control + Alt + Delete"),
            Some(HotkeyKey {
                mods: vec!["alt".to_string(), "ctrl".to_string()],
                vk: 0x2E
            })
        );
        assert_eq!(
            parse_hotkey("win+space"),
            Some(HotkeyKey {
                mods: vec!["win".to_string()],
                vk: 0x20
            })
        );
        assert_eq!(
            parse_hotkey("a"),
            Some(HotkeyKey {
                mods: Vec::new(),
                vk: b'A' as i32
            })
        );
        assert_eq!(parse_hotkey("ctrl+f24").map(|key| key.vk), Some(0x87));
        assert_eq!(parse_hotkey(""), None);
        assert_eq!(parse_hotkey("ctrl"), None);
        assert_eq!(parse_hotkey("ctrl+banana"), None);
        assert_eq!(parse_hotkey("ctrl+f25"), None);
    }
}
