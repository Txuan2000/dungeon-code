//! Cross-provider prompt caching system for LLM requests.
//! Reduces costs and latency by leveraging provider-specific caching mechanisms.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod cache;
pub mod provider_cache;

pub struct PromptCache {}

impl PromptCache {
    pub fn new() -> Self {
        Self {}
    }
}