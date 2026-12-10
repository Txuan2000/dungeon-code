//! Workbench module - main editor layout container.

/// Workbench is the main UI container for the editor.
/// It manages:
/// - Editor grid (split panes, tabs, groups)
/// - Activity bar (explorer, search, SCM, extensions)
/// - Panel area (terminal, output, problems, debug)
/// - Status bar with mode, encoding, line ending, LSP status

pub struct Workbench {
    /// Active editor group.
    active_group: Option<usize>,
    /// Number of split panes.
    splits: usize,
}

impl Workbench {
    /// Create a new workbench.
    pub fn new() -> Self {
        Self {
            active_group: Some(0),
            splits: 1,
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
}

impl Default for Workbench {
    fn default() -> Self {
        Self::new()
    }
}
