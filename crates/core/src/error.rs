use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;

/// Unified domain error across all Vericode crates and Tauri commands.
#[derive(Debug, Error)]
pub enum VericodeError {
    #[error("Invalid input: {0}")]
    InvalidInput(String),

    #[error("Resource not found: {0}")]
    NotFound(String),

    #[error("Unauthorized operation: {0}")]
    Unauthorized(String),

    #[error("Resource conflict: {0}")]
    Conflict(String),

    #[error("Storage error: {0}")]
    Storage(String),

    #[error("Email engine error: {0}")]
    Email(String),

    #[error("Rule engine error: {0}")]
    Rule(String),

    #[error("AI engine error: {0}")]
    Ai(String),

    #[error("Network error: {0}")]
    Network(String),

    #[error("Internal error: {0}")]
    Internal(String),
}

impl VericodeError {
    /// Stable machine-readable error code exposed to the desktop frontend.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidInput(_) => "INVALID_INPUT",
            Self::NotFound(_) => "NOT_FOUND",
            Self::Unauthorized(_) => "UNAUTHORIZED",
            Self::Conflict(_) => "CONFLICT",
            Self::Storage(_) => "STORAGE_ERROR",
            Self::Email(_) => "EMAIL_ERROR",
            Self::Rule(_) => "RULE_ERROR",
            Self::Ai(_) => "AI_ERROR",
            Self::Network(_) => "NETWORK_ERROR",
            Self::Internal(_) => "INTERNAL_ERROR",
        }
    }

    pub fn retryable(&self) -> bool {
        matches!(self, Self::Network(_) | Self::Email(_) | Self::Ai(_))
    }

    pub fn to_envelope(&self) -> ErrorEnvelope {
        ErrorEnvelope {
            code: self.code().to_string(),
            message: self.to_string(),
            retryable: self.retryable(),
        }
    }
}

/// Serializable error payload returned over Tauri IPC boundaries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorEnvelope {
    pub code: String,
    pub message: String,
    pub retryable: bool,
}

impl From<VericodeError> for ErrorEnvelope {
    fn from(value: VericodeError) -> Self {
        value.to_envelope()
    }
}

impl From<&VericodeError> for ErrorEnvelope {
    fn from(value: &VericodeError) -> Self {
        value.to_envelope()
    }
}

pub type VericodeResult<T> = Result<T, VericodeError>;

/// Wrapper for sensitive values (passwords, API keys, OTP codes, device tokens)
/// that prevents accidental leakage through Debug or Display formatting.
#[derive(Clone, PartialEq, Eq)]
pub struct Redacted<T>(T);

impl<T> Redacted<T> {
    pub fn new(value: T) -> Self {
        Self(value)
    }

    pub fn expose(&self) -> &T {
        &self.0
    }
}

impl<T> fmt::Debug for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl<T> fmt::Display for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}
