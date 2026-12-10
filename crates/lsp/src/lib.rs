//! Language Server Protocol client, server lifecycle, and language adapters.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod client;
pub mod server;
pub mod adapters;

pub struct Lsp {}

impl Lsp {
    pub fn new() -> Self {
        Self {}
    }
}