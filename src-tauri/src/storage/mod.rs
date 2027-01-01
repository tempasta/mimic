use std::path::PathBuf;

use anyhow::Result;

use crate::paths;

pub mod assets;
pub mod import_export;
pub mod legacy;
pub mod recovery;
pub mod settings_store;
pub mod state_store;
pub mod stats_store;

pub struct StorageService {
    pub base_dir: PathBuf,
    pub data_dir: PathBuf,
}

impl StorageService {
    pub fn new() -> Result<Self> {
        paths::ensure_data_dirs()?;
        Ok(Self {
            base_dir: paths::base_dir(),
            data_dir: paths::data_dir(),
        })
    }
}
