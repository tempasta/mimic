use anyhow::Result;

use crate::models::settings::AppSettings;

pub fn load_settings() -> Result<AppSettings> {
    Ok(AppSettings::default())
}

pub fn save_settings(_settings: &AppSettings) -> Result<()> {
    Ok(())
}
