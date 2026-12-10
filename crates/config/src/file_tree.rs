//! File tree module for browsing file system.

use crate::error::Result;
use crate::watch::WatchHandle;
use ignore::WalkBuilder;
use std::path::Path;
use tokio::fs;

/// Entry in a file tree.
#[derive(Debug, Clone)]
pub enum FileTreeEntry {
    /// File entry.
    File {
        /// Path relative to root.
        path: String,
        /// Whether it's hidden.
        hidden: bool,
    },
    /// Directory entry.
    Dir {
        /// Path relative to root.
        path: String,
        /// Whether it's hidden.
        hidden: bool,
        /// Whether it has children.
        has_children: bool,
    },
}

/// Recursively scan a directory and build a file tree, respecting .gitignore.
pub async fn scan_dir(root: &Path, hidden: bool) -> Result<Vec<FileTreeEntry>> {
    let mut entries = Vec::new();

    if !root.exists() {
        return Ok(entries);
    }

    let walker = WalkBuilder::new(root)
        .hidden(!hidden)
        .ignore(true)
        .parents(true)
        .build();

    for result in walker {
        let entry = result.map_err(|e| crate::ConfigError::Io(std::io::Error::new(std::io::ErrorKind::Other, e.to_string())))?;
        let path = entry.path();
        if path == root {
            continue;
        }

        let file_name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let is_hidden = file_name.starts_with('.');

        // Skip .git directory
        if file_name == ".git" || file_name == "target" || file_name == ".dng" || file_name == ".fastembed_cache" || file_name == "node_modules" {
            continue;
        }

        if path.is_dir() {
            // Check if directory has children by doing a quick read
            let has_children = path.read_dir()
                .map(|mut rd| rd.next().is_some())
                .unwrap_or(false);

            entries.push(FileTreeEntry::Dir {
                path: make_relative_path(path, root),
                hidden: is_hidden,
                has_children,
            });
        } else {
            entries.push(FileTreeEntry::File {
                path: make_relative_path(path, root),
                hidden: is_hidden,
            });
        }
    }

    // Sort entries by path
    entries.sort_by(|a, b| a.path().cmp(&b.path()));

    Ok(entries)
}

fn file_name_start_with_dot(file_name: &str) -> bool {
    file_name.starts_with('.')
}

fn make_relative_path(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

trait EntryPath {
    fn path(&self) -> &str;
}

impl EntryPath for FileTreeEntry {
    fn path(&self) -> &str {
        match self {
            FileTreeEntry::File { path, .. } => path,
            FileTreeEntry::Dir { path, .. } => path,
        }
    }
}

#[derive(Debug, Default)]
pub struct FileTree {
    /// Root path of the file tree.
    pub root: String,
    /// Whether to show hidden files.
    pub show_hidden: bool,
    /// Cached entries.
    pub entries: Vec<FileTreeEntry>,
}

impl FileTree {
    /// Create a new file tree with the given root path.
    pub fn new(root: String, show_hidden: bool) -> Self {
        Self {
            root,
            show_hidden,
            entries: Vec::new(),
        }
    }

    /// Load and scan the file tree asynchronously.
    pub async fn load(&mut self, root: &Path) -> Result<()> {
        self.entries = scan_dir(root, self.show_hidden).await?;
        Ok(())
    }

    /// Get the root path.
    pub fn root(&self) -> &str {
        &self.root
    }

    /// Get the entries.
    pub fn entries(&self) -> &[FileTreeEntry] {
        &self.entries
    }

    /// Toggle showing hidden files.
    pub fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
    }
}

/// Watch a directory for changes and update the file tree.
pub async fn watch_dir(root: &Path, handle: &WatchHandle, show_hidden: bool) -> Result<FileTree> {
    let mut tree = FileTree::new(root.to_string_lossy().to_string(), show_hidden);
    tree.load(root).await?;

    // Set up polling or event-based updates would go here
    // For now, just return the initial tree

    Ok(tree)
}