use crate::cache::Cache;
use std::sync::{Arc, Mutex};

/* Provider-specific prompt cache that wraps a Cache instance and provides methods
 * for caching LLM prompt completions across different providers.
 * 
 * This is a simplified version that can be extended with actual
 * provider integrations (OpenAI, Ollama, candle-rs, etc.).
 */

pub struct ProviderCache {
    cache: Arc<Mutex<Cache>>,
}

impl ProviderCache {
    pub fn new(cache: crate::cache::Cache) -> Self {
        ProviderCache { cache: Arc::new(Mutex::new(cache)) }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.cache.lock().unwrap().get(key)
    }

    pub fn insert(&mut self, key: String, completion: String, ttl: u64) {
        self.cache.lock().unwrap().insert(key, completion, ttl);
    }

    pub fn len(&self) -> usize {
        self.cache.lock().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.cache.lock().unwrap().is_empty()
    }

    pub fn clear(&mut self) {
        self.cache.lock().unwrap().clear();
    }
}