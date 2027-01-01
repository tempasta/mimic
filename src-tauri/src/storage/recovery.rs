use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::Result;
use tauri::{AppHandle, Emitter, Manager};

use crate::app_state::AppState;
use crate::models::profile::StateFile;
use crate::paths;

static AUTOSAVE_STARTED: AtomicBool = AtomicBool::new(false);

pub fn load_recovery() -> Result<Option<StateFile>> {
    let path = paths::recovery_file();
    if !path.exists() {
        return Ok(None);
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            crate::logging::file_log(
                "WARNING",
                &format!("Failed to load recovery snapshot: {error}"),
            );
            return Ok(None);
        }
    };
    let parsed = serde_json::from_str::<serde_json::Value>(&text)
        .map_err(anyhow::Error::from)
        .and_then(super::state_store::state_from_value);
    match parsed {
        Ok(state) => Ok(Some(state)),
        Err(error) => {
            crate::logging::file_log(
                "WARNING",
                &format!("Failed to load recovery snapshot: {error}"),
            );
            Ok(None)
        }
    }
}

pub fn write_recovery(state: &StateFile) -> Result<()> {
    if let Err(error) = paths::ensure_data_dirs() {
        crate::logging::file_log(
            "WARNING",
            &format!("Failed to write recovery snapshot: {error}"),
        );
        return Ok(());
    }
    let path = paths::recovery_file();
    if let Err(error) = paths::atomic_write_json(&path, state) {
        crate::logging::file_log(
            "WARNING",
            &format!("Failed to write recovery snapshot: {error}"),
        );
    }
    Ok(())
}

pub fn clear_recovery() -> Result<()> {
    let path = paths::recovery_file();
    if let Err(error) = std::fs::remove_file(&path) {
        if error.kind() != std::io::ErrorKind::NotFound {
            crate::logging::file_log(
                "WARNING",
                &format!("Failed to clear recovery snapshot: {error}"),
            );
        }
    }
    Ok(())
}

pub fn start_autosave(app: AppHandle) {
    if AUTOSAVE_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("mimic-autosave".to_string())
        .spawn(move || {
            loop {
                let seconds = {
                    let state = app.state::<AppState>();
                    state
                        .settings
                        .lock()
                        .map(|settings| settings.autosave_seconds)
                        .unwrap_or(20)
                        .max(5)
                };
                std::thread::sleep(Duration::from_secs(seconds as u64));
                let state = app.state::<AppState>();
                if !state.is_dirty() {
                    continue;
                }
                let snapshot = match state.state.lock() {
                    Ok(state_file) if !state_file.profiles.is_empty() => StateFile {
                        version: crate::models::constants::STATE_VERSION,
                        active_profile: state_file.active_profile.clone(),
                        profiles: state_file.profiles.clone(),
                    },
                    _ => continue,
                };
                if write_recovery(&snapshot).is_ok() {
                    let was_available = state.recovery_available.swap(true, Ordering::SeqCst);
                    if !was_available {
                        let _ =
                            app.emit("recovery-changed", serde_json::json!({ "available": true }));
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::profile::{Macro, Profile};

    #[test]
    fn recovery_round_trip_and_clear() {
        let _env = paths::test_data_dir();
        let snapshot = StateFile {
            version: 1,
            active_profile: "Game".to_string(),
            profiles: vec![Profile {
                name: "Game".to_string(),
                macros: vec![Macro::default_enabled("farm")],
            }],
        };
        write_recovery(&snapshot).expect("write");
        let loaded = load_recovery().expect("load").expect("some");
        assert_eq!(loaded.active_profile, "Game");
        assert_eq!(loaded.profiles[0].macros[0].name, "farm");
        clear_recovery().expect("clear");
        assert!(load_recovery().expect("load").is_none());
    }

    #[test]
    fn invalid_active_profile_in_recovery_falls_back() {
        let _env = paths::test_data_dir();
        paths::ensure_data_dirs().expect("dirs");
        std::fs::write(
            paths::recovery_file(),
            r#"{"version":1,"active_profile":"Nope","profiles":[{"name":"A","macros":[]}]}"#,
        )
        .expect("write");
        let loaded = load_recovery().expect("load").expect("some");
        assert_eq!(loaded.active_profile, "A");
    }

    #[test]
    fn corrupt_recovery_returns_none() {
        let _env = paths::test_data_dir();
        paths::ensure_data_dirs().expect("dirs");
        std::fs::write(paths::recovery_file(), "{ broken").expect("write");
        assert!(load_recovery().expect("load").is_none());
    }
}
