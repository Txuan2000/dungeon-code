//! SQLite key-value storage, storage.json state, user data profiles.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod kv_store;
pub mod profiles;

pub struct Storage {}

impl Storage {
    pub fn new() -> Self {
        Self {}
    }
}