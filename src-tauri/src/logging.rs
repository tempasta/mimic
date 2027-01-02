use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::Local;
use tauri::Emitter;

use crate::models::ipc::{LogEntry, LogLevel};

pub const LOGGER_NAME: &str = "mimic";
pub const MAX_BYTES: u64 = 1_000_000;
pub const BACKUP_COUNT: usize = 3;

static FILE_LOCK: Mutex<()> = Mutex::new(());

pub struct LogBuffer {
    entries: Vec<LogEntry>,
    seq: u64,
    cap: usize,
}

fn log_file_path() -> PathBuf {
    crate::paths::logs_dir().join("mimic.log")
}

fn rotate_log(path: &Path) {
    for index in (1..=BACKUP_COUNT).rev() {
        let backup = PathBuf::from(format!("{}.{}", path.display(), index));
        if index == BACKUP_COUNT {
            let _ = std::fs::remove_file(&backup);
        }
        let previous = if index == 1 {
            path.to_path_buf()
        } else {
            PathBuf::from(format!("{}.{}", path.display(), index - 1))
        };
        if previous.exists() {
            let _ = std::fs::rename(&previous, &backup);
        }
    }
}

pub fn file_log(level: &str, message: &str) {
    let path = log_file_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string();
    let line = format!(
        "{} {} {}: {}\n",
        timestamp,
        level.to_uppercase(),
        LOGGER_NAME,
        message
    );
    let line_bytes = line.as_bytes();
    let guard = FILE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let existing = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
    if existing > 0 && existing.saturating_add(line_bytes.len() as u64) > MAX_BYTES {
        rotate_log(&path);
    }
    use std::io::Write;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = file.write_all(line_bytes);
    }
    drop(guard);
}

fn file_level(level: LogLevel) -> &'static str {
    match level {
        LogLevel::Info | LogLevel::Success => "INFO",
        LogLevel::Warning => "WARNING",
        LogLevel::Error => "ERROR",
    }
}

pub fn log(
    state: &crate::app_state::AppState,
    message: impl Into<String>,
    macro_name: Option<String>,
) -> LogEntry {
    let entry = match state.logs.lock() {
        Ok(mut buffer) => buffer.push(message, macro_name),
        Err(_) => LogEntry {
            seq: 0,
            timestamp: String::new(),
            level: LogLevel::Error,
            message: "Log buffer lock poisoned.".to_string(),
            line: "Log buffer lock poisoned.".to_string(),
            macro_name,
        },
    };
    file_log(file_level(entry.level), &entry.message);
    let handle = state.app_handle.lock().ok().and_then(|guard| guard.clone());
    if let Some(app) = handle {
        let _ = app.emit("log-entry", &entry);
    }
    entry
}

impl Default for LogBuffer {
    fn default() -> Self {
        Self::new(3000)
    }
}

impl LogBuffer {
    pub fn new(cap: usize) -> Self {
        Self {
            entries: Vec::new(),
            seq: 0,
            cap: cap.max(1),
        }
    }

    pub fn set_cap(&mut self, cap: usize) {
        self.cap = cap.max(1);
        self.trim();
    }

    pub fn classify(message: &str) -> LogLevel {
        let lower = message.to_lowercase();
        if ["error", "failed", "exception", "traceback"]
            .iter()
            .any(|word| lower.contains(word))
        {
            return LogLevel::Error;
        }
        if [
            "warn",
            "missing",
            "not found",
            "invalid",
            "skipped",
            "no template",
        ]
        .iter()
        .any(|word| lower.contains(word))
        {
            return LogLevel::Warning;
        }
        if [
            " saved ",
            " loaded ",
            "created ",
            "imported ",
            "exported ",
            "removed ",
            "updated ",
            "complete",
            "started",
            "resumed ",
            "stopped",
            " found",
            "on (loop",
            "captured",
        ]
        .iter()
        .any(|word| lower.contains(word))
        {
            return LogLevel::Success;
        }
        LogLevel::Info
    }

