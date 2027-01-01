use anyhow::Result;

use crate::models::profile::StateFile;

pub fn load_state() -> Result<StateFile> {
    Ok(StateFile::default())
}
