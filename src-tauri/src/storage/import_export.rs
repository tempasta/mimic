use std::collections::BTreeMap;
use std::io::{Read, Write};

use anyhow::{Context, Result, anyhow};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::models::constants::{
    EXPORT_PREFIX, FORMAT, FORMAT_VERSION, LEGACY_EXPORT_PREFIX, LEGACY_FORMAT,
};
use crate::models::ipc::{ImportPreview, ImportResult};
use crate::models::profile::{Macro, Profile, StateFile, iter_image_paths};
use crate::paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportPayload {
    pub format: String,
    pub version: u32,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub macros: Vec<Value>,
    #[serde(default)]
    pub images: BTreeMap<String, String>,
    #[serde(default)]
    pub image_map: BTreeMap<String, String>,
}

fn decode_base64_lenient(text: &str) -> Result<Vec<u8>> {
    let cleaned: String = text
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '+' || *ch == '/' || *ch == '=')
        .collect();
    if cleaned.is_empty() {
        return Err(anyhow!("Invalid import string."));
    }
    if let Ok(bytes) = STANDARD.decode(&cleaned) {
        return Ok(bytes);
    }
    let trimmed = cleaned.trim_end_matches('=');
    let mut padded = trimmed.to_string();
    while padded.len() % 4 != 0 {
        padded.push('=');
    }
    STANDARD
        .decode(&padded)
        .or_else(|_| STANDARD_NO_PAD.decode(trimmed))
        .map_err(|error| anyhow!("Invalid import string: {error}"))
}

fn collect_images(macros: &[Macro]) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let mut images = BTreeMap::new();
    let mut image_map = BTreeMap::new();
    for path in iter_image_paths(macros) {
        let source = paths::abs_path(&path);
        if source.as_os_str().is_empty() || !source.exists() {
            continue;
        }
        let base = source
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("image.png");
        let key = format!("img{}_{}", images.len() + 1, paths::sanitize_filename(base));
        let Ok(bytes) = std::fs::read(&source) else {
            continue;
        };
        images.insert(key.clone(), STANDARD.encode(bytes));
        image_map.insert(path, key);
    }
    (images, image_map)
}

pub fn build_payload(kind: &str, name: &str, macros: &[Macro]) -> Result<ExportPayload> {
    let (images, image_map) = collect_images(macros);
    let mut macro_values = Vec::with_capacity(macros.len());
    for macro_def in macros {
        macro_values.push(serde_json::to_value(macro_def).context("serialize macro")?);
    }
    Ok(ExportPayload {
        format: FORMAT.to_string(),
        version: FORMAT_VERSION,
        kind: kind.to_string(),
        name: name.to_string(),
        macros: macro_values,
        images,
        image_map,
    })
}

pub fn encode_payload(payload: &ExportPayload) -> Result<String> {
    let raw = serde_json::to_vec(payload).context("serialize export payload")?;
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::new(9));
    encoder.write_all(&raw).context("compress export payload")?;
    let compressed = encoder.finish().context("finish export payload")?;
    Ok(format!("{}{}", EXPORT_PREFIX, STANDARD.encode(compressed)))
}

pub fn export_profile_b64(profile: &Profile) -> Result<String> {
    let payload = build_payload("profile", &profile.name, &profile.macros)?;
    encode_payload(&payload)
}

pub fn export_macro_b64(macro_def: &Macro) -> Result<String> {
    let payload = build_payload("macro", &macro_def.name, std::slice::from_ref(macro_def))?;
    encode_payload(&payload)
}

fn parse_string_map(value: Option<&Value>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(Value::Object(object)) = value {
        for (key, item) in object {
            if let Value::String(text) = item {
                out.insert(key.clone(), text.clone());
            }
        }
    }
    out
}

