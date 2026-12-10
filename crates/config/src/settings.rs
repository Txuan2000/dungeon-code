//! Settings value types and manipulation.

use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A settings value that can be any JSON-compatible type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SettingsValue {
    Null,
    Bool(bool),
    Integer(i64),
    Float(f64),
    String(String),
    Array(Vec<SettingsValue>),
    Object(HashMap<String, SettingsValue>),
}

impl SettingsValue {
    /// Check if the value is null.
    pub fn is_null(&self) -> bool {
        matches!(self, SettingsValue::Null)
    }

    /// Get as boolean.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            SettingsValue::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// Get as integer.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            SettingsValue::Integer(i) => Some(*i),
            SettingsValue::Float(f) => Some(*f as i64),
            _ => None,
        }
    }

    /// Get as float.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            SettingsValue::Float(f) => Some(*f),
            SettingsValue::Integer(i) => Some(*i as f64),
            _ => None,
        }
    }

    /// Get as string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            SettingsValue::String(s) => Some(s),
            _ => None,
        }
    }

    /// Get as array.
    pub fn as_array(&self) -> Option<&Vec<SettingsValue>> {
        match self {
            SettingsValue::Array(a) => Some(a),
            _ => None,
        }
    }

    /// Get as object.
    pub fn as_object(&self) -> Option<&HashMap<String, SettingsValue>> {
        match self {
            SettingsValue::Object(o) => Some(o),
            _ => None,
        }
    }

    /// Convert to a typed value.
    pub fn into_typed<T: for<'de> Deserialize<'de>>(self) -> Result<T> {
        let json = serde_json::to_value(self)?;
        Ok(serde_json::from_value(json)?)
    }

    /// Create from a typed value.
    pub fn from_typed<T: Serialize>(value: T) -> Result<Self> {
        let json = serde_json::to_value(value)?;
        Ok(Self::from_json_value(json))
    }

    fn from_json_value(value: serde_json::Value) -> Self {
        match value {
            serde_json::Value::Null => SettingsValue::Null,
            serde_json::Value::Bool(b) => SettingsValue::Bool(b),
            serde_json::Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    SettingsValue::Integer(i)
                } else if let Some(f) = n.as_f64() {
                    SettingsValue::Float(f)
                } else {
                    SettingsValue::Null
                }
            }
            serde_json::Value::String(s) => SettingsValue::String(s),
            serde_json::Value::Array(arr) => SettingsValue::Array(arr.into_iter().map(Self::from_json_value).collect()),
            serde_json::Value::Object(obj) => {
                let mut map = HashMap::new();
                for (k, v) in obj {
                    map.insert(k, Self::from_json_value(v));
                }
                SettingsValue::Object(map)
            }
        }
    }
}

impl Default for SettingsValue {
    fn default() -> Self {
        SettingsValue::Null
    }
}

impl From<bool> for SettingsValue {
    fn from(b: bool) -> Self {
        SettingsValue::Bool(b)
    }
}

impl From<i64> for SettingsValue {
    fn from(i: i64) -> Self {
        SettingsValue::Integer(i)
    }
}

impl From<f64> for SettingsValue {
    fn from(f: f64) -> Self {
        SettingsValue::Float(f)
    }
}

impl From<String> for SettingsValue {
    fn from(s: String) -> Self {
        SettingsValue::String(s)
    }
}

impl From<&str> for SettingsValue {
    fn from(s: &str) -> Self {
        SettingsValue::String(s.to_string())
    }
}

impl<T: Into<SettingsValue>> From<Vec<T>> for SettingsValue {
    fn from(v: Vec<T>) -> Self {
        SettingsValue::Array(v.into_iter().map(Into::into).collect())
    }
}

impl<K: Into<String>, V: Into<SettingsValue>> From<HashMap<K, V>> for SettingsValue {
    fn from(m: HashMap<K, V>) -> Self {
        SettingsValue::Object(m.into_iter().map(|(k, v)| (k.into(), v.into())).collect())
    }
}

/// A collection of settings with dot-notation key access.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Settings {
    data: HashMap<String, SettingsValue>,
}

impl Settings {
    /// Create an empty settings object.
    pub fn new() -> Self {
        Self::default()
    }

    /// Get a value by dot-notation key.
    pub fn get(&self, key: &str) -> Option<&SettingsValue> {
        self.data.get(key)
    }

    /// Get a typed value.
    pub fn get_typed<T: for<'de> Deserialize<'de>>(&self, key: &str) -> Option<T> {
        self.data.get(key).and_then(|v| v.clone().into_typed().ok())
    }

    /// Get a value or return a default.
    pub fn get_or<T: for<'de> Deserialize<'de>>(&self, key: &str, default: T) -> T {
        self.get_typed(key).unwrap_or(default)
    }

    /// Set a value by dot-notation key.
    pub fn set(&mut self, key: String, value: SettingsValue) {
        self.data.insert(key, value);
    }

    /// Set a typed value.
    pub fn set_typed<T: Serialize>(&mut self, key: String, value: T) -> Result<()> {
        let sv = SettingsValue::from_typed(value)?;
        self.data.insert(key, sv);
        Ok(())
    }

    /// Remove a key.
    pub fn remove(&mut self, key: &str) -> Option<SettingsValue> {
        self.data.remove(key)
    }

    /// Check if a key exists.
    pub fn contains_key(&self, key: &str) -> bool {
        self.data.contains_key(key)
    }

    /// Get all keys with a prefix.
    pub fn keys_with_prefix(&self, prefix: &str) -> Vec<&String> {
        self.data
            .keys()
            .filter(|k| k.starts_with(prefix))
            .collect()
    }

    /// Merge another settings object (other has higher priority).
    pub fn merge(&mut self, other: &Settings) {
        for (k, v) in &other.data {
            self.data.insert(k.clone(), v.clone());
        }
    }

    /// Get the underlying data.
    pub fn data(&self) -> &HashMap<String, SettingsValue> {
        &self.data
    }

    /// Get mutable underlying data.
    pub fn data_mut(&mut self) -> &mut HashMap<String, SettingsValue> {
        &mut self.data
    }

    /// Convert to JSON value.
    pub fn to_json(&self) -> serde_json::Value {
        let mut map = serde_json::Map::new();
        for (k, v) in &self.data {
            map.insert(k.clone(), v.clone().into_json());
        }
        serde_json::Value::Object(map)
    }
}

impl SettingsValue {
    pub fn into_json(self) -> serde_json::Value {
        match self {
            SettingsValue::Null => serde_json::Value::Null,
            SettingsValue::Bool(b) => serde_json::Value::Bool(b),
            SettingsValue::Integer(i) => serde_json::Value::Number(i.into()),
            SettingsValue::Float(f) => serde_json::Number::from_f64(f)
                .map(serde_json::Value::Number)
                .unwrap_or(serde_json::Value::Null),
            SettingsValue::String(s) => serde_json::Value::String(s),
            SettingsValue::Array(arr) => serde_json::Value::Array(arr.into_iter().map(Self::into_json).collect()),
            SettingsValue::Object(obj) => {
                let mut map = serde_json::Map::new();
                for (k, v) in obj {
                    map.insert(k, v.into_json());
                }
                serde_json::Value::Object(map)
            }
        }
    }
}