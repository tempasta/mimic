use anyhow::Result;

use crate::models::profile::StateFile;

pub fn migrate_legacy_macros_if_needed(_state: &StateFile) -> Result<Option<StateFile>> {
    Ok(None)
}