pub fn decode_import(text: &str) -> Result<ExportPayload> {
    let mut trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("Empty import string."));
    }
    if let Some(rest) = trimmed.strip_prefix(EXPORT_PREFIX) {
        trimmed = rest.trim();
    } else if let Some(rest) = trimmed.strip_prefix(LEGACY_EXPORT_PREFIX) {
        trimmed = rest.trim();
    }

    let raw: Vec<u8> = if trimmed.starts_with('{') {
        trimmed.as_bytes().to_vec()
    } else {
        let data = decode_base64_lenient(trimmed)?;
        let mut decoder = ZlibDecoder::new(&data[..]);
        let mut decompressed = Vec::new();
        match decoder.read_to_end(&mut decompressed) {
            Ok(_) => decompressed,
            Err(_) => data,
        }
    };

    let value: Value =
        serde_json::from_slice(&raw).map_err(|error| anyhow!("Invalid import string: {error}"))?;
    let object = value
        .as_object()
        .ok_or_else(|| anyhow!("Not a Mimic export."))?;
    let format = object.get("format").and_then(Value::as_str).unwrap_or("");
    if format != FORMAT && format != LEGACY_FORMAT {
        return Err(anyhow!("Not a Mimic export."));
    }
    let kind = object.get("type").and_then(Value::as_str).unwrap_or("");
    if kind != "profile" && kind != "macro" {
        return Err(anyhow!("Unknown export type."));
    }
    let version = object
        .get("version")
        .and_then(Value::as_u64)
        .map(|number| number.min(u32::MAX as u64) as u32)
        .unwrap_or(FORMAT_VERSION);
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let macros = object
        .get("macros")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let images = parse_string_map(object.get("images"));
    let image_map = parse_string_map(object.get("image_map"));
    Ok(ExportPayload {
        format: format.to_string(),
        version,
        kind: kind.to_string(),
        name,
        macros,
        images,
        image_map,
    })
}

fn remap_param_image_paths(
    params: &mut Map<String, Value>,
    image_map: &BTreeMap<String, String>,
    key_to_path: &BTreeMap<String, String>,
) {
    for key in ["template_path", "scan_image"] {
        let replacement = match params.get(key) {
            Some(Value::String(original)) => image_map
                .get(original)
                .and_then(|image_key| key_to_path.get(image_key))
                .cloned(),
            _ => None,
        };
        if let Some(new_path) = replacement {
            params.insert(key.to_string(), Value::String(new_path));
        }
    }
    for branch in ["then", "else"] {
        if let Some(Value::Array(subs)) = params.get_mut(branch) {
            for sub in subs.iter_mut() {
                if let Some(sub_object) = sub.as_object_mut() {
                    if let Some(Value::Object(sub_params)) = sub_object.get_mut("params") {
                        remap_param_image_paths(sub_params, image_map, key_to_path);
                    }
                }
            }
        }
    }
}

