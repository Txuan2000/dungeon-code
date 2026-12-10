//! Cross-provider prompt caching system for LLM requests.
//! Reduces costs and latency by leveraging provider-specific caching mechanisms.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod cache;
pub mod provider_cache;

/// A cross-provider prompt cache that reduces LLM costs and latency.
pub struct PromptCache {
    provider_cache: provider_cache::ProviderCache,
}

impl PromptCache {
    pub fn new(cache: crate::cache::Cache) -> Self {
        PromptCache {
            provider_cache: provider_cache::ProviderCache::new(cache),
        }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.provider_cache.get(key)
    }

    pub fn insert(&mut self, key: String, completion: String, ttl: u64) {
        self.provider_cache.insert(key, completion, ttl);
    }

    pub fn len(&self) -> usize {
        self.provider_cache.len()
    }

    pub fn is_empty(&self) -> bool {
        self.provider_cache.is_empty()
    }

    pub fn clear(&mut self) {
        self.provider_cache.clear();
    }
}
