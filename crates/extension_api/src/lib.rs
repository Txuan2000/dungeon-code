//! Extension API for WASM-based extensions (Tree-sitter grammars, language servers, debug adapters).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod wasm_host;
pub mod extension_host;

pub struct ExtensionApi {}

impl ExtensionApi {
    pub fn new() -> Self {
        Self {}
    }
}