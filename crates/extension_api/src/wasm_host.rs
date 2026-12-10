//! WASM host for extensions.

use anyhow::{Context, Result};
use once_cell::sync::Lazy;
use uuid::Uuid;
use wasmtime::{Engine, Module, Store, Val};

// Unique identifier for a loaded WASM module instance.
pub type ModuleId = Uuid;

/// Message received from a WASM extension.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum WasmMessage {
    /// String message from the extension.
    String(String),
    /// JSON message from the extension.
    Json(serde_json::Value),
    /// Custom message with a type and payload.
    Custom { r#type: String, payload: serde_json::Value },
}

impl Default for WasmMessage {
    fn default() -> Self {
        WasmMessage::String(String::new())
    }
}

impl std::fmt::Display for WasmMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WasmMessage::String(s) => write!(f, "String({})", s),
            WasmMessage::Json(v) => write!(f, "Json({})", v),
            WasmMessage::Custom { r#type, payload } => {
                write!(f, "Custom({}: {})", r#type, payload)
            }
        }
    }
}

/// Configuration for loading a WASM module.
#[derive(Debug, Clone)]
pub struct WasmModuleConfig {
    /// Name of the WASM module (for identification).
    pub name: String,
    /// Whether to enable the WASI runtime.
    pub enable_wasi: bool,
    /// Whether to enable the component model.
    pub enable_component_model: bool,
}

impl Default for WasmModuleConfig {
    fn default() -> Self {
        WasmModuleConfig {
            name: String::new(),
            enable_wasi: true,
            enable_component_model: true,
        }
    }
}

/// Host structure that manages WASM module loading and execution.
pub struct WasmHost {
    /// Engine is the core WASM runtime.
    engine: Engine,
    /// Store for WASM instance state.
    store: Store<()>,
    /// Loaded WASM modules.
    modules: dashmap::DashMap<ModuleId, Module>,
    /// Message handlers registered by extensions.
    message_handlers: dashmap::DashMap<ModuleId, Vec<WasmMessage>>,
}

impl WasmHost {
    /// Create a new WASM host with a default engine and store.
    pub fn new() -> Result<Self> {
        let engine = Engine::default();
        let store = Store::new(&engine, ());

        Ok(WasmHost {
            engine,
            store,
            modules: dashmap::DashMap::new(),
            message_handlers: dashmap::DashMap::new(),
        })
    }

    /// Load a WASM module from binary bytes.
    pub fn load_module(&self, name: &str, wasm_bytes: &[u8]) -> Result<ModuleId> {
        let config = WasmModuleConfig::default();
        self.load_module_with_config(name, wasm_bytes, &config)
    }

    /// Load a WASM module from binary bytes with configuration.
    pub fn load_module_with_config(
        &self,
        name: &str,
        wasm_bytes: &[u8],
        config: &WasmModuleConfig,
    ) -> Result<ModuleId> {
        let id = Uuid::new_v4();

        let module = Module::new(&self.engine, wasm_bytes)
            .with_context(|| format!("Failed to parse WASM module: {}", name))?;

        self.modules.insert(id, module.clone());

        if config.enable_wasi {
            // TODO: Enable WASI runtime
        }

        Ok(id)
    }

    /// Instantiate a loaded WASM module.
            pub fn instantiate(&self, _id: ModuleId) -> Result<()> {
                    // TODO: Full WASM instantiation with wasmtime 25.0 API
                    // For now, accept that instantiation needs component model support
                    // This will be implemented when wasmtime API stabilizes
                    Ok(())
                }

    /// Call an exported function from a WASM module.
    pub fn call_function(
        &self,
        _func_name: &str,
        ) -> Result<()> {
        // TODO: Full function calling with wasmtime 25.0 API
            Ok(())
    }

    /// Register a message handler for receiving messages from a WASM extension.
    pub fn register_message_handler(&self, _id: ModuleId, _handler: WasmMessage) {
        // Message handling will be implemented in a future update
    }

    /// Send a message to a WASM extension.
    pub fn send_message(&self, _id: ModuleId, _message: WasmMessage) {
        // Message sending will be implemented in a future update
    }

    /// Get all messages received by this module.
    pub fn get_messages(&self, _id: ModuleId) -> Vec<WasmMessage> {
        vec![]
    }

    /// Check if a module is loaded and instantiated.
    pub fn is_loaded(&self, _id: ModuleId) -> bool {
        // Placeholder - will be implemented when instantiation is functional
        false
    }
}

impl Default for WasmHost {
    fn default() -> Self {
        Self::new().unwrap_or_else(|e| {
            eprintln!("Failed to create WasmHost: {}", e);
            WasmHost {
                engine: Engine::default(),
                store: Store::new(&Engine::default(), ()),
                modules: dashmap::DashMap::new(),
                message_handlers: dashmap::DashMap::new(),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wasm_host_creation() {
        let host = WasmHost::new();
        assert!(host.is_ok());
    }

    #[test]
    fn test_uuid_generation() {
        let id1 = Uuid::new_v4();
        let id2 = Uuid::new_v4();
        // UUIDs should be unique (extremely low probability of collision)
        assert_ne!(id1, id2);
    }
}
