//! Terminal screen: libghostty-vt behind the types the terminal draws from.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod screen;
pub mod pty;

pub struct Terminal {}

impl Terminal {
    pub fn new() -> Self {
        Self {}
    }
}