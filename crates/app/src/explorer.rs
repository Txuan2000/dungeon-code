//! explorer module - file browsing and navigation.

use std::path::PathBuf;

/// A single node in the file explorer tree.
#[derive(Debug, Clone)]
pub struct ExplorerNode {
    /// Full path of the file or directory.
    pub path: PathBuf,
    /// Whether this node is a directory.
    pub is_dir: bool,
    /// Whether the directory is expanded.
    pub expanded: bool,
    /// Child nodes (populated for directories).
    pub children: Vec<ExplorerNode>,
}

/// File explorer view model.
pub struct Explorer {
    /// Root directory for the explorer.
    root: PathBuf,
    /// Top-level tree nodes.
    nodes: Vec<ExplorerNode>,
    /// Selected file path.
    selected: Option<PathBuf>,
    /// Whether loading is in progress.
    loading: bool,
    /// Last load error, if any.
    error: Option<String>,
}

impl Explorer {
    /// Create a new explorer.
    pub fn new(root: PathBuf) -> Self {
        let mut this = Self {
            root: root.clone(),
            nodes: Vec::new(),
            selected: None,
            loading: false,
            error: None,
        };
        let _ = this.load();
        this
    }

    /// Get the root path.
    pub fn root(&self) -> &PathBuf {
        &self.root
    }

    /// Get the top-level tree nodes.
    pub fn nodes(&self) -> &[ExplorerNode] {
        &self.nodes
    }

    /// Whether loading is in progress.
    pub fn is_loading(&self) -> bool {
        self.loading
    }

    /// Get the last load error, if any.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Get selected file path.
    pub fn selected(&self) -> Option<&PathBuf> {
        self.selected.as_ref()
    }

    /// Load (or reload) the directory tree from disk.
    pub fn load(&mut self) {
        self.loading = true;
        self.error = None;
        match Self::scan_dir(&self.root) {
            Ok(nodes) => {
                self.nodes = nodes;
                self.loading = false;
            }
            Err(e) => {
                self.error = Some(e.to_string());
                self.loading = false;
            }
        }
    }

    /// Refresh the file tree.
    pub fn refresh(&mut self) {
        self.expanded_clear();
        self.selected = None;
        let _ = self.load();
    }

    /// Toggle folder expansion.
    pub fn toggle_expand(&mut self, path: &PathBuf) {
        if let Some(node) = self.find_node_mut(path) {
            node.expanded = !node.expanded;
        }
    }

    /// Check if folder is expanded.
    pub fn is_expanded(&self, path: &PathBuf) -> bool {
        self.nodes.iter().any(|n| Self::is_expanded_rec(n, path))
    }

    /// Set selected file.
    pub fn select(&mut self, path: PathBuf) {
        self.selected = Some(path);
    }

    /// Clear expanded state.
    fn expanded_clear(&mut self) {
        Self::clear_expanded_rec(&mut self.nodes);
    }

    /// Recursively scan a directory into tree nodes.
    fn scan_dir(dir: &PathBuf) -> std::io::Result<Vec<ExplorerNode>> {
        let mut entries: Vec<std::path::PathBuf> = std::fs::read_dir(dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        entries.sort();

        let mut nodes = Vec::new();
        for path in entries {
            let file_name = match path.file_name() {
                Some(n) => n.to_string_lossy().to_string(),
                None => continue,
            };
            // Skip common noise directories.
            if matches!(file_name.as_str(), ".git" | "target" | ".dng" | ".fastembed_cache" | "node_modules") {
                continue;
            }

            let metadata = match path.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };

            if metadata.is_dir() {
                nodes.push(ExplorerNode {
                    path,
                    is_dir: true,
                    expanded: false,
                    children: Vec::new(),
                });
            } else if metadata.is_file() {
                nodes.push(ExplorerNode {
                    path,
                    is_dir: false,
                    expanded: false,
                    children: Vec::new(),
                });
            }
        }
        Ok(nodes)
    }

    /// Find a mutable node by path.
    fn find_node_mut<'a>(&'a mut self, path: &'a PathBuf) -> Option<&'a mut ExplorerNode> {
        Self::find_node_mut_rec(&mut self.nodes, path)
    }

    fn find_node_mut_rec<'a>(nodes: &'a mut [ExplorerNode], path: &'a PathBuf) -> Option<&'a mut ExplorerNode> {
        for node in nodes.iter_mut() {
            if node.path == *path {
                return Some(node);
            }
            if let Some(found) = Self::find_node_mut_rec(&mut node.children, path) {
                return Some(found);
            }
        }
        None
    }

    fn is_expanded_rec(node: &ExplorerNode, path: &PathBuf) -> bool {
        if node.path == *path {
            return node.expanded;
        }
        node.children.iter().any(|c| Self::is_expanded_rec(c, path))
    }

    fn clear_expanded_rec(nodes: &mut [ExplorerNode]) {
        for node in nodes.iter_mut() {
            node.expanded = false;
            Self::clear_expanded_rec(&mut node.children);
        }
    }
}

impl Default for Explorer {
    fn default() -> Self {
        Self::new(std::env::current_dir().unwrap_or_default())
    }
}
