//! Extension host for WASM extensions.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub struct Exthost {}

impl Exthost {
    pub fn new() -> Self {
        Self {}
    }
}