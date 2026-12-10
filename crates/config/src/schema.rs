//! JSON Schema generation for settings.

use crate::error::Result;
use crate::settings::SettingsValue;
use schemars::{JsonSchema, schema::Schema};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Metadata for a setting.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingMetadata {
    pub key: String,
    pub title: String,
    pub description: String,
    pub r#type: SettingType,
    pub default: Option<SettingsValue>,
    pub enum_values: Option<Vec<SettingsValue>>,
    pub scope: SettingScope,
    pub tags: Vec<String>,
    pub markdown_description: Option<String>,
    pub deprecation_message: Option<String>,
}

/// Type of a setting.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum SettingType {
    String,
    Integer,
    Number,
    Boolean,
    Array,
    Object,
}

/// Scope of a setting.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum SettingScope {
    User,
    Workspace,
    Folder,
    Language,
    Machine,
}

/// Schema generator for settings.
pub struct SettingsSchemaGenerator {
    generator: schemars::SchemaGenerator,
    settings: HashMap<String, SettingMetadata>,
}

impl SettingsSchemaGenerator {
    /// Create a new schema generator.
    pub fn new() -> Self {
        Self {
            generator: schemars::SchemaGenerator::default(),
            settings: HashMap::new(),
        }
    }

    /// Register a setting with metadata.
    pub fn register<T: JsonSchema>(&mut self, metadata: SettingMetadata) {
        let schema = self.generator.subschema_for::<T>();
        self.settings.insert(metadata.key.clone(), metadata);
    }

    /// Register a setting with a custom schema.
    pub fn register_with_schema(&mut self, metadata: SettingMetadata, schema: Schema) {
        self.settings.insert(metadata.key.clone(), metadata);
    }

    /// Generate the full JSON schema for all settings.
    pub fn generate_schema(&self) -> Schema {
        use std::collections::{BTreeMap, BTreeSet};

        let mut properties: BTreeMap<String, Schema> = BTreeMap::new();
        let mut required: BTreeSet<String> = BTreeSet::new();

        for (key, metadata) in &self.settings {
            let instance_type: schemars::schema::InstanceType = metadata.r#type.clone().into();
            let mut prop_schema = Schema::Object(schemars::schema::SchemaObject {
                instance_type: Some(schemars::schema::SingleOrVec::Single(Box::new(instance_type))),
                metadata: Some(Box::new(schemars::schema::Metadata {
                    title: Some(metadata.title.clone()),
                    description: Some(metadata.description.clone()),
                    default: metadata.default.as_ref().map(|v| v.clone().into_json()),
                    ..Default::default()
                })),
                ..Default::default()
            });

            if let Some(ref markdown) = metadata.markdown_description {
                if let Schema::Object(ref mut obj) = prop_schema {
                    obj.metadata.as_mut().unwrap().description = Some(markdown.clone());
                }
            }

            properties.insert(key.clone(), prop_schema);
            required.insert(key.clone());
        }

        Schema::Object(schemars::schema::SchemaObject {
            instance_type: Some(schemars::schema::SingleOrVec::Single(Box::new(
                schemars::schema::InstanceType::Object,
            ))),
            object: Some(Box::new(schemars::schema::ObjectValidation {
                properties: properties,
                required: required,
                ..Default::default()
            })),
            ..Default::default()
        })
    }

