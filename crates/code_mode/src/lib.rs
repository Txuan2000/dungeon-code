//! Local code execution mode - AI agent runs tools locally without cloud API calls.
//! Optimizes prompt/token usage via prompt cache and local tool execution.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod executor;
pub mod provider;

pub struct CodeMode {}

impl CodeMode {
    pub fn new() -> Self {
        Self {}
    }
}