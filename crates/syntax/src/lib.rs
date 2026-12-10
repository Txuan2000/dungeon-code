//! Syntax highlighting, Tree-sitter integration, rope-based text buffers.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod highlighter;
pub mod buffer;

pub struct Syntax {}

impl Syntax {
    pub fn new() -> Self {
        Self {}
    }
}