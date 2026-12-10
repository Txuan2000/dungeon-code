//! Configuration system with layered settings and live reload.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod error;
pub mod file_tree;
pub mod layer;
pub mod registry;
pub mod schema;
pub mod settings;
pub mod watch;

use std::path::Path;

use anyhow::Context;
use serde::de::DeserializeOwned;
use serde::Serialize;
use tokio::fs;

pub use error::ConfigError;
pub use layer::{Layer, LayerId, LayerSource};
pub use registry::{Registry, RegistryBuilder};
pub use schema::{SettingMetadata, SettingsSchemaGenerator};
pub use settings::{Settings, SettingsValue};
pub use watch::{WatchEvent, WatchHandle};
pub use file_tree::{FileTree, FileTreeEntry};
pub use file_tree::scan_dir as file_tree_scan_dir;

/// Strip JSONC comments (`//` and `/* */`) from a string, preserving string contents.
pub fn strip_jsonc_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    let mut in_string = false;
    let mut escape_next = false;

    while let Some(ch) = chars.next() {
        if escape_next {
            out.push(ch);
            escape_next = false;
            continue;
        }

        if in_string {
            if ch == '\\' {
                escape_next = true;
                out.push(ch);
            } else if ch == '"' {
                in_string = false;
                out.push(ch);
            } else {
                out.push(ch);
            }
            continue;
        }

        if ch == '"' {
            in_string = true;
            out.push(ch);
            continue;
        }

        if ch == '/' {
            if let Some(&next) = chars.peek() {
                match next {
                    '/' => {
                        chars.next();
                        while let Some(&c) = chars.peek() {
                            if c == '\n' || c == '\r' {
                                break;
                            }
                            chars.next();
                        }
                        continue;
                    }
                    '*' => {
                        chars.next();
                        while let Some(&c) = chars.peek() {
                            if c == '*' {
                                chars.next();
                                if chars.peek() == Some(&'/') {
                                    chars.next();
                                    break;
                                }
                            } else {
                                chars.next();
                            }
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            out.push(ch);
            continue;
        }

        out.push(ch);
    }

    out
}

/// Load settings from a JSONC file (supports `//` and `/* */` comments).
pub async fn load_settings<T: DeserializeOwned>(path: &Path) -> anyhow::Result<Settings> {
    let content = fs::read_to_string(path)
        .await
        .with_context(|| format!("read settings from {:?}", path))?;
    let cleaned = strip_jsonc_comments(&content);
    let settings: Settings = serde_json::from_str(&cleaned)
        .with_context(|| format!("parse settings from {:?}", path))?;
    Ok(settings)
}

/// Save settings to a JSON file atomically (write to temp, then rename).
pub async fn save_settings<T: Serialize>(path: &Path, settings: &T) -> anyhow::Result<()> {
    let content = serde_json::to_string_pretty(settings)
        .with_context(|| format!("stringify settings to {:?}", path))?;
    let temp = path.with_extension("tmp");
    tokio::fs::write(&temp, &content)
        .await
        .with_context(|| format!("write temp file {:?}", temp))?;
    tokio::fs::rename(&temp, path)
        .await
        .with_context(|| format!("rename temp file {:?} to {:?}", temp, path))?;
    Ok(())
}