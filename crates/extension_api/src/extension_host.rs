//! Extension host.

use anyhow::Result;
use crate::wasm_host::{WasmHost, WasmModuleConfig, WasmMessage, ModuleId};

/// Extension host that manages and communicates with WASM-based extensions.
pub struct ExtensionHost {
    /// Underlying WASM host for module loading and execution.
    wasm_host: WasmHost,
    /// Registered extension module IDs.
    pub extensions: dashmap::DashMap<String, ModuleId>,
    /// Name to ID mapping for extensions.
    pub extension_names: dashmap::DashMap<String, String>,
}

impl ExtensionHost {
    /// Create a new ExtensionHost with a WASM backend.
    pub fn new() -> Result<Self> {
        let wasm_host = WasmHost::new()?;
        Ok(ExtensionHost {
            wasm_host,
            extensions: dashmap::DashMap::new(),
            extension_names: dashmap::DashMap::new(),
        })
    }

    /// Register a new WASM extension by name.
    pub fn register_extension(&self, name: &str, wasm_bytes: &[u8]) -> Result<ModuleId> {
        let id = self.wasm_host.load_module(name, wasm_bytes)?;

        self.extensions.insert(name.to_string(), id);
        self.extension_names.insert(id.to_string(), name.to_string());

        Ok(id)
    }

    /// Get the ModuleId for a registered extension by name.
    pub fn get_extension_id(&self, name: &str) -> Option<ModuleId> {
            self.extensions.get(name).map(|r| *r.value())
    }

    /// Get the extension name for a ModuleId.
    pub fn get_extension_name(&self, id: ModuleId) -> Option<String> {
            self.extension_names.get(&id.to_string()).map(|r| r.value().clone())
    }

    /// Instantiate a registered extension.
                pub fn instantiate_extension(&self, name: &str) -> anyhow::Result<()> {
        if let Some(id) = self.get_extension_id(name) {
                    self.wasm_host.instantiate(id)
        } else {
            anyhow::bail!("Extension not found: {}", name)
        }
    }

    /// Call a function on a registered extension.
    pub fn call_extension_function(
        &self,
        name: &str,
        func_name: &str,
        ) -> Result<()> {
        if let Some(id) = self.get_extension_id(name) {
                self.wasm_host.call_function(func_name)
        } else {
            anyhow::bail!("Extension not found: {}", name)
        }
    }

    /// Send a message to a registered extension.
    pub fn send_extension_message(&self, name: &str, message: WasmMessage) -> Result<()> {
        if let Some(id) = self.get_extension_id(name) {
            self.wasm_host.send_message(id, message);
            Ok(())
        } else {
            anyhow::bail!("Extension not found: {}", name)
        }
    }

    /// Get all messages received by an extension.
    pub fn get_extension_messages(&self, name: &str) -> Vec<WasmMessage> {
        if let Some(id) = self.get_extension_id(name) {
            self.wasm_host.get_messages(id)
        } else {
            vec![]
        }
    }

    /// Check if an extension is loaded.
    pub fn is_extension_loaded(&self, name: &str) -> bool {
        if let Some(id) = self.get_extension_id(name) {
            self.wasm_host.is_loaded(id)
        } else {
            false
        }
    }
}

impl Default for ExtensionHost {
    fn default() -> Self {
        Self::new().unwrap_or_else(|e| {
            eprintln!("Failed to create ExtensionHost: {}", e);
            ExtensionHost {
                wasm_host: WasmHost::default(),
                extensions: dashmap::DashMap::new(),
                extension_names: dashmap::DashMap::new(),
            }
        })
    }
}
