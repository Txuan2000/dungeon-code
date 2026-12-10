//! Terminal module for PTY-based terminal emulation.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![warn(clippy::all)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

pub mod terminal {
    /// Terminal screen interface
    pub use dng_terminal::Terminal;
}