    fn trim(&mut self) {
        while self.entries.len() > self.cap {
            let remove = if self.cap >= 1000 {
                1000.min(self.entries.len())
            } else {
                self.entries.len().saturating_sub(self.cap).max(1)
            };
            self.entries.drain(0..remove);
        }
    }

    pub fn push(&mut self, message: impl Into<String>, macro_name: Option<String>) -> LogEntry {
        let message = message.into();
        let timestamp = Local::now().format("%H:%M:%S").to_string();
        let level = Self::classify(&message);
        self.seq = self.seq.saturating_add(1);
        let entry = LogEntry {
            seq: self.seq,
            timestamp: timestamp.clone(),
            level,
            line: format!("[{}] {}", timestamp, message),
            message,
            macro_name,
        };
        self.entries.push(entry.clone());
        if self.entries.len() > self.cap {
            self.trim();
        }
        entry
    }

    pub fn entries(&self) -> Vec<LogEntry> {
        self.entries.clone()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classification_word_lists_match_expected_levels() {
        assert_eq!(LogBuffer::classify("Capture failed: boom"), LogLevel::Error);
        assert_eq!(
            LogBuffer::classify("Template missing: a.png"),
            LogLevel::Warning
        );
        assert_eq!(LogBuffer::classify("Saved 1 profile(s)."), LogLevel::Info);
        assert_eq!(LogBuffer::classify("Loaded profile 'A'."), LogLevel::Info);
        assert_eq!(
            LogBuffer::classify("Created profile 'A'."),
            LogLevel::Success
        );
        assert_eq!(
            LogBuffer::classify("Imported profile 'A'."),
            LogLevel::Success
        );
        assert_eq!(
            LogBuffer::classify("Exported macro 'm'."),
            LogLevel::Success
        );
        assert_eq!(
            LogBuffer::classify("Removed 2 unused image(s)."),
            LogLevel::Success
        );
        assert_eq!(
            LogBuffer::classify("Updated advanced trigger."),
            LogLevel::Success
        );
        assert_eq!(LogBuffer::classify("Run-once complete."), LogLevel::Success);
        assert_eq!(LogBuffer::classify("Started 2 of 3."), LogLevel::Success);
        assert_eq!(
            LogBuffer::classify("Resumed all macros."),
            LogLevel::Success
        );
        assert_eq!(
            LogBuffer::classify("Stopped all macros."),
            LogLevel::Success
        );
        assert_eq!(LogBuffer::classify("Target found"), LogLevel::Success);
        assert_eq!(LogBuffer::classify("Enabled on (loop)"), LogLevel::Success);
        assert_eq!(LogBuffer::classify("Captured region 1"), LogLevel::Success);
        assert_eq!(LogBuffer::classify("App settings updated."), LogLevel::Info);
        assert_eq!(LogBuffer::classify("Undo."), LogLevel::Info);
        assert_eq!(LogBuffer::classify("Nothing to undo."), LogLevel::Info);
        assert_eq!(LogBuffer::classify("Import cancelled."), LogLevel::Info);
    }

    #[test]
    fn buffer_trims_first_1000_when_exceeding_cap() {
        let mut buffer = LogBuffer::new(3000);
        for index in 0..3001 {
            buffer.push(format!("entry {index}"), None);
        }
        let entries = buffer.entries();
        assert_eq!(entries.len(), 2001);
        assert_eq!(entries[0].message, "entry 1000");
        assert_eq!(entries[2000].message, "entry 3000");
    }

    #[test]
    fn buffer_clear_keeps_sequence() {
        let mut buffer = LogBuffer::new(10);
        let first = buffer.push("one", None);
        buffer.clear();
        let second = buffer.push("two", None);
        assert_eq!(first.seq, 1);
        assert_eq!(second.seq, 2);
    }
}