pub fn materialize_macros(profile_name: &str, payload: &ExportPayload) -> Result<Vec<Macro>> {
    let dest_dir = paths::profile_asset_dir(profile_name);
    std::fs::create_dir_all(&dest_dir)
        .with_context(|| format!("create profile asset dir {}", dest_dir.display()))?;

    let mut key_to_path = BTreeMap::new();
    for (key, b64) in &payload.images {
        let Ok(data) = decode_base64_lenient(b64) else {
            continue;
        };
        let target = paths::unique_path(&dest_dir, &paths::sanitize_filename(key));
        std::fs::write(&target, data)
            .with_context(|| format!("write imported image {}", target.display()))?;
        key_to_path.insert(key.clone(), paths::rel_path(&target));
    }

    let mut macros = Vec::with_capacity(payload.macros.len());
    for raw_macro in &payload.macros {
        let mut data = raw_macro.clone();
        let object = data
            .as_object_mut()
            .ok_or_else(|| anyhow!("macro is not an object"))?;
        if !object.contains_key("trigger") {
            object.insert("trigger".to_string(), Value::Object(Map::new()));
        }
        if let Some(trigger) = object.get_mut("trigger").and_then(Value::as_object_mut) {
            let original = trigger
                .get("template_path")
                .and_then(Value::as_str)
                .unwrap_or("");
            if let Some(new_path) = payload
                .image_map
                .get(original)
                .and_then(|image_key| key_to_path.get(image_key))
            {
                trigger.insert("template_path".to_string(), Value::String(new_path.clone()));
            }
            if let Some(Value::Array(template_paths)) = trigger.get_mut("template_paths") {
                for item in template_paths.iter_mut() {
                    if let Value::String(original) = item {
                        if let Some(new_path) = payload
                            .image_map
                            .get(original)
                            .and_then(|image_key| key_to_path.get(image_key))
                        {
                            *item = Value::String(new_path.clone());
                        }
                    }
                }
            }
        } else if object.get("trigger").is_some_and(|value| !value.is_null()) {
            return Err(anyhow!("trigger is not an object"));
        }
        if let Some(Value::Array(actions)) = object.get_mut("actions") {
            for raw_action in actions.iter_mut() {
                if let Some(action_object) = raw_action.as_object_mut() {
                    if let Some(Value::Object(params)) = action_object.get_mut("params") {
                        remap_param_image_paths(params, &payload.image_map, &key_to_path);
                    }
                }
            }
        }
        macros.push(super::state_store::macro_from_value(data)?);
    }
    Ok(macros)
}

pub fn unique_profile_name(base: &str, existing: &[String]) -> String {
    let base = {
        let trimmed = base.trim();
        if trimmed.is_empty() {
            "Imported Profile"
        } else {
            trimmed
        }
    };
    if !existing.iter().any(|name| name == base) {
        return base.to_string();
    }
    let mut index = 2usize;
    loop {
        let candidate = format!("{} ({})", base, index);
        if !existing.iter().any(|name| name == &candidate) {
            return candidate;
        }
        index += 1;
    }
}

pub fn unique_macro_name(base: &str, existing: &[String]) -> String {
    let base = {
        let trimmed = base.trim();
        if trimmed.is_empty() {
            "Imported Macro"
        } else {
            trimmed
        }
    };
    if !existing.iter().any(|name| name == base) {
        return base.to_string();
    }
    let mut index = 2usize;
    loop {
        let candidate = format!("{} ({})", base, index);
        if !existing.iter().any(|name| name == &candidate) {
            return candidate;
        }
        index += 1;
    }
}

pub fn preview_import(encoded: &str) -> Result<ImportPreview> {
    let payload = decode_import(encoded)?;
    let name = if payload.name.trim().is_empty() {
        if payload.kind == "profile" {
            "Imported Profile".to_string()
        } else {
            "Imported Macro".to_string()
        }
    } else {
        payload.name.trim().to_string()
    };
    Ok(ImportPreview {
        kind: payload.kind,
        name,
        macro_count: payload.macros.len(),
        image_count: payload.images.len(),
    })
}

pub fn apply_decoded_import(
    payload: &ExportPayload,
    state: &mut StateFile,
) -> Result<ImportResult> {
    if payload.kind == "profile" {
        let existing: Vec<String> = state
            .profiles
            .iter()
            .map(|profile| profile.name.clone())
            .collect();
        let name = unique_profile_name(&payload.name, &existing);
        let macros = materialize_macros(&name, payload)?;
        let macro_names: Vec<String> = macros
            .iter()
            .map(|macro_def| macro_def.name.clone())
            .collect();
        let imported_count = macros.len();
        state.profiles.push(Profile {
            name: name.clone(),
            macros,
        });
        state.active_profile = name.clone();
        Ok(ImportResult {
            kind: "profile".to_string(),
            profile_name: name,
            macro_names,
            imported_count,
        })
    } else {
        let mut index = state
            .profiles
            .iter()
            .position(|profile| profile.name == state.active_profile)
            .or_else(|| {
                if state.profiles.is_empty() {
                    None
                } else {
                    Some(0)
                }
            });
        if index.is_none() {
            state.profiles.push(Profile::new("Default"));
            state.active_profile = "Default".to_string();
            index = Some(0);
        }
        let index = index.ok_or_else(|| anyhow!("No profile available for import."))?;
        let target_name = state.profiles[index].name.clone();
        let macros = materialize_macros(&target_name, payload)?;
        let mut existing: Vec<String> = state.profiles[index]
            .macros
            .iter()
            .map(|macro_def| macro_def.name.clone())
            .collect();
        let mut macro_names = Vec::with_capacity(macros.len());
        for mut macro_def in macros {
            macro_def.name = unique_macro_name(&macro_def.name, &existing);
            existing.push(macro_def.name.clone());
            macro_names.push(macro_def.name.clone());
            state.profiles[index].macros.push(macro_def);
        }
        let imported_count = macro_names.len();
        Ok(ImportResult {
            kind: "macro".to_string(),
            profile_name: target_name,
            macro_names,
            imported_count,
        })
    }
}

