use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub type StatsFile = BTreeMap<String, BTreeMap<String, MacroStats>>;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MacroStats {
    pub runs: u64,
    pub successes: u64,
    pub failures: u64,
    pub total_seconds: f64,
    pub last_run: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MacroStatsRow {
    pub macro_name: String,
    pub runs: u64,
    pub successes: u64,
    pub failures: u64,
    pub total_seconds: f64,
    pub avg_seconds: f64,
    pub last_run: f64,
}
