//! Configuration registry - manages layers and provides unified access.

use crate::error::Result;
use crate::layer::{Layer, LayerId, LayerSource};
use crate::settings::{Settings, SettingsValue};
use crate::watch::{WatchEvent, WatchHandle};
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};
use tracing::{debug, info, warn};

/// Builder for creating a configuration registry.
pub struct RegistryBuilder {
    config_dir: Option<PathBuf>,
    workspace_dir: Option<PathBuf>,
    custom_layers: Vec<(LayerId, Layer)>,
}

impl RegistryBuilder {
    /// Create a new builder.
    pub fn new() -> Self {
        Self {
            config_dir: None,
            workspace_dir: None,
            custom_layers: Vec::new(),
        }
    }

    /// Set the user config directory.
    pub fn config_dir(mut self, path: PathBuf) -> Self {
        self.config_dir = Some(path);
        self
    }

    /// Set the workspace directory.
    pub fn workspace_dir(mut self, path: PathBuf) -> Self {
        self.workspace_dir = Some(path);
        self
    }

    /// Add a custom layer.
    pub fn layer(mut self, id: LayerId, layer: Layer) -> Self {
        self.custom_layers.push((id, layer));
        self
    }

    /// Build the registry.
    pub async fn build(self) -> Result<Registry> {
        Registry::new(self).await
    }
}

impl Default for RegistryBuilder {
    fn default() -> Self {
        Self::new()
    }
}

/// Main configuration registry.
pub struct Registry {
    layers: Arc<RwLock<HashMap<LayerId, Layer>>>,
    merged: Arc<RwLock<Settings>>,
    watchers: Arc<RwLock<HashMap<LayerId, WatchHandle>>>,
    event_tx: mpsc::Sender<WatchEvent>,
    config_dir: PathBuf,
    workspace_dir: Option<PathBuf>,
}

impl Registry {
    /// Create a new registry from a builder.
    async fn new(builder: RegistryBuilder) -> Result<Self> {
        let config_dir = builder.config_dir.unwrap_or_else(|| {
            if let Ok(dir) = std::env::var("APPDATA") {
                PathBuf::from(dir).join("dng-code")
            } else if let Ok(dir) = std::env::var("HOME") {
                PathBuf::from(dir).join(".config").join("dng-code")
            } else {
                PathBuf::from(".").join("dng-code")
            }
        });

        let workspace_dir = builder.workspace_dir;

        let (event_tx, event_rx) = mpsc::channel(100);

        let registry = Self {
            layers: Arc::new(RwLock::new(HashMap::new())),
            merged: Arc::new(RwLock::new(Settings::new())),
            watchers: Arc::new(RwLock::new(HashMap::new())),
            event_tx,
            config_dir,
            workspace_dir,
        };

        // Load all layers
        registry.load_all_layers(&builder.custom_layers).await?;

        // Start watching for changes
        registry.start_watching().await?;

        // Start event processor
        let registry_clone = registry.clone();
        tokio::spawn(async move {
            registry_clone.process_events(event_rx).await;
        });

        Ok(registry)
    }

    /// Load all configuration layers.
    async fn load_all_layers(&self, custom_layers: &[(LayerId, Layer)]) -> Result<()> {
        let mut layers = self.layers.write().await;

        // 1. Defaults layer (built-in)
        let defaults = Self::create_defaults_layer();
        layers.insert(LayerId::Defaults, defaults);

        // 2. User layer
        let user_path = self.config_dir.join("settings.jsonc");
        if user_path.exists() {
            let user_layer = Layer::from_file(LayerId::User, user_path)?;
            layers.insert(LayerId::User, user_layer);
        } else {
            layers.insert(LayerId::User, Layer::new(LayerId::User, LayerSource::File(user_path)));
        }

        // 3. Workspace layer
        if let Some(ws_dir) = &self.workspace_dir {
            let ws_path = ws_dir.join(".dng-code").join("settings.jsonc");
            if ws_path.exists() {
                let ws_layer = Layer::from_file(LayerId::Workspace, ws_path)?;
                layers.insert(LayerId::Workspace, ws_layer);
            } else {
                layers.insert(LayerId::Workspace, Layer::new(LayerId::Workspace, LayerSource::File(ws_path)));
            }
        } else {
            layers.insert(LayerId::Workspace, Layer::new(LayerId::Workspace, LayerSource::Memory));
        }

        // 4. Folder layer (will be set per folder)
        layers.insert(LayerId::Folder, Layer::new(LayerId::Folder, LayerSource::Memory));

        // 5. Language layer (empty initially)
        layers.insert(LayerId::Language, Layer::new(LayerId::Language, LayerSource::Memory));

        // 6. Runtime layer (empty initially)
        layers.insert(LayerId::Runtime, Layer::new(LayerId::Runtime, LayerSource::Memory));

        // 7. Custom layers
        for (id, layer) in custom_layers {
            layers.insert(*id, layer.clone());
        }

        // Recompute merged settings
        self.recompute_merged().await;

        Ok(())
    }