pub fn apply_import(encoded: &str, state: &mut StateFile) -> Result<ImportResult> {
    let payload = decode_import(encoded)?;
    apply_decoded_import(&payload, state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::action::Action;
    use crate::models::trigger::MacroTrigger;

    fn make_macro(name: &str, template: &str) -> Macro {
        Macro {
            name: name.to_string(),
            enabled: true,
            hotkey: String::new(),
            last_run: 0.0,
            trigger: MacroTrigger {
                mode: "image".to_string(),
                template_path: template.to_string(),
                ..MacroTrigger::default()
            },
            actions: Vec::new(),
        }
    }

    fn asset_file() -> String {
        let rel = "data/assets/Source/one.png".to_string();
        let dir = paths::data_dir().join("assets").join("Source");
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("one.png"), b"PNGDATA").expect("write");
        rel
    }

    #[test]
    fn export_schema_is_pinned() {
        let _env = paths::test_data_dir();
        let encoded = export_macro_b64(&make_macro("pin", "")).expect("export");
        assert!(encoded.starts_with("MIMIC1:"));
        let raw = STANDARD
            .decode(&encoded[EXPORT_PREFIX.len()..])
            .expect("b64");
        let mut decoder = ZlibDecoder::new(&raw[..]);
        let mut json = String::new();
        decoder.read_to_string(&mut json).expect("zlib");
        let value: Value = serde_json::from_str(&json).expect("json");
        let keys: Vec<&str> = value
            .as_object()
            .expect("object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys.len(), 7);
        assert_eq!(value["format"], "mimic");
        assert_eq!(value["version"], 1);
        assert_eq!(value["type"], "macro");
        assert_eq!(value["macros"][0]["name"], "pin");
        let mut expected = vec![
            "format",
            "version",
            "type",
            "name",
            "macros",
            "images",
            "image_map",
        ];
        expected.sort_unstable();
        let mut keys_sorted = keys.clone();
        keys_sorted.sort_unstable();
        assert_eq!(keys_sorted, expected);
    }

    #[test]
    fn profile_round_trip_materializes_images() {
        let _env = paths::test_data_dir();
        let asset = asset_file();
        let profile = Profile {
            name: "Game".to_string(),
            macros: vec![make_macro("m1", &asset), make_macro("m2", &asset)],
        };
        let encoded = export_profile_b64(&profile).expect("export");
        let payload = decode_import(&encoded).expect("decode");
        assert_eq!(payload.kind, "profile");
        assert_eq!(payload.name, "Game");
        assert_eq!(payload.images.len(), 1);
        let macros = materialize_macros("Imported", &payload).expect("materialize");
        assert_eq!(macros.len(), 2);
        assert_ne!(macros[0].trigger.template_path, asset);
        let absolute = paths::abs_path(&macros[0].trigger.template_path);
        assert_eq!(std::fs::read(absolute).expect("read"), b"PNGDATA");
    }

    #[test]
    fn macro_round_trip_and_decode_variants() {
        let _env = paths::test_data_dir();
        let asset = asset_file();
        let macro_def = make_macro("solo", &asset);
        let encoded = export_macro_b64(&macro_def).expect("export");
        let payload = decode_import(&encoded).expect("decode");
        assert_eq!(payload.kind, "macro");
        let macros = materialize_macros("Solo", &payload).expect("materialize");
        assert_eq!(macros.len(), 1);
        assert_eq!(macros[0].name, "solo");

        let raw_payload = build_payload("macro", "m", &[make_macro("m", "")]).expect("payload");
        let raw_json = serde_json::to_string(&raw_payload).expect("json");
        assert_eq!(decode_import(&raw_json).expect("raw").name, "m");

        let uncompressed = STANDARD.encode(raw_json.as_bytes());
        assert_eq!(
            decode_import(&uncompressed).expect("uncompressed").kind,
            "macro"
        );

        let mut legacy = raw_payload.clone();
        legacy.format = LEGACY_FORMAT.to_string();
        let legacy_json = serde_json::to_vec(&legacy).expect("json");
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::new(9));
        encoder.write_all(&legacy_json).expect("compress");
        let legacy_encoded = format!(
            "UMC1:{}",
            STANDARD.encode(encoder.finish().expect("finish"))
        );
        assert_eq!(
            decode_import(&legacy_encoded).expect("legacy").kind,
            "macro"
        );
    }

    #[test]
    fn decode_errors_match_python() {
        let _env = paths::test_data_dir();
        assert_eq!(
            decode_import("   ").expect_err("empty").to_string(),
            "Empty import string."
        );
        let foreign = serde_json::json!({"format": "other", "type": "macro"});
        let encoded = format!(
            "MIMIC1:{}",
            STANDARD.encode(serde_json::to_vec(&foreign).expect("json"))
        );
        assert_eq!(
            decode_import(&encoded).expect_err("format").to_string(),
            "Not a Mimic export."
        );
        let unknown_type = serde_json::json!({"format": "mimic", "type": "other"});
        assert_eq!(
            decode_import(&serde_json::to_string(&unknown_type).expect("json"))
                .expect_err("type")
                .to_string(),
            "Unknown export type."
        );
    }

    #[test]
    fn nested_condition_paths_are_remapped() {
        let _env = paths::test_data_dir();
        let dir = paths::data_dir().join("assets").join("Game");
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("one.png"), b"PNGDATA").expect("one");
        std::fs::write(dir.join("cond.png"), b"CONDDATA").expect("cond");
        let mut params = Map::new();
        params.insert("check".to_string(), Value::String("image".to_string()));
        params.insert(
            "template_path".to_string(),
            Value::String("data/assets/Game/cond.png".to_string()),
        );
        params.insert(
            "then".to_string(),
            serde_json::json!([
                {"type": "mouse_click", "params": {"x": 1, "scan_image": "data/assets/Game/one.png"}},
                {"type": "condition", "params": {
                    "template_path": "data/assets/Game/cond.png",
                    "then": [{"type": "wait", "params": {"template_path": "data/assets/Game/cond.png"}}]
                }}
            ]),
        );
        let macro_def = Macro {
            name: "cond".to_string(),
            enabled: true,
            hotkey: String::new(),
            last_run: 0.0,
            trigger: MacroTrigger {
                mode: "image".to_string(),
                template_path: "data/assets/Game/one.png".to_string(),
                ..MacroTrigger::default()
            },
            actions: vec![Action::new("condition", params)],
        };
        let encoded = export_macro_b64(&macro_def).expect("export");
        let payload = decode_import(&encoded).expect("decode");
        assert_eq!(payload.images.len(), 2);
        let macros = materialize_macros("Fresh", &payload).expect("materialize");
        let cond_params = &macros[0].actions[0].params;
        assert_ne!(
            cond_params["template_path"].as_str().expect("path"),
            "data/assets/Game/cond.png"
        );
        let then_items = cond_params["then"].as_array().expect("then");
        let inner = then_items[0]["params"]["scan_image"]
            .as_str()
            .expect("scan_image");
        assert_ne!(inner, "data/assets/Game/one.png");
        assert_eq!(
            std::fs::read(paths::abs_path(inner)).expect("read"),
            b"PNGDATA"
        );
    }

    #[test]
    fn extra_template_paths_are_remapped_on_import() {
        let _env = paths::test_data_dir();
        let dir = paths::data_dir().join("assets").join("Game");
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("extra.png"), b"EXTRADATA").expect("extra");
        let macro_def = Macro {
            name: "extra".to_string(),
            enabled: true,
            hotkey: String::new(),
            last_run: 0.0,
            trigger: MacroTrigger {
                mode: "image".to_string(),
                template_path: String::new(),
                template_paths: vec!["data/assets/Game/extra.png".to_string()],
                ..MacroTrigger::default()
            },
            actions: Vec::new(),
        };
        let encoded = export_macro_b64(&macro_def).expect("export");
        let payload = decode_import(&encoded).expect("decode");
        assert_eq!(payload.images.len(), 1);
        let macros = materialize_macros("Fresh", &payload).expect("materialize");
        let remapped = &macros[0].trigger.template_paths[0];
        assert_ne!(remapped, "data/assets/Game/extra.png");
        assert_eq!(
            std::fs::read(paths::abs_path(remapped)).expect("read"),
            b"EXTRADATA"
        );
    }

    #[test]
    fn unique_names_follow_python() {
        let _env = paths::test_data_dir();
        let existing = vec!["A".to_string(), "A (2)".to_string()];
        assert_eq!(unique_profile_name("A", &existing), "A (3)");
        assert_eq!(unique_macro_name("New", &existing), "New");
        assert_eq!(unique_profile_name("", &[]), "Imported Profile");
        assert_eq!(unique_macro_name("  ", &[]), "Imported Macro");
    }

    #[test]
    fn preview_does_not_write_files_and_apply_updates_state() {
        let _env = paths::test_data_dir();
        let asset = asset_file();
        let encoded = export_profile_b64(&Profile {
            name: "Game".to_string(),
            macros: vec![make_macro("m1", &asset)],
        })
        .expect("export");
        let preview = preview_import(&encoded).expect("preview");
        assert_eq!(preview.kind, "profile");
        assert_eq!(preview.macro_count, 1);
        assert_eq!(preview.image_count, 1);
        assert!(!paths::profile_asset_dir("Game").exists());

        let mut state = StateFile::default();
        let result = apply_import(&encoded, &mut state).expect("apply");
        assert_eq!(result.profile_name, "Game");
        assert_eq!(result.imported_count, 1);
        assert_eq!(state.active_profile, "Game");
        let imported_path = &state.profiles[1].macros[0].trigger.template_path;
        assert_eq!(
            std::fs::read(paths::abs_path(imported_path)).expect("imported image"),
            b"PNGDATA"
        );

        let again = apply_import(&encoded, &mut state).expect("apply again");
        assert_eq!(again.profile_name, "Game (2)");
        assert_eq!(state.profiles.len(), 3);
    }

    #[test]
    fn macro_import_into_active_profile_uniquifies_names() {
        let _env = paths::test_data_dir();
        let encoded = export_macro_b64(&make_macro("m1", "")).expect("export");
        let mut state = StateFile::default();
        let first = apply_import(&encoded, &mut state).expect("first");
        assert_eq!(first.kind, "macro");
        assert_eq!(first.profile_name, "Default");
        assert_eq!(first.macro_names, vec!["m1".to_string()]);
        let second = apply_import(&encoded, &mut state).expect("second");
        assert_eq!(second.macro_names, vec!["m1 (2)".to_string()]);
        assert_eq!(state.profiles[0].macros.len(), 2);
    }
}
