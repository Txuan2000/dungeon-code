//! Main application binary: workbench, editor, terminal, webviews, platform glue
//!
//! This is the only crate that depends on egui directly.
//! All other crates are plain data and I/O.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![warn(clippy::all)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

pub mod application;
pub mod commands;
pub mod contextkey;
pub mod editor;
pub mod keybindings;
pub mod layout;
pub mod main_thread;
pub mod main_thread_commands;
pub mod menus;
pub mod part_view;
pub mod part_grid;
pub mod perf;
pub mod profile;
pub mod product;
pub mod scm;
pub mod search_model;
pub mod settings;
pub mod shell_env;
pub mod syntax;
pub mod terminal;
pub mod theme;
pub mod update;
pub mod windows_state;
pub mod workbench;
pub mod workbench_part;

mod clipboard;
mod debug;
mod diff_editor;
mod explorer;
mod host_requests;
mod host_sync;
mod keyboard;
mod language_packs;
mod launch;
mod markdown_preview;
mod notebook;
mod output;
mod problems;
mod quick_open;
mod scm_view;
mod search_view;
mod settings_editor;
mod status_bar;
mod task;
mod text_input;
mod title_bar;
mod welcome;

/// Re-export commonly used types
pub use application::Application;
pub use workbench::Workbench;

/// Application entry point
pub fn run() -> anyhow::Result<()> {
    application::Application::run()
}