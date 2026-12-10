//! File and text search over ripgrep, and the query builder.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod query;

pub struct Search {}

impl Search {
    pub fn new() -> Self {
        Self {}
    }
}