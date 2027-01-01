use anyhow::Result;

use crate::models::stats::StatsFile;

pub fn load_stats() -> Result<StatsFile> {
    Ok(StatsFile::new())
}

pub fn save_stats(_stats: &StatsFile) -> Result<()> {
    Ok(())
}