    /// Create the built-in defaults layer.
    fn create_defaults_layer() -> Layer {
        let mut layer = Layer::new(LayerId::Defaults, LayerSource::Builtin);
        
        // Editor defaults
        layer.set("editor.fontSize".into(), 14.into());
        layer.set("editor.fontFamily".into(), "JetBrains Mono, Fira Code, Consolas, monospace".into());
        layer.set("editor.lineHeight".into(), 1.5.into());
        layer.set("editor.tabSize".into(), 4.into());
        layer.set("editor.insertSpaces".into(), true.into());
        layer.set("editor.detectIndentation".into(), true.into());
        layer.set("editor.wordWrap".into(), "on".into());
        layer.set("editor.minimap.enabled".into(), true.into());
        layer.set("editor.lineNumbers".into(), "on".into());
        layer.set("editor.cursorBlinking".into(), "blink".into());
        layer.set("editor.cursorStyle".into(), "line".into());
        layer.set("editor.smoothScrolling".into(), true.into());
        layer.set("editor.formatOnSave".into(), false.into());
        layer.set("editor.formatOnPaste".into(), false.into());
        layer.set("editor.trimAutoWhitespace".into(), true.into());
        
        // Workbench defaults
        layer.set("workbench.colorTheme".into(), "Default Dark+".into());
        layer.set("workbench.iconTheme".into(), "vs-seti".into());
        layer.set("workbench.sideBar.location".into(), "left".into());
        layer.set("workbench.activityBar.visible".into(), true.into());
        layer.set("workbench.statusBar.visible".into(), true.into());
        layer.set("workbench.startupEditor".into(), "welcomePage".into());
        
        // Files defaults
        layer.set("files.autoSave".into(), "off".into());
        layer.set("files.autoSaveDelay".into(), 1000.into());
        layer.set("files.hotExit".into(), "onExit".into());
        layer.set("files.encoding".into(), "utf8".into());
        layer.set("files.eol".into(), "\n".into());
        layer.set("files.trimTrailingWhitespace".into(), true.into());
        layer.set("files.insertFinalNewline".into(), true.into());
        layer.set("files.trimFinalNewlines".into(), true.into());
        
        // Search defaults
        layer.set("search.useRipgrep".into(), true.into());
        layer.set("search.maxResults".into(), 10000.into());
        layer.set("search.followSymlinks".into(), false.into());
        
        // Terminal defaults
        layer.set("terminal.integrated.fontSize".into(), 13.into());
        layer.set("terminal.integrated.fontFamily".into(), "JetBrains Mono, Fira Code, Consolas, monospace".into());
        layer.set("terminal.integrated.cursorBlinking".into(), true.into());
        layer.set("terminal.integrated.cursorStyle".into(), "line".into());
        layer.set("terminal.integrated.scrollback".into(), 10000.into());
        
        // LSP defaults
        layer.set("lsp.enabled".into(), true.into());
        layer.set("lsp.autoStart".into(), true.into());
        
        layer
    }

    /// Recompute merged settings from all layers.
    async fn recompute_merged(&self) {
        let layers = self.layers.read().await;
        let mut merged = Settings::new();
        
        for layer_id in LayerId::all() {
            if let Some(layer) = layers.get(&layer_id) {
                let mut s = Settings::new();
                for (k, v) in &layer.data {
                    s.set(k.clone(), v.clone());
                }
                merged.merge(&s);
            }
        }
        
        *self.merged.write().await = merged;
    }

    /// Start watching configuration files for changes.
    async fn start_watching(&self) -> Result<()> {
        let mut watchers = self.watchers.write().await;
        
        // Watch user config
        let user_path = self.config_dir.join("settings.jsonc");
        if let Some(parent) = user_path.parent() {
            if parent.exists() {
                let handle = WatchHandle::watch_default(parent, self.event_tx.clone()).await?;
                watchers.insert(LayerId::User, handle);
            }
        }
        
        // Watch workspace config
        if let Some(ws_dir) = &self.workspace_dir {
            let ws_path = ws_dir.join(".dng-code").join("settings.jsonc");
            if let Some(parent) = ws_path.parent() {
                if parent.exists() {
                    let handle = WatchHandle::watch_default(parent, self.event_tx.clone()).await?;
                    watchers.insert(LayerId::Workspace, handle);
                }
            }
        }
        
        Ok(())
    }

    /// Process file watch events.
    async fn process_events(&self, mut rx: mpsc::Receiver<WatchEvent>) {
        while let Some(event) = rx.recv().await {
            match event {
                WatchEvent::FileChanged { layer_id, path } => {
                    debug!("Config file changed: {:?} for layer {:?}", path, layer_id);
                    if let Err(e) = self.reload_layer(layer_id, &path).await {
                        warn!("Failed to reload config layer {:?}: {}", layer_id, e);
                    }
                }
                WatchEvent::FileCreated { layer_id, path } => {
                    debug!("Config file created: {:?} for layer {:?}", path, layer_id);
                    if let Err(e) = self.reload_layer(layer_id, &path).await {
                        warn!("Failed to load new config layer {:?}: {}", layer_id, e);
                    }
                }
                WatchEvent::FileRemoved { layer_id, path } => {
                    debug!("Config file removed: {:?} for layer {:?}", path, layer_id);
                    if let Err(e) = self.reload_layer(layer_id, &path).await {
                        warn!("Failed to handle removed config layer {:?}: {}", layer_id, e);
                    }
                }
            }
        }
    }