    /// Generate VS Code compatible settings schema.
    pub fn generate_vscode_schema(&self) -> serde_json::Value {
        let mut schema = serde_json::json!({
            "$schema": "http://json-schema.org/draft-07/schema#",
            "type": "object",
            "properties": {},
            "additionalProperties": false
        });

        let mut props = serde_json::Map::new();
        for (key, metadata) in &self.settings {
            let type_str = match metadata.r#type {
                SettingType::String => "string",
                SettingType::Integer => "integer",
                SettingType::Number => "number",
                SettingType::Boolean => "boolean",
                SettingType::Array => "array",
                SettingType::Object => "object",
            };
            let scope_str = match metadata.scope {
                SettingScope::User => "user",
                SettingScope::Workspace => "workspace",
                SettingScope::Folder => "folder",
                SettingScope::Language => "language",
                SettingScope::Machine => "machine",
            };
            let mut prop = serde_json::json!({
                "type": type_str,
                "title": metadata.title,
                "description": metadata.description,
                "scope": scope_str,
            });

            if let Some(default) = &metadata.default {
                prop["default"] = default.clone().into_json();
            }

            if let Some(enums) = &metadata.enum_values {
                prop["enum"] = serde_json::Value::Array(enums.iter().map(|v| v.clone().into_json()).collect());
            }

            if let Some(markdown) = &metadata.markdown_description {
                prop["markdownDescription"] = serde_json::Value::String(markdown.clone());
            }

            if let Some(deprecation) = &metadata.deprecation_message {
                prop["deprecationMessage"] = serde_json::Value::String(deprecation.clone());
            }

            props.insert(key.clone(), prop);
        }

        schema["properties"] = serde_json::Value::Object(props);
        schema
    }

    /// Get all registered setting metadata.
    pub fn settings(&self) -> &HashMap<String, SettingMetadata> {
        &self.settings
    }
}

impl Default for SettingsSchemaGenerator {
    fn default() -> Self {
        Self::new()
    }
}

impl From<SettingType> for schemars::schema::InstanceType {
    fn from(t: SettingType) -> Self {
        match t {
            SettingType::String => schemars::schema::InstanceType::String,
            SettingType::Integer => schemars::schema::InstanceType::Integer,
            SettingType::Number => schemars::schema::InstanceType::Number,
            SettingType::Boolean => schemars::schema::InstanceType::Boolean,
            SettingType::Array => schemars::schema::InstanceType::Array,
            SettingType::Object => schemars::schema::InstanceType::Object,
        }
    }
}

