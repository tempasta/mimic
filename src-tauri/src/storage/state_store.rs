use anyhow::{Context, Result, anyhow};
use serde_json::{Map, Value};

use crate::models::constants::STATE_VERSION;
use crate::models::profile::{Macro, Profile, StateFile};
use crate::paths;

fn value_as_u32(value: Option<&Value>) -> u32 {
    value
        .and_then(Value::as_u64)
        .map(|number| number.min(u32::MAX as u64) as u32)
        .unwrap_or(0)
}

fn normalize_region(value: &Value) -> Value {
    let Some(items) = value.as_array() else {
        return Value::Null;
    };
    if items.len() != 4 {
        return Value::Null;
    }
    let mut out = Vec::with_capacity(4);
    for item in items {
        let Some(number) = item.as_i64() else {
            return Value::Null;
        };
        let Ok(number) = i32::try_from(number) else {
            return Value::Null;
        };
        out.push(Value::Number(number.into()));
    }
    Value::Array(out)
}

fn normalize_window_size(value: &Value) -> Value {
    let Some(items) = value.as_array() else {
        return Value::Null;
    };
    if items.len() != 2 {
        return Value::Null;
    }
    let mut out = Vec::with_capacity(2);
    for item in items {
        let Some(number) = item.as_u64() else {
            return Value::Null;
        };
        let Ok(number) = u32::try_from(number) else {
            return Value::Null;
        };
        out.push(Value::Number(number.into()));
    }
    Value::Array(out)
}

fn normalize_trigger_value(value: Option<&Value>) -> Result<Value> {
    let mut object = match value {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(map)) => map.clone(),
        Some(_) => return Err(anyhow!("trigger is not an object")),
    };
    let mode_ok = object
        .get("mode")
        .and_then(Value::as_str)
        .is_some_and(|mode| !mode.is_empty());
    if !mode_ok {
        object.insert("mode".to_string(), Value::String("image".to_string()));
    }
    let paths_ok = matches!(object.get("template_paths"), Some(Value::Array(_)));
    if !paths_ok {
        object.insert("template_paths".to_string(), Value::Array(Vec::new()));
    } else if let Some(Value::Array(items)) = object.get("template_paths") {
        let filtered: Vec<Value> = items
            .iter()
            .filter(|item| item.is_string())
            .cloned()
            .collect();
        object.insert("template_paths".to_string(), Value::Array(filtered));
    }
    if let Some(region) = object.get("region").cloned() {
        object.insert("region".to_string(), normalize_region(&region));
    }
    if let Some(window_size) = object.get("window_size").cloned() {
        object.insert(
            "window_size".to_string(),
            normalize_window_size(&window_size),
        );
    }
    Ok(Value::Object(object))
}

fn action_from_value(value: Value) -> Result<crate::models::action::Action> {
    let object = value
        .as_object()
        .ok_or_else(|| anyhow!("action is not an object"))?;
    let action_type = object
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("action type missing"))?
        .to_string();
    let params = match object.get("params") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(map)) => map.clone(),
        Some(_) => return Err(anyhow!("action params is not an object")),
    };
    Ok(crate::models::action::Action {
        action_type,
        params,
    })
}

pub(crate) fn macro_from_value(mut value: Value) -> Result<Macro> {
    let object = value
        .as_object_mut()
        .ok_or_else(|| anyhow!("macro is not an object"))?;
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("macro name missing"))?
        .to_string();
    let enabled = match object.get("enabled") {
        None => true,
        Some(Value::Bool(flag)) => *flag,
        Some(_) => true,
    };
    let hotkey = match object.get("hotkey") {
        Some(Value::String(text)) => text.clone(),
        _ => String::new(),
    };
    let last_run = object
        .get("last_run")
        .and_then(Value::as_f64)
        .filter(|number| number.is_finite())
        .unwrap_or(0.0);
    let trigger = normalize_trigger_value(object.get("trigger"))?;
    let actions = match object.get("actions") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(action_from_value(item.clone())?);
            }
            out
        }
        Some(_) => return Err(anyhow!("macro actions is not an array")),
    };
    let macro_value = serde_json::json!({
        "name": name,
        "enabled": enabled,
        "hotkey": hotkey,
        "last_run": last_run,
        "trigger": trigger,
        "actions": actions.iter().map(|action| serde_json::json!({
            "type": action.action_type,
            "params": action.params,
        })).collect::<Vec<_>>(),
    });
    let macro_def: Macro =
        serde_json::from_value(macro_value).map_err(|error| anyhow!("invalid macro: {error}"))?;
    Ok(macro_def)
}

