//! status_bar module - bottom status bar with file info, encoding, cursor position.

use egui::Ui;

/// Status bar information.
pub struct StatusBar {
    /// Current file encoding.
    pub encoding: String,
    /// Current line number.
    pub line: usize,
    /// Current column number.
    pub column: usize,
    /// Current mode (insert, normal, etc.).
    pub mode: String,
    /// File type / language.
    pub language: String,
    /// Whether file is read-only.
    pub read_only: bool,
}

impl Default for StatusBar {
    fn default() -> Self {
        Self {
            encoding: "UTF-8".to_string(),
            line: 1,
            column: 1,
            mode: "Insert".to_string(),
            language: "Plain Text".to_string(),
            read_only: false,
        }
    }
}

impl StatusBar {
    /// Create a new status bar.
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the status bar.
    pub fn ui(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.label(&self.mode);
        ui.separator();
        ui.label(&self.language);
        ui.separator();
        ui.label(&self.encoding);
        ui.separator();
        ui.label(format!("Ln {}, Col {}", self.line, self.column));
        if self.read_only {
            ui.separator();
            ui.label("Read-only");
        }
    }
}