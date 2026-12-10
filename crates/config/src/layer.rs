//! Configuration layer definitions.

use crate::error::Result;
use crate::settings::SettingsValue;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
/// Unique identifier for a configuration layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LayerId {
    /// Built-in defaults (lowest priority)
    Defaults,
    /// User global settings (~/.config/dng-code/settings.jsonc)
    User,
    /// Workspace settings (.dng-code/settings.jsonc)
    Workspace,
    /// Folder-specific settings (.dng-code/settings.jsonc in a folder)
    Folder,
    /// Language-specific settings
    Language,
    /// Runtime overrides (highest priority)
    Runtime,
}

impl LayerId {
    /// Returns all layer IDs in priority order (lowest to highest).
    pub fn all() -> [LayerId; 6] {
        [
            LayerId::Defaults,
            LayerId::User,
            LayerId::Workspace,
            LayerId::Folder,
            LayerId::Language,
            LayerId::Runtime,
        ]
    }

    /// Returns the priority (higher = more important).
    pub fn priority(&self) -> u8 {
        match self {
            LayerId::Defaults => 0,
            LayerId::User => 10,
            LayerId::Workspace => 20,
            LayerId::Folder => 30,
            LayerId::Language => 40,
            LayerId::Runtime => 50,
        }
    }
}

/// Source of a configuration layer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum LayerSource {
    /// Loaded from a file path.
    File(PathBuf),
    /// Provided programmatically.
    Memory,
    /// Built-in defaults.
    Builtin,
}

/// A configuration layer containing key-value settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Layer {
    pub id: LayerId,
    pub source: LayerSource,
    pub data: HashMap<String, SettingsValue>,
    pub metadata: LayerMetadata,
}

/// Metadata about a layer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LayerMetadata {
    pub last_modified: Option<chrono::DateTime<chrono::Utc>>,
    pub version: Option<String>,
    pub description: Option<String>,
}

impl Layer {
    /// Create a new empty layer.
    pub fn new(id: LayerId, source: LayerSource) -> Self {
        Self {
            id,
            source,
            data: HashMap::new(),
            metadata: LayerMetadata::default(),
        }
    }

    /// Create a layer from a JSONC file.
    pub fn from_file(id: LayerId, path: PathBuf) -> Result<Self> {
        let content = std::fs::read_to_string(&path)?;
        let cleaned = crate::strip_jsonc_comments(&content);
        let data: Value = serde_json::from_str(&cleaned)
            .map_err(|e| crate::error::ConfigError::Jsonc(e.to_string()))?;
        let data = Self::value_to_map(data)?;

        Ok(Self {
            id,
            source: LayerSource::File(path.clone()),
            data,
            metadata: LayerMetadata {
                last_modified: std::fs::metadata(&path)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .map(chrono::DateTime::from),
                ..Default::default()
            },
        })
    }

    /// Convert a JSON value to a HashMap.
    fn value_to_map(value: Value) -> Result<HashMap<String, SettingsValue>> {
        let mut map = HashMap::new();
        Self::flatten_value("", value, &mut map)?;
        Ok(map)
    }

    fn flatten_value(
        prefix: &str,
        value: Value,
        map: &mut HashMap<String, SettingsValue>,
    ) -> Result<()> {
        match value {
            Value::Object(obj) => {
                for (k, v) in obj {
                    let key = if prefix.is_empty() {
                        k
                    } else {
                        format!("{}.{}", prefix, k)
                    };
                    Self::flatten_value(&key, v, map)?;
                }
            }
            Value::Array(arr) => {
                map.insert(
                    prefix.to_string(),
                    SettingsValue::Array(arr.into_iter().map(Self::json_to_value).collect()),
                );
            }
            _ => {
                map.insert(prefix.to_string(), Self::json_to_value(value));
            }
        }
        Ok(())
    }

    fn json_to_value(value: Value) -> SettingsValue {
        match value {
            Value::Null => SettingsValue::Null,
            Value::Bool(b) => SettingsValue::Bool(b),
            Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    SettingsValue::Integer(i)
                } else if let Some(f) = n.as_f64() {
                    SettingsValue::Float(f)
                } else {
                    SettingsValue::Null
                }
            }
            Value::String(s) => SettingsValue::String(s),
            Value::Array(arr) => SettingsValue::Array(arr.into_iter().map(Self::json_to_value).collect()),
            Value::Object(obj) => {
                let mut map = std::collections::HashMap::new();
                for (k, v) in obj {
                    map.insert(k.clone(), Self::json_to_value(Value::Object(serde_json::Map::from_iter([(k, v)]))));
                }
                SettingsValue::Object(map)
            }
        }
    }

    /// Get a value by key.
    pub fn get(&self, key: &str) -> Option<&SettingsValue> {
        self.data.get(key)
    }

    /// Set a value.
    pub fn set(&mut self, key: String, value: SettingsValue) {
        self.data.insert(key, value);
    }

    /// Merge another layer into this one (other has higher priority).
    pub fn merge(&mut self, other: &Layer) {
        for (k, v) in &other.data {
            self.data.insert(k.clone(), v.clone());
        }
    }
}