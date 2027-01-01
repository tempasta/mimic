use chrono::Local;

use crate::models::ipc::{LogEntry, LogLevel};

pub struct LogBuffer {
    entries: Vec<LogEntry>,
    seq: u64,
    cap: usize,
}

pub fn log(
    state: &crate::app_state::AppState,
    message: impl Into<String>,
    macro_name: Option<String>,
) -> LogEntry {
    match state.logs.lock() {
        Ok(mut buffer) => buffer.push(message, macro_name),
        Err(_) => LogEntry {
            seq: 0,
            timestamp: String::new(),
            level: LogLevel::Error,
            message: "Log buffer lock poisoned.".to_string(),
            line: "Log buffer lock poisoned.".to_string(),
            macro_name,
        },
    }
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
            let remove = self.entries.len().saturating_sub(self.cap);
            self.entries.drain(0..remove);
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
