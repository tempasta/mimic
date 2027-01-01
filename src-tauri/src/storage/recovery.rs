use anyhow::Result;

use crate::models::profile::StateFile;

pub fn load_recovery() -> Result<Option<StateFile>> {
    Ok(None)
}

pub fn write_recovery(_state: &StateFile) -> Result<()> {
    Ok(())
}

pub fn clear_recovery() -> Result<()> {
    Ok(())
}
