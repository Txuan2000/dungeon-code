//! UI-free core of dng-code (files, settings, search, terminal, logs, updates).
//! Kept out of the GPUI binary so it builds and tests fast.

pub mod files;
pub mod goto;
pub mod log;
pub mod quick_open;
pub mod search_model;
pub mod settings;
pub mod terminal;
pub mod update;
pub mod vscode_ext;
pub mod exthost;
pub mod save_hooks;
pub mod recent;
pub mod git_ops;