/// Built-in setting definitions for dng-code.
pub fn builtin_settings() -> Vec<SettingMetadata> {
    vec![
        // Editor settings
        SettingMetadata {
            key: "editor.fontSize".into(),
            title: "Font Size".into(),
            description: "Controls the font size in pixels.".into(),
            r#type: SettingType::Integer,
            default: Some(14.into()),
            enum_values: None,
            scope: SettingScope::User,
            tags: vec!["editor".into(), "appearance".into()],
            markdown_description: Some("Controls the font size of the editor in pixels.".into()),
            deprecation_message: None,
        },
        SettingMetadata {
            key: "editor.fontFamily".into(),
            title: "Font Family".into(),
            description: "Font family for the editor.".into(),
            r#type: SettingType::String,
            default: Some("JetBrains Mono, Fira Code, Consolas, monospace".into()),
            enum_values: None,
            scope: SettingScope::User,
            tags: vec!["editor".into(), "appearance".into()],
            markdown_description: None,
            deprecation_message: None,
        },
        SettingMetadata {
            key: "editor.tabSize".into(),
            title: "Tab Size".into(),
            description: "The number of spaces a tab is equal to.".into(),
            r#type: SettingType::Integer,
            default: Some(4.into()),
            enum_values: Some(vec![2.into(), 4.into(), 8.into()]),
            scope: SettingScope::User,
            tags: vec!["editor".into(), "indentation".into()],
            markdown_description: None,
            deprecation_message: None,
        },
        SettingMetadata {
            key: "editor.insertSpaces".into(),
            title: "Insert Spaces".into(),
            description: "Insert spaces when pressing Tab.".into(),
            r#type: SettingType::Boolean,
            default: Some(true.into()),
            enum_values: None,
            scope: SettingScope::User,
            tags: vec!["editor".into(), "indentation".into()],
            markdown_description: None,
            deprecation_message: None,
        },
        SettingMetadata {
            key: "editor.wordWrap".into(),
            title: "Word Wrap".into(),
            description: "Controls how lines should wrap.".into(),
            r#type: SettingType::String,
            default: Some("on".into()),
            enum_values: Some(vec!["off".into(), "on".into(), "wordWrapColumn".into(), "bounded".into()]),
            scope: SettingScope::User,
            tags: vec!["editor".into()],
            markdown_description: None,
            deprecation_message: None,
        },
        SettingMetadata {
            key: "editor.minimap.enabled".into(),
            title: "Minimap Enabled".into(),
            description: "Enable the minimap.".into(),
            r#type: SettingType::Boolean,
            default: Some(true.into()),
            enum_values: None,
            scope: SettingScope::User,
            tags: vec!["editor".into(), "minimap".into()],
            markdown_description: None,
            deprecation_message: None,
        },
        SettingMetadata {
            key: "editor.formatOnSave".into(),
            title: "Format On Save".into(),
            description: "Format file on save.".into(),
            r#type: SettingType::Boolean,
            default: Some(false.into()),
            enum_values: None,
            scope: SettingScope::User,
            tags: vec!["editor".into(), "formatting".into()],
            markdown_description: None,
            deprecation_message: None,
        },

        // Workbench settings
        SettingMetadata {
            key: "workbench.colorTheme".into(),
            title: "Color Theme".into(),
            description: "The color theme for the workbench.".into(),
            r#type: SettingType::String,
            default: Some("Default Dark+".into()),
            enum_values: None,
            scope: SettingScope::User,
            tags: vec!["workbench".into(), "appearance".into()],
            markdown_description: None,
            deprecation_message: None,
        },
        SettingMetadata {
            key: "workbench.sideBar.location".into(),
            title: "Side Bar Location".into(),
            description: "Side bar position.".into(),
            r#type: SettingType::String,
            default: Some("left".into()),
            enum_values: Some(vec!["left".into(), "right".into()]),
            scope: SettingScope::User,
            tags: vec!["workbench".into(), "layout".into()],
            markdown_description: None,
            deprecation_message: None,
        },

        // Files settings
        SettingMetadata {
            key: "files.autoSave".into(),
            title: "Auto Save".into(),
            description: "Controls auto-save behavior.".into(),
            r#type: SettingType::String,
            default: Some("off".into()),
            enum_values: Some(vec!["off".into(), "afterDelay".into(), "onFocusChange".into(), "onWindowChange".into()]),
            scope: SettingScope::User,
            tags: vec!["files".into()],
            markdown_description: None,
            deprecation_message: None,
        },
        SettingMetadata {
            key: "files.trimTrailingWhitespace".into(),
            title: "Trim Trailing Whitespace".into(),
            description: "Remove trailing whitespace on save.".into(),
            r#type: SettingType::Boolean,
            default: Some(true.into()),
            enum_values: None,
            scope: SettingScope::User,
            tags: vec!["files".into()],
            markdown_description: None,
            deprecation_message: None,
        },

        // Terminal settings
        SettingMetadata {
            key: "terminal.integrated.fontSize".into(),
            title: "Terminal Font Size".into(),
            description: "Terminal font size in pixels.".into(),
            r#type: SettingType::Integer,
            default: Some(13.into()),
            enum_values: None,
            scope: SettingScope::User,
            tags: vec!["terminal".into(), "appearance".into()],
            markdown_description: None,
            deprecation_message: None,
        },

        // Search settings
        SettingMetadata {
            key: "search.useRipgrep".into(),
            title: "Use Ripgrep".into(),
            description: "Use ripgrep for search.".into(),
            r#type: SettingType::Boolean,
            default: Some(true.into()),
            enum_values: None,
            scope: SettingScope::User,
            tags: vec!["search".into()],
            markdown_description: None,
            deprecation_message: None,
        },

        // LSP settings
        SettingMetadata {
            key: "lsp.enabled".into(),
            title: "LSP Enabled".into(),
            description: "Enable Language Server Protocol support.".into(),
            r#type: SettingType::Boolean,
            default: Some(true.into()),
            enum_values: None,
            scope: SettingScope::User,
            tags: vec!["lsp".into()],
            markdown_description: None,
            deprecation_message: None,
        },
    ]
}