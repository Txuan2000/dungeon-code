//! Extension host for WASM extensions.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use anyhow::Result;
use dng_extension_api::ExtensionApi;
use dng_extension_api::wasm_host::{ModuleId, WasmMessage};

/// Extension host that provides the bridge between the editor core and WASM extensions.
pub struct Exthost {
    /// Extension API for managing WASM modules.
    api: ExtensionApi,
}

impl Exthost {
    /// Create a new Exthost instance.
    pub fn new() -> Result<Self> {
        let api = ExtensionApi::new()?;
        Ok(Exthost { api })
    }

    /// Register a new WASM extension by name.
        pub fn register_extension(&self, name: &str, wasm_bytes: &[u8]) -> Result<ModuleId> {
        self.api.register_extension(name, wasm_bytes)
    }

    /// Get the ModuleId for a registered extension by name.
        pub fn get_extension_id(&self, name: &str) -> Option<ModuleId> {
        self.api.get_extension_id(name)
    }

    /// Get the extension name for a ModuleId.
        pub fn get_extension_name(&self, id: ModuleId) -> Option<String> {
        self.api.get_extension_name(id)
    }

    /// Instantiate a registered extension.
            pub fn instantiate_extension(&self, name: &str) -> Result<()> {
        self.api.instantiate_extension(name)
    }

    /// Call a function on a registered extension.
    pub fn call_extension_function(
        &self,
        name: &str,
        func_name: &str,
        ) -> Result<()> {
            self.api.call_extension_function(name, func_name)
    }

    /// Send a message to a registered extension.
        pub fn send_extension_message(&self, name: &str, message: WasmMessage) -> Result<()> {
        self.api.send_extension_message(name, message)
    }

    /// Get all messages received by an extension.
        pub fn get_extension_messages(&self, name: &str) -> Vec<WasmMessage> {
        self.api.get_extension_messages(name)
    }

    /// Check if an extension is loaded.
    pub fn is_extension_loaded(&self, name: &str) -> bool {
        self.api.is_extension_loaded(name)
    }

    /// List all registered extension names.
    pub fn list_extensions(&self) -> Vec<String> {
        self.api.list_extensions()
    }
}

impl Default for Exthost {
    fn default() -> Self {
        Self::new().unwrap_or_else(|e| {
            eprintln!("Failed to create Exthost: {}", e);
            Exthost {
                api: ExtensionApi::default(),
            }
        })
    }
}