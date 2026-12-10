//! Line and character diff algorithms.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod line_diff;
pub mod char_diff;

pub struct Diff {}

impl Diff {
    pub fn new() -> Self {
        Self {}
    }
}