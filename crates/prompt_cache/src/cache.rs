use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

/* A prompt hash cache that stores prompt/reply pairs.
 * Uses the prompt string itself as the key.
 * Entries can have TTL for automatic expiration.
 */

/// A cached prompt entry with its completion and metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheEntry {
    pub key: String,
    pub completion: String,
    pub created_at: u64,
    pub ttl: u64,
}

impl CacheEntry {
    pub fn new(key: String, completion: String, ttl: u64) -> Self {
        let created_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        CacheEntry {
            key,
            completion,
            created_at,
            ttl,
        }
    }

    pub fn is_expired(&self) -> bool {
        if self.ttl == 0 {
            return false;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        now.saturating_sub(self.created_at) > self.ttl
    }
}

/// A prompt hash cache that stores prompt/reply pairs.
///
/// Uses the prompt string itself as the key.
/// Entries can have TTL for automatic expiration.
pub struct Cache {
    entries: HashMap<String, CacheEntry>,
    size_limit: usize,
    current_size: usize,
}

impl Cache {
    pub fn new(size_limit: usize) -> Self {
        Cache {
            entries: HashMap::new(),
            size_limit,
            current_size: 0,
        }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.entries.get(key).filter(|entry| !entry.is_expired()).map(|entry| entry.completion.clone())
    }

    pub fn insert(&mut self, key: String, completion: String, ttl: u64) {
        let entry_size = std::mem::size_of::<CacheEntry>() + completion.len();

        // Check size limit before inserting
        if self.size_limit > 0 {
            let current = self.current_size + entry_size;
            if current > self.size_limit {
                // Remove oldest entries until we fit
                let mut entries_to_remove: Vec<String> = self.entries.keys().cloned().collect();
                entries_to_remove.sort_by_key(|k| {
                    self.entries.get(k).map(|e| e.created_at).unwrap_or(0)
                });

                let mut removed_size = 0;
                for remove_key in &entries_to_remove {
                    if let Some(entry) = self.entries.remove(remove_key) {
                        removed_size += std::mem::size_of_val(&entry) + entry.completion.len();
                        self.current_size -= removed_size;
                        if self.current_size + entry_size <= self.size_limit {
                            break;
                        }
                    }
                }
            }
        }

        let entry = CacheEntry::new(key.clone(), completion, ttl);

        let existing = self.entries.insert(key.clone(), entry);
        if let Some(old) = existing {
            self.current_size -= std::mem::size_of_val(&old) + old.completion.len();
        }
        self.current_size += entry_size;
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.current_size = 0;
    }
}