fn profile_from_value(value: Value) -> Result<Profile> {
    let object = value
        .as_object()
        .ok_or_else(|| anyhow!("profile is not an object"))?;
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("profile name missing"))?
        .to_string();
    let macros = match object.get("macros") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(macro_from_value(item.clone())?);
            }
            out
        }
        Some(_) => return Err(anyhow!("profile macros is not an array")),
    };
    Ok(Profile { name, macros })
}

pub(crate) fn state_from_value(value: Value) -> Result<StateFile> {
    let object = value
        .as_object()
        .ok_or_else(|| anyhow!("state file is not an object"))?;
    let version = match value_as_u32(object.get("version")) {
        0 => STATE_VERSION,
        other => other,
    };
    let active_profile = object
        .get("active_profile")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let profiles_value = object
        .get("profiles")
        .ok_or_else(|| anyhow!("state file contains no profiles"))?;
    let profiles_array = profiles_value
        .as_array()
        .ok_or_else(|| anyhow!("state file profiles is not an array"))?;
    if profiles_array.is_empty() {
        return Err(anyhow!("state file contains no profiles"));
    }
    let mut profiles = Vec::with_capacity(profiles_array.len());
    for item in profiles_array {
        profiles.push(profile_from_value(item.clone())?);
    }
    let active_profile = if !active_profile.is_empty()
        && profiles
            .iter()
            .any(|profile| profile.name == active_profile)
    {
        active_profile
    } else {
        profiles[0].name.clone()
    };
    Ok(StateFile {
        version,
        active_profile,
        profiles,
    })
}

fn backup_corrupt_state() {
    let path = paths::profiles_file();
    if !path.exists() {
        return;
    }
    let backup = std::path::PathBuf::from(format!("{}.bak", path.display()));
    if let Err(error) = std::fs::copy(&path, &backup) {
        crate::logging::file_log(
            "WARNING",
            &format!("Failed to back up corrupt state file: {error}"),
        );
    }
}

pub fn save_state(state: &StateFile) -> Result<()> {
    paths::ensure_data_dirs()?;
    let path = paths::profiles_file();
    paths::atomic_write_json(&path, state).with_context(|| format!("save state {}", path.display()))
}

pub fn load_state() -> Result<StateFile> {
    paths::ensure_data_dirs()?;
    let path = paths::profiles_file();
    if !path.exists() {
        let profiles = match super::legacy::migrate_legacy_profile()? {
            Some(profile) => vec![profile],
            None => vec![Profile::new("Default")],
        };
        let active_profile = profiles[0].name.clone();
        let state = StateFile {
            version: STATE_VERSION,
            active_profile,
            profiles,
        };
        save_state(&state)?;
        return Ok(state);
    }

    let parsed = std::fs::read_to_string(&path)
        .map_err(anyhow::Error::from)
        .and_then(|text| serde_json::from_str::<Value>(&text).map_err(anyhow::Error::from))
        .and_then(state_from_value);
    match parsed {
        Ok(state) => Ok(state),
        Err(error) => {
            crate::logging::file_log(
                "WARNING",
                &format!("Failed to load profiles state: {error}"),
            );
            backup_corrupt_state();
            if let Ok(Some(recovered)) = super::recovery::load_recovery() {
                save_state(&recovered)?;
                return Ok(recovered);
            }
            Ok(StateFile::default())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::recovery;

    fn make_profile(name: &str, macro_name: &str) -> Profile {
        Profile {
            name: name.to_string(),
            macros: vec![Macro::default_enabled(macro_name)],
        }
    }

    #[test]
    fn save_load_round_trip() {
        let _env = paths::test_data_dir();
        let state = StateFile {
            version: STATE_VERSION,
            active_profile: "Other".to_string(),
            profiles: vec![make_profile("Game", "farm"), make_profile("Other", "quest")],
        };
        save_state(&state).expect("save");
        assert!(paths::profiles_file().exists());
        let loaded = load_state().expect("load");
        assert_eq!(loaded.active_profile, "Other");
        let names: Vec<&str> = loaded.profiles.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Game", "Other"]);
        assert_eq!(loaded.profiles[0].macros[0].name, "farm");
        assert!(loaded.profiles[0].macros[0].enabled);
    }

    #[test]
    fn missing_file_creates_default() {
        let _env = paths::test_data_dir();
        let loaded = load_state().expect("load");
        assert_eq!(loaded.profiles.len(), 1);
        assert_eq!(loaded.profiles[0].name, "Default");
        assert_eq!(loaded.active_profile, "Default");
        assert!(paths::profiles_file().exists());
    }

    #[test]
    fn corrupt_state_recovers_from_recovery_and_keeps_bak() {
        let _env = paths::test_data_dir();
        let snapshot = StateFile {
            version: STATE_VERSION,
            active_profile: "Game".to_string(),
            profiles: vec![make_profile("Game", "farm")],
        };
        recovery::write_recovery(&snapshot).expect("recovery");
        paths::ensure_data_dirs().expect("dirs");
        std::fs::write(paths::profiles_file(), r#"{"profiles": [ truncated"#).expect("write");
        let loaded = load_state().expect("load");
        assert_eq!(loaded.active_profile, "Game");
        assert_eq!(loaded.profiles[0].macros[0].name, "farm");
        assert!(
            std::path::PathBuf::from(format!("{}.bak", paths::profiles_file().display())).exists()
        );
    }

    #[test]
    fn corrupt_state_without_recovery_falls_back_to_default() {
        let _env = paths::test_data_dir();
        save_state(&StateFile {
            version: STATE_VERSION,
            active_profile: "X".to_string(),
            profiles: vec![make_profile("X", "m")],
        })
        .expect("save");
        std::fs::write(paths::profiles_file(), "not json at all").expect("write");
        let loaded = load_state().expect("load");
        assert_eq!(loaded.profiles[0].name, "Default");
        assert_eq!(loaded.active_profile, "Default");
        let backup = std::fs::read_to_string(std::path::PathBuf::from(format!(
            "{}.bak",
            paths::profiles_file().display()
        )))
        .expect("bak");
        assert_eq!(backup, "not json at all");
    }

    #[test]
    fn empty_profiles_list_is_treated_as_corrupt() {
        let _env = paths::test_data_dir();
        let snapshot = StateFile {
            version: STATE_VERSION,
            active_profile: "Game".to_string(),
            profiles: vec![make_profile("Game", "farm")],
        };
        recovery::write_recovery(&snapshot).expect("recovery");
        std::fs::write(paths::profiles_file(), r#"{"version":1,"profiles":[]}"#).expect("write");
        let loaded = load_state().expect("load");
        assert_eq!(loaded.active_profile, "Game");
    }

    #[test]
    fn invalid_active_profile_falls_back_to_first() {
        let _env = paths::test_data_dir();
        save_state(&StateFile {
            version: STATE_VERSION,
            active_profile: "does-not-exist".to_string(),
            profiles: vec![make_profile("A", "m"), make_profile("B", "n")],
        })
        .expect("save");
        let loaded = load_state().expect("load");
        assert_eq!(loaded.active_profile, "A");
    }

    #[test]
    fn missing_enabled_defaults_true_and_legacy_trigger_keys_are_tolerated() {
        let _env = paths::test_data_dir();
        paths::ensure_data_dirs().expect("dirs");
        std::fs::write(
            paths::profiles_file(),
            r#"{"version":1,"active_profile":"A","profiles":[{"name":"A","macros":[{"name":"m","trigger":{"template_paths":"bad","unknown_key":1}}]}]}"#,
        )
        .expect("write");
        let loaded = load_state().expect("load");
        let macro_def = &loaded.profiles[0].macros[0];
        assert!(macro_def.enabled);
        assert_eq!(macro_def.trigger.mode, "image");
        assert!(macro_def.trigger.template_paths.is_empty());
    }

    #[test]
    fn legacy_macros_json_migrates_into_limbus_profile() {
        let _env = paths::test_data_dir();
        let base = paths::base_dir();
        let assets = base.join("macro_assets");
        std::fs::create_dir_all(&assets).expect("assets");
        std::fs::write(assets.join("old.png"), b"png").expect("img");
        std::fs::write(
            paths::legacy_macros_file(),
            r#"[{"name":"old","trigger":{"mode":"image","template_path":"macro_assets/old.png"}}]"#,
        )
        .expect("legacy");
        let loaded = load_state().expect("load");
        assert_eq!(loaded.active_profile, "Limbus Company");
        assert_eq!(loaded.profiles[0].macros[0].name, "old");
        let copied = paths::profile_asset_dir("Limbus Company").join("old.png");
        assert_eq!(std::fs::read(copied).expect("copied"), b"png");
        assert_eq!(
            loaded.profiles[0].macros[0].trigger.template_path,
            "data/assets/Limbus_Company/old.png"
        );
    }

    #[test]
    fn state_file_uses_current_version() {
        let _env = paths::test_data_dir();
        save_state(&StateFile {
            version: STATE_VERSION,
            active_profile: "Game".to_string(),
            profiles: vec![make_profile("Game", "m")],
        })
        .expect("save");
        let content = std::fs::read_to_string(paths::profiles_file()).expect("read");
        let value: Value = serde_json::from_str(&content).expect("json");
        assert_eq!(value["version"], 1);
    }
}