    /// Reload a specific layer.
    async fn reload_layer(&self, layer_id: LayerId, path: &Path) -> Result<()> {
        let new_layer = match layer_id {
            LayerId::User | LayerId::Workspace => {
                if path.exists() {
                    Layer::from_file(layer_id, path.to_path_buf())?
                } else {
                    Layer::new(layer_id, LayerSource::File(path.to_path_buf()))
                }
            }
            _ => return Ok(()), // Other layers not watched
        };

        {
            let mut layers = self.layers.write().await;
            layers.insert(layer_id, new_layer);
        }

        self.recompute_merged().await;
        info!("Reloaded config layer: {:?}", layer_id);
        Ok(())
    }

    /// Get a setting value by key.
    pub async fn get(&self, key: &str) -> Option<SettingsValue> {
        let merged = self.merged.read().await;
        merged.get(key).cloned()
    }

    /// Get a typed setting value.
    pub async fn get_typed<T: for<'de> Deserialize<'de>>(&self, key: &str) -> Option<T> {
        let merged = self.merged.read().await;
        merged.get_typed(key)
    }

    /// Get a setting with a default.
    pub async fn get_or<T: for<'de> Deserialize<'de>>(&self, key: &str, default: T) -> T {
        let merged = self.merged.read().await;
        merged.get_or(key, default)
    }

    /// Set a runtime setting (highest priority).
    pub async fn set_runtime(&self, key: String, value: SettingsValue) -> Result<()> {
        let mut layers = self.layers.write().await;
        if let Some(runtime) = layers.get_mut(&LayerId::Runtime) {
            runtime.set(key, value);
            drop(layers);
            self.recompute_merged().await;
            Ok(())
        } else {
            Err(crate::error::ConfigError::InvalidLayer("Runtime layer not found".into()))
        }
    }

    /// Set a runtime setting with a typed value.
    pub async fn set_runtime_typed<T: Serialize>(&self, key: String, value: T) -> Result<()> {
        let sv = SettingsValue::from_typed(value)?;
        self.set_runtime(key, sv).await
    }

    /// Get all settings as a merged object.
    pub async fn all(&self) -> Settings {
        self.merged.read().await.clone()
    }

    /// Get a specific layer.
    pub async fn layer(&self, id: LayerId) -> Option<Layer> {
        self.layers.read().await.get(&id).cloned()
    }

    /// Update a layer (for user/workspace settings).
    pub async fn update_layer(&self, id: LayerId, data: HashMap<String, SettingsValue>) -> Result<()> {
        let mut layers = self.layers.write().await;
        if let Some(layer) = layers.get_mut(&id) {
            layer.data = data;
            drop(layers);
            self.recompute_merged().await;
            Ok(())
        } else {
            Err(crate::error::ConfigError::InvalidLayer(format!("Layer {:?} not found", id)))
        }
    }

    /// Save a layer to its source file.
    pub async fn save_layer(&self, id: LayerId) -> Result<()> {
        let layer = {
            let layers = self.layers.read().await;
            layers.get(&id).cloned()
        };

        if let Some(layer) = layer {
            if let LayerSource::File(path) = &layer.source {
                    let content = self.layer_to_json(&layer)?;
                std::fs::write(path, content)?;
                info!("Saved config layer {:?} to {:?}", id, path);
            }
        }
        Ok(())
    }

    /// Convert a layer to JSON string.
    fn layer_to_json(&self, layer: &Layer) -> Result<String> {
        let mut json_map = serde_json::Map::new();
        for (key, value) in &layer.data {
            Self::set_nested(&mut json_map, key, value.clone().into_json());
        }
        let json = serde_json::Value::Object(json_map);
        Ok(serde_json::to_string(&json)?)
    }

    /// Set a nested value in a JSON map using dot notation.
    fn set_nested(map: &mut serde_json::Map<String, serde_json::Value>, key: &str, value: serde_json::Value) {
        let parts: Vec<&str> = key.split('.').collect();
        let mut current = map;
        for (i, part) in parts.iter().enumerate() {
            if i == parts.len() - 1 {
                current.insert(part.to_string(), value.clone());
            } else {
                current = current
                    .entry(part.to_string())
                    .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()))
                    .as_object_mut()
                    .unwrap();
            }
        }
    }
}

impl Clone for Registry {
    fn clone(&self) -> Self {
        Self {
            layers: self.layers.clone(),
            merged: self.merged.clone(),
            watchers: self.watchers.clone(),
            event_tx: self.event_tx.clone(),
            config_dir: self.config_dir.clone(),
            workspace_dir: self.workspace_dir.clone(),
        }
    }
}