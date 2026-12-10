//! LSP language adapters.

//! Language adapters and server configurations.

use std::collections::HashMap;
use std::path::PathBuf;

/// Type ID for language adapters.
pub type LanguageId = String;

/// Language server configuration.
#[derive(Debug, Clone)]
pub struct LanguageServer {
    /// Unique identifier for this language.
    pub id: LanguageId,
    /// Path to the language server executable.
    pub command: PathBuf,
    /// Arguments to pass to the language server.
    pub args: Vec<String>,
    /// Environment variables for the server process.
    pub env: HashMap<String, String>,
    /// Diagnostic severity thresholds.
        pub min_severity: Option<lsp_types::DiagnosticSeverity>,
    /// Whether to enable snippets in completions.
    pub snippets: bool,
}

impl LanguageServer {
    /// Create a new language server configuration.
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            command: PathBuf::new(),
            args: Vec::new(),
            env: HashMap::new(),
            min_severity: None,
            snippets: true,
        }
    }

    /// Set the command path.
    pub fn with_command(mut self, cmd: impl Into<PathBuf>) -> Self {
        self.command = cmd.into();
        self
    }

    /// Add an argument.
    pub fn with_arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into().into());
        self
    }
}

/// Adapters for different languages.
pub struct Adapters {
    /// Registered language servers.
    servers: HashMap<LanguageId, LanguageServer>,
}

impl Adapters {
    /// Create a new adapters registry.
    pub fn new() -> Self {
        Self {
            servers: HashMap::new(),
        }
    }

    /// Register a language server.
    pub fn register(&mut self, server: LanguageServer) {
        self.servers.insert(server.id.clone(), server);
    }

    /// Get a language server by ID.
    pub fn get(&self, id: &str) -> Option<&LanguageServer> {
        self.servers.get(id)
    }

    /// List all registered servers.
    pub fn list(&self) -> Vec<&str> {
        self.servers.keys().map(|s| s.as_str()).collect()
    }
}

impl Default for Adapters {
    fn default() -> Self {
        Self::new()
    }
}

/// Built-in language server configurations.
pub mod presets {
    use super::*;

    /// Rust analyzer configuration.
    pub fn rust_analyzer() -> LanguageServer {
        LanguageServer::new("rust")
            .with_command("rust-analyzer")
            .with_arg("--log-file")
            .with_arg("/tmp/rust-analyzer.log")
    }

    /// Python (pyright) configuration.
    pub fn pyright() -> LanguageServer {
        LanguageServer::new("python")
            .with_command("pyright-langserver")
    }

    /// TypeScript/JavaScript (tsserver) configuration.
    pub fn typescript() -> LanguageServer {
        LanguageServer::new("typescript")
            .with_command("typescript-language-server")
            .with_arg("--stdio")
    }
}
