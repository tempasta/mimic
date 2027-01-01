use anyhow::Result;

use crate::models::ipc::{ImportPreview, ImportResult};
use crate::models::profile::{Macro, Profile};

pub fn export_profile_b64(_profile: &Profile) -> Result<String> {
    Ok(String::new())
}

pub fn export_macro_b64(_macro_def: &Macro) -> Result<String> {
    Ok(String::new())
}

pub fn preview_import(_encoded: &str) -> Result<ImportPreview> {
    anyhow::bail!("import not implemented")
}

pub fn apply_import(
    _encoded: &str,
    _state: &mut crate::models::profile::StateFile,
) -> Result<ImportResult> {
    anyhow::bail!("import not implemented")
}
