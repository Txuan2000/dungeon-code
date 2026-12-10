//! Configuration errors.

use thiserror::Error;

#[derive(Error, Debug)]
pub enum ConfigError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("TOML parse error: {0}")]
    Toml(#[from] toml::de::Error),

    #[error("JSONC parse error: {0}")]
    Jsonc(String),

    #[error("Schema generation error: {0}")]
    Schema(String),

    #[error("Settings not found: {0}")]
    NotFound(String),

    #[error("Invalid layer: {0}")]
    InvalidLayer(String),

    #[error("Merge error: {0}")]
    Merge(String),

    #[error("Watch error: {0}")]
    Watch(#[from] notify::Error),

    #[error("Variable substitution error: {0}")]
    Variable(String),

    #[error("Validation error: {0}")]
    Validation(String),
}

pub type Result<T> = std::result::Result<T, ConfigError>;