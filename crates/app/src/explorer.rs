//! explorer module - file browsing and navigation.

use dng_config::file_tree::{FileTree, FileTreeEntry};
use std::path::PathBuf;

/// File explorer view model.
pub struct Explorer {
    /// Root directory for the explorer.
    root: PathBuf,
    /// File tree model.
    tree: FileTree,
    /// Expanded folders.
    expanded: Vec<PathBuf>,
    /// Selected file.
    selected: Option<PathBuf>,
}

impl Explorer {
    /// Create a new explorer.
    pub fn new(root: PathBuf) -> Self {
        Self {
            tree: FileTree::new(root.to_string_lossy().to_string(), false),
            expanded: Vec::new(),
            selected: None,
            root,
        }
    }

    /// Get the root path.
    pub fn root(&self) -> &PathBuf {
        &self.root
    }

    /// Refresh the file tree.
    pub fn refresh(&mut self) {
        self.expanded.clear();
        self.selected = None;
    }

    /// Toggle folder expansion.
    pub fn toggle_expand(&mut self, path: PathBuf) {
        if self.expanded.contains(&path) {
            self.expanded.retain(|p| p != &path);
        } else {
            self.expanded.push(path);
        }
    }

    /// Check if folder is expanded.
    pub fn is_expanded(&self, path: &PathBuf) -> bool {
        self.expanded.contains(path)
    }

    /// Set selected file.
    pub fn select(&mut self, path: PathBuf) {
        self.selected = Some(path);
    }

    /// Get selected file.
    pub fn selected(&self) -> Option<&PathBuf> {
        self.selected.as_ref()
    }

    /// Expand all folders.
    pub fn expand_all(&mut self) {
        self.expanded.push(self.root.clone());
    }
}
