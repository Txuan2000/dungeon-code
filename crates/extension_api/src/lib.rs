//! Extension API for WASM-based extensions (Tree-sitter grammars, language servers, debug adapters).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod wasm_host;
pub use wasm_host::WasmMessage;
pub mod commands;
pub mod views;
pub mod keybindings;
pub mod extension_host;
pub struct ExtensionApi {
    /// Host managing WASM module loading and execution.
    host: extension_host::ExtensionHost,
    /// Registered commands from extensions.
    commands: dashmap::DashMap<String, commands::Command>,
    /// Registered views from extensions.
    views: dashmap::DashMap<String, views::View>,
    /// Registered keybindings from extensions.
    keybindings: dashmap::DashMap<String, keybindings::Keybinding>,
}

impl ExtensionApi {
    /// Create a new ExtensionApi instance.
        pub fn new() -> anyhow::Result<Self> {
                let host = extension_host::ExtensionHost::new()?;
                Ok(ExtensionApi {
                    host,
                    commands: dashmap::DashMap::new(),
                    views: dashmap::DashMap::new(),
                    keybindings: dashmap::DashMap::new(),
                })
            }

    /// Register a new WASM extension by name.
            pub fn register_extension(&self, name: &str, wasm_bytes: &[u8]) -> anyhow::Result<crate::wasm_host::ModuleId> {
        self.host.register_extension(name, wasm_bytes)
    }

    /// Get the ModuleId for a registered extension by name.
        pub fn get_extension_id(&self, name: &str) -> Option<crate::wasm_host::ModuleId> {
        self.host.get_extension_id(name)
    }

    /// Get the extension name for a ModuleId.
        pub fn get_extension_name(&self, id: crate::wasm_host::ModuleId) -> Option<String> {
        self.host.get_extension_name(id)
    }

    /// Instantiate a registered extension.
                        pub fn instantiate_extension(&self, name: &str) -> anyhow::Result<()> {
                self.host.instantiate_extension(name)
            }

    /// Call a function on a registered extension.
    pub fn call_extension_function(
        &self,
        name: &str,
        func_name: &str,
        ) -> anyhow::Result<()> {
            self.host.call_extension_function(name, func_name)
    }

    /// Send a message to a registered extension.
                pub fn send_extension_message(&self, name: &str, message: WasmMessage) -> anyhow::Result<()> {
                    self.host.send_extension_message(name, message)
    }

    /// Get all messages received by an extension.
                pub fn get_extension_messages(&self, name: &str) -> Vec<WasmMessage> {
                self.host.get_extension_messages(name)
    }

    /// Check if an extension is loaded.
    pub fn is_extension_loaded(&self, name: &str) -> bool {
        self.host.is_extension_loaded(name)
    }

    /// List all registered extension names.
    pub fn list_extensions(&self) -> Vec<String> {
        self.host
            .extensions
            .iter()
            .map(|entry| entry.key().clone())
            .collect()
    }

    /// Register a command with the API.
    pub fn register_command(&mut self, command: commands::Command) {
        self.commands.insert(command.id.clone(), command);
    }

    /// Get a registered command by ID.
        pub fn get_command(&self, id: &str) -> Option<commands::Command> {
            self.commands.get(id).map(|entry| entry.value().clone())
    }

    /// List all registered commands.
        pub fn list_commands(&self) -> Vec<commands::Command> {
            self.commands.iter().map(|entry| entry.value().clone()).collect()
    }

    /// Register a view with the API.
    pub fn register_view(&mut self, view: views::View) {
        self.views.insert(view.id.clone(), view);
    }

    /// Get a registered view by ID.
        pub fn get_view(&self, id: &str) -> Option<views::View> {
            self.views.get(id).map(|entry| entry.value().clone())
    }

    /// List all registered views.
        pub fn list_views(&self) -> Vec<views::View> {
                self.views.iter().map(|entry| (*entry.value()).clone()).collect()
    }

    /// Register a keybinding with the API.
    pub fn register_keybinding(&mut self, keybinding: keybindings::Keybinding) {
        self.keybindings.insert(keybinding.key.clone(), keybinding);
    }

    /// Get a registered keybinding by key.
        pub fn get_keybinding(&self, key: &str) -> Option<keybindings::Keybinding> {
            self.keybindings.get(key).map(|entry| entry.value().clone())
    }

    /// List all registered keybindings.
        pub fn list_keybindings(&self) -> Vec<keybindings::Keybinding> {
            self.keybindings.iter().map(|entry| entry.value().clone()).collect()
    }
}

impl Default for ExtensionApi {
    fn default() -> Self {
        Self::new().unwrap_or_else(|e| {
            eprintln!("Failed to create ExtensionApi: {}", e);
            ExtensionApi {
                host: extension_host::ExtensionHost::default(),
                commands: dashmap::DashMap::new(),
                views: dashmap::DashMap::new(),
                keybindings: dashmap::DashMap::new(),
            }
        })
    }
}