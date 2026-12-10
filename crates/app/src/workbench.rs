//! Workbench module - main editor layout container.
//! Manages editor grid, sidebar, panel, and status bar layout.

use std::path::PathBuf;

/// Editor tab representing an open file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorTab {
    /// File path.
    pub path: PathBuf,
    /// Whether the file has unsaved changes.
    pub modified: bool,
    /// Tab title (file name or custom).
    pub title: String,
}

/// Workbench is the main UI container for the editor.
/// It manages:
/// - Editor grid (split panes, tabs, groups)
/// - Activity bar (explorer, search, SCM, extensions)
/// - Panel area (terminal, output, problems, debug)
/// - Status bar with mode, encoding, line ending, LSP status
pub struct Workbench {
    /// Active editor group index.
    active_group: Option<usize>,
    /// Number of split panes.
    splits: usize,
    /// Open editor tabs.
    tabs: Vec<EditorTab>,
    /// Currently active tab index.
    active_tab: Option<usize>,
    /// Whether sidebar is visible.
    sidebar_visible: bool,
    /// Whether bottom panel is visible.
    panel_visible: bool,
}

impl Workbench {
    /// Create a new workbench.
    pub fn new() -> Self {
        Self {
            active_group: Some(0),
            splits: 1,
            tabs: Vec::new(),
            active_tab: None,
            sidebar_visible: true,
            panel_visible: false,
        }
    }

    /// Get the number of splits.
    pub fn splits(&self) -> usize {
        self.splits
    }

    /// Split the workbench horizontally.
    pub fn split_horizontal(&mut self) {
        self.splits += 1;
    }

    /// Split the workbench vertically.
    pub fn split_vertical(&mut self) {
        self.splits += 1;
    }

    /// Close the current split.
    pub fn close_split(&mut self) {
        if self.splits > 1 {
            self.splits -= 1;
        }
    }

    /// Activate a specific group.
    pub fn activate_group(&mut self, index: usize) {
        self.active_group = Some(index);
    }

    /// Open a file tab.
    pub fn open_tab(&mut self, path: PathBuf) {
        let title = path.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Untitled".to_string());

        // Check if tab already open
        if let Some(idx) = self.tabs.iter().position(|t| t.path == path) {
            self.active_tab = Some(idx);
            return;
        }

        self.tabs.push(EditorTab {
            path,
            modified: false,
            title,
        });
        self.active_tab = Some(self.tabs.len() - 1);
    }

    /// Close a tab by index.
    pub fn close_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            let current_active = self.active_tab;
            self.tabs.remove(index);
            if current_active == Some(index) {
                self.active_tab = if self.tabs.is_empty() {
                    None
                } else {
                    Some(index.min(self.tabs.len() - 1))
                };
            } else if let Some(active) = current_active {
                if active > index {
                    self.active_tab = Some(active - 1);
                }
            }
        }
    }

    /// Get the active tab.
    pub fn active_tab(&self) -> Option<&EditorTab> {
        self.active_tab.and_then(|i| self.tabs.get(i))
    }

    /// Get all tabs.
    pub fn tabs(&self) -> &[EditorTab] {
        &self.tabs
    }

    /// Set tab modified state.
    pub fn set_tab_modified(&mut self, index: usize, modified: bool) {
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.modified = modified;
        }
    }

    /// Toggle sidebar visibility.
    pub fn toggle_sidebar(&mut self) {
        self.sidebar_visible = !self.sidebar_visible;
    }

    /// Toggle panel visibility.
    pub fn toggle_panel(&mut self) {
        self.panel_visible = !self.panel_visible;
    }

    /// Is sidebar visible.
    pub fn sidebar_visible(&self) -> bool {
        self.sidebar_visible
    }

    /// Is panel visible.
    pub fn panel_visible(&self) -> bool {
        self.panel_visible
    }
}

impl Default for Workbench {
    fn default() -> Self {
        Self::new()
    }
}
