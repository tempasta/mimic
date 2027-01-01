use anyhow::{Context, Result};
use serde_json::Value;

use crate::models::constants::STATE_VERSION;
use crate::models::profile::{Profile, StateFile};
use crate::paths;

pub fn migrate_legacy_profile() -> Result<Option<Profile>> {
    let legacy = paths::legacy_macros_file();
    if !legacy.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&legacy)
        .with_context(|| format!("read legacy macros {}", legacy.display()))?;
    let parsed: Value = serde_json::from_str(&text)
        .with_context(|| format!("parse legacy macros {}", legacy.display()))?;
    let items = parsed
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("legacy macros file is not an array"))?;
    let mut macros = Vec::with_capacity(items.len());
    for item in items {
        macros.push(super::state_store::macro_from_value(item.clone())?);
    }

    let profile_name = "Limbus Company";
    let dest = paths::profile_asset_dir(profile_name);
    std::fs::create_dir_all(&dest)
        .with_context(|| format!("create profile asset dir {}", dest.display()))?;
    for macro_def in &mut macros {
        let source = paths::abs_path(&macro_def.trigger.template_path);
        if macro_def.trigger.template_path.is_empty() || !source.exists() {
            continue;
        }
        let file_name = source
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("image.png");
        let target = dest.join(paths::sanitize_filename(file_name));
        let source_size = std::fs::metadata(&source).map(|meta| meta.len()).ok();
        let target_size = std::fs::metadata(&target).map(|meta| meta.len()).ok();
        if target_size != source_size {
            if std::fs::copy(&source, &target).is_err() {
                continue;
            }
        }
        macro_def.trigger.template_path = paths::rel_path(&target);
    }

    Ok(Some(Profile {
        name: profile_name.to_string(),
        macros,
    }))
}

pub fn migrate_legacy_macros_if_needed(state: &StateFile) -> Result<Option<StateFile>> {
    if !state.profiles.is_empty()
        && state
            .profiles
            .iter()
            .any(|profile| !profile.macros.is_empty())
    {
        return Ok(None);
    }
    let Some(profile) = migrate_legacy_profile()? else {
        return Ok(None);
    };
    Ok(Some(StateFile {
        version: STATE_VERSION,
        active_profile: profile.name.clone(),
        profiles: vec![profile],
    }))
}
