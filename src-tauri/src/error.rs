use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("{message}")]
    Blocked { message: String },
    #[error("{message}")]
    Validation { message: String },
    #[error("{message}")]
    NotFound { message: String },
    #[error("{message}")]
    Io { message: String },
    #[error("{message}")]
    NeedsConfirmation {
        message: String,
        issues: Vec<String>,
    },
    #[error("{message}")]
    NotImplemented { message: String },
    #[error("{message}")]
    Other { message: String },
}

impl ApiError {
    pub fn blocked(message: impl Into<String>) -> Self {
        Self::Blocked {
            message: message.into(),
        }
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::Validation {
            message: message.into(),
        }
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound {
            message: message.into(),
        }
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::Io {
            message: message.into(),
        }
    }

    pub fn needs_confirmation(message: impl Into<String>, issues: Vec<String>) -> Self {
        Self::NeedsConfirmation {
            message: message.into(),
            issues,
        }
    }

    pub fn not_implemented(message: impl Into<String>) -> Self {
        Self::NotImplemented {
            message: message.into(),
        }
    }

    pub fn other(message: impl Into<String>) -> Self {
        Self::Other {
            message: message.into(),
        }
    }

    fn code(&self) -> &'static str {
        match self {
            Self::Blocked { .. } => "blocked",
            Self::Validation { .. } => "validation",
            Self::NotFound { .. } => "not_found",
            Self::Io { .. } => "io",
            Self::NeedsConfirmation { .. } => "needs_confirmation",
            Self::NotImplemented { .. } => "not_implemented",
            Self::Other { .. } => "other",
        }
    }
}

impl Serialize for ApiError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let mut map = Map::new();
        map.insert("code".to_string(), Value::String(self.code().to_string()));
        map.insert("message".to_string(), Value::String(self.to_string()));
        if let Self::NeedsConfirmation { issues, .. } = self {
            map.insert("issues".to_string(), serde_json::json!(issues));
        }
        Value::Object(map).serialize(serializer)
    }
}

impl From<std::io::Error> for ApiError {
    fn from(value: std::io::Error) -> Self {
        Self::io(value.to_string())
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(value: serde_json::Error) -> Self {
        Self::other(value.to_string())
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(value: anyhow::Error) -> Self {
        Self::other(value.to_string())
    }
}

pub type CmdResult<T> = Result<T, ApiError>;
