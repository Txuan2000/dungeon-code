//! Language Server Protocol client, server lifecycle, and language adapters.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod client;
pub mod server;
pub mod adapters;

pub use client::LspClient;
pub use adapters::{Adapters, LanguageServer};

/// Main LSP module entry point.
pub struct Lsp {
    /// Language server registry.
    pub adapters: Adapters,
}

impl Lsp {
    /// Create a new LSP module.
    pub fn new() -> Self {
        Self {
            adapters: Adapters::new(),
        }
    }

    /// Register a language server.
    pub fn register_server(&mut self, server: LanguageServer) {
        self.adapters.register(server);
    }
}

impl Default for Lsp {
    fn default() -> Self {
        Self::new()
    }
}