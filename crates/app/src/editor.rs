//! egui-based editor component with rope buffer, cursor/selection, and keyboard handling.

use dng_syntax::buffer::{Position, RopeBuffer};
use egui::{vec2, Color32, Id, Sense, TextEdit, Ui, Widget};
use unicode_segmentation::UnicodeSegmentation;

/// The main editor view displaying a text buffer with cursor and selection.
pub struct Editor {
    /// The underlying text buffer.
    pub buffer: RopeBuffer,
    /// Current cursor position.
    pub cursor: Position,
    /// Selection start position (None if no selection).
    pub selection_start: Option<Position>,
    /// Whether the editor has keyboard focus.
    pub has_focus: bool,
    /// Whether to show line numbers in the gutter.
    pub show_line_numbers: bool,
    /// Whether to soft-wrap long lines.
    pub soft_wrap: bool,
    /// Tab size in spaces.
    pub tab_size: usize,
    /// Unique id for egui widget focus tracking.
    widget_id: Id,
}

impl Editor {
    /// Create a new empty editor.
    pub fn new() -> Self {
        Self::with_id(Id::new("editor"))
    }

    /// Create a new editor with a specific egui widget id.
    pub fn with_id(id: Id) -> Self {
        Self {
            buffer: RopeBuffer::new(),
            cursor: Position::start(),
            selection_start: None,
            has_focus: false,
            show_line_numbers: false,
            soft_wrap: true,
            tab_size: 4,
            widget_id: id,
        }
    }

    /// Create a new editor with initial content.
    pub fn with_content(content: &str) -> Self {
        let mut editor = Self::new();
        editor.buffer = RopeBuffer::with_content(content);
        editor
    }

    /// Set the buffer content and reset cursor to start.
    pub fn set_content(&mut self, content: &str) {
        self.buffer = RopeBuffer::with_content(content);
        self.cursor = Position::start();
        self.selection_start = None;
    }

    /// Get the buffer content as a string.
    pub fn content(&self) -> String {
        self.buffer.to_string()
    }

    /// Get the current cursor position.
    pub fn cursor(&self) -> Position {
        self.cursor
    }

    /// Set the cursor position, clamped to the buffer bounds.
    pub fn set_cursor(&mut self, pos: Position) {
        self.cursor = self.clamp_position(pos);
    }

    /// Get the current cursor position (public alias).
    pub fn position(&self) -> Position {
        self.cursor
    }

    /// Get the selection start position if a selection is active.
    pub fn selection_start(&self) -> Option<Position> {
        self.selection_start
    }

    /// Set the selection start position.
    pub fn set_selection_start(&mut self, pos: Option<Position>) {
        self.selection_start = pos.map(|p| self.clamp_position(p));
    }

    /// Get the current selection range if active.
    pub fn selection_range(&self) -> Option<(Position, Position)> {
        self.selection_start.map(|start| (start, self.cursor))
    }

    /// Set whether the editor has focus.
    pub fn set_focus(&mut self, focus: bool) {
        self.has_focus = focus;
    }

    /// Whether the editor has focus.
    pub fn has_focus(&self) -> bool {
        self.has_focus
    }

    /// Toggle line numbers visibility.
    pub fn set_show_line_numbers(&mut self, show: bool) {
        self.show_line_numbers = show;
    }

    /// Whether line numbers are shown.
    pub fn show_line_numbers(&self) -> bool {
        self.show_line_numbers
    }

    /// Set soft wrap mode.
    pub fn set_soft_wrap(&mut self, wrap: bool) {
        self.soft_wrap = wrap;
    }

    /// Whether soft wrap is enabled.
    pub fn soft_wrap(&self) -> bool {
        self.soft_wrap
    }

    /// Set tab size.
    pub fn set_tab_size(&mut self, size: usize) {
        self.tab_size = size.max(1);
    }

    /// Get tab size.
    pub fn tab_size(&self) -> usize {
        self.tab_size
    }

    /// Insert a character at the cursor position.
    pub fn insert_char(&mut self, ch: char) {
        let offset = self.buffer.position_to_offset(self.cursor);
        let result = self.buffer.insert(offset, &ch.to_string());
        self.cursor = result.position;
        self.selection_start = None; // clear selection on typed input
    }

    /// Insert a string at the cursor position.
    pub fn insert_str(&mut self, text: &str) {
        let offset = self.buffer.position_to_offset(self.cursor);
        let result = self.buffer.insert(offset, text);
        self.cursor = result.position;
        self.selection_start = None;
    }

    /// Insert a newline at the cursor position.
    pub fn insert_newline(&mut self) {
        let offset = self.buffer.position_to_offset(self.cursor);
        let result = self.buffer.insert(offset, "\n");
        self.cursor = result.position;
        self.selection_start = None;
    }

    /// Delete the character before the cursor (backspace).
    pub fn backspace(&mut self) -> bool {
        if let Some((start, end)) = self.selection_range() {
            let start_off = self.buffer.position_to_offset(start);
            let end_off = self.buffer.position_to_offset(end);
            self.buffer.delete(start_off, end_off);
            self.cursor = start;
            self.selection_start = None;
            return true;
        }

        if self.cursor.line == 0 && self.cursor.column == 0 {
            return false;
        }

        let prev = self.move_cursor_left();
        if prev {
            let offset = self.buffer.position_to_offset(self.cursor);
            let end_off = self.buffer.position_to_offset(Position {
                line: self.cursor.line,
                column: self.cursor.column + 1,
            });
            self.buffer.delete(offset, end_off);
        }
        prev
    }

    /// Delete the character after the cursor (delete key).
    pub fn delete(&mut self) -> bool {
        if let Some((start, end)) = self.selection_range() {
            let start_off = self.buffer.position_to_offset(start);
            let end_off = self.buffer.position_to_offset(end);
            self.buffer.delete(start_off, end_off);
            self.cursor = start;
            self.selection_start = None;
            return true;
        }

        let line_count = self.buffer.line_count();
        if self.cursor.line >= line_count.saturating_sub(1) {
            if let Some(text) = self.buffer.line_text(self.cursor.line) {
                if self.cursor.column >= text.graphemes(true).count() {
                    return false;
                }
            } else {
                return false;
            }
        }

        let offset = self.buffer.position_to_offset(self.cursor);
        let next = self.move_cursor_right();
        if next {
            let end_off = self.buffer.position_to_offset(self.cursor);
            self.buffer.delete(offset, end_off);
            self.cursor = self.buffer.offset_to_position(offset);
        }
        next
    }

    /// Move cursor left by one grapheme cluster.
    pub fn move_cursor_left(&mut self) -> bool {
        if self.cursor.line == 0 && self.cursor.column == 0 {
            return false;
        }
        if self.cursor.column > 0 {
            self.cursor.column -= 1;
        } else {
            self.cursor.line -= 1;
            let line_text = self.buffer.line_text(self.cursor.line).unwrap_or_default();
            self.cursor.column = line_text.graphemes(true).count();
        }
        true
    }

    /// Move cursor right by one grapheme cluster.
    pub fn move_cursor_right(&mut self) -> bool {
        let line_count = self.buffer.line_count();
        if self.cursor.line >= line_count {
            return false;
        }
        let line_text = self.buffer.line_text(self.cursor.line).unwrap_or_default();
        let grapheme_count = line_text.graphemes(true).count();
        if self.cursor.column < grapheme_count {
            self.cursor.column += 1;
        } else if self.cursor.line + 1 < line_count {
            self.cursor.line += 1;
            self.cursor.column = 0;
        } else {
            return false;
        }
        // Preserve selection_start if a selection is in progress
        true
    }

    /// Move cursor up by one line.
    pub fn move_cursor_up(&mut self) -> bool {
        if self.cursor.line == 0 {
            return false;
        }
        self.cursor.line -= 1;
        let line_text = self.buffer.line_text(self.cursor.line).unwrap_or_default();
        let grapheme_count = line_text.graphemes(true).count();
        self.cursor.column = self.cursor.column.min(grapheme_count);
        true
    }

    /// Move cursor down by one line.
    pub fn move_cursor_down(&mut self) -> bool {
        let line_count = self.buffer.line_count();
        if self.cursor.line + 1 >= line_count {
            return false;
        }
        self.cursor.line += 1;
        let line_text = self.buffer.line_text(self.cursor.line).unwrap_or_default();
        let grapheme_count = line_text.graphemes(true).count();
        self.cursor.column = self.cursor.column.min(grapheme_count);
        true
    }

    /// Move cursor to the start of the current line.
    pub fn move_cursor_line_start(&mut self) {
        self.cursor.column = 0;
    }

    /// Move cursor to the end of the current line.
    pub fn move_cursor_line_end(&mut self) {
        if let Some(text) = self.buffer.line_text(self.cursor.line) {
            self.cursor.column = text.graphemes(true).count();
        }
    }

    /// Move cursor to the start of the buffer.
    pub fn move_cursor_buffer_start(&mut self) {
        self.cursor = Position::start();
    }

    /// Move cursor to the end of the buffer.
    pub fn move_cursor_buffer_end(&mut self) {
        let last_line = self.buffer.line_count().saturating_sub(1);
        self.cursor.line = last_line;
        if let Some(text) = self.buffer.line_text(last_line) {
            self.cursor.column = text.graphemes(true).count();
        }
    }

    /// Begin a selection from the current cursor position.
    pub fn begin_selection(&mut self) {
        self.selection_start = Some(self.cursor);
    }

    /// Extend the selection to the current cursor position.
    pub fn extend_selection_to_cursor(&mut self) {
        if self.selection_start.is_none() {
            self.selection_start = Some(self.cursor);
        }
    }

    /// Clear the current selection.
    pub fn clear_selection(&mut self) {
        self.selection_start = None;
    }

    /// Get the selected text, if any.
    pub fn selected_text(&self) -> Option<String> {
        let (start, end) = self.selection_range()?;
        let start_off = self.buffer.position_to_offset(start);
        let end_off = self.buffer.position_to_offset(end);
        Some(self.buffer.slice(start_off, end_off))
    }

    /// Replace the selected text with new text, or insert at cursor if no selection.
    pub fn replace_selection(&mut self, text: &str) {
        if let Some((start, end)) = self.selection_range() {
            let start_off = self.buffer.position_to_offset(start);
            let end_off = self.buffer.position_to_offset(end);
            self.buffer.replace(start_off, end_off, text);
            self.cursor = self.buffer.offset_to_position(start_off);
            self.selection_start = None;
        } else {
            self.insert_str(text);
        }
    }

    /// Clamp a position to valid buffer bounds.
    fn clamp_position(&self, pos: Position) -> Position {
        let line_count = self.buffer.line_count();
        let line = pos.line.min(line_count.saturating_sub(1));
        let line_text = self.buffer.line_text(line).unwrap_or_default();
        let grapheme_count = line_text.graphemes(true).count();
        let column = pos.column.min(grapheme_count);
        Position { line, column }
    }

    /// Render the editor UI using egui.
    pub fn ui(&mut self, ui: &mut Ui) -> egui::Response {
        // Request focus if the editor should have focus but doesn't yet
        if self.has_focus {
            ui.memory_mut(|mem| mem.request_focus(self.widget_id));
        }

        // Main text area - sync buffer content to egui TextEdit
        let mut content = self.buffer.to_string();
        let mut text_edit = TextEdit::multiline(&mut content)
            .id(self.widget_id)
            .desired_width(f32::INFINITY)
            .hint_text("Type here...");

        if self.soft_wrap {
            text_edit = text_edit.desired_rows(1).clip_text(false);
        } else {
            text_edit = text_edit.desired_rows(10);
        }

        let response = text_edit.show(ui);

        // If content changed externally (egui), sync back to buffer
        if content != self.buffer.to_string() {
            self.buffer = RopeBuffer::with_content(&content);
            // Keep cursor clamped
            self.cursor = self.clamp_position(self.cursor);
        }

        response.response
    }
}

impl Default for Editor {
    fn default() -> Self {
        Self::new()
    }
}

impl Widget for &mut Editor {
    fn ui(self, ui: &mut Ui) -> egui::Response {
        self.ui(ui)
    }
}

/// A grid of editors for split-pane support.
pub struct EditorGrid {
    editors: Vec<Editor>,
    active: usize,
}

impl EditorGrid {
    pub fn new() -> Self {
        Self {
            editors: vec![Editor::new()],
            active: 0,
        }
    }

    pub fn add_editor(&mut self, editor: Editor) {
        self.editors.push(editor);
    }

    pub fn active_editor_mut(&mut self) -> Option<&mut Editor> {
        self.editors.get_mut(self.active)
    }

    pub fn active_editor(&self) -> Option<&Editor> {
        self.editors.get(self.active)
    }

    pub fn set_active(&mut self, index: usize) {
        if index < self.editors.len() {
            self.active = index;
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) -> egui::Response {
        if let Some(editor) = self.active_editor_mut() {
            editor.ui(ui)
        } else {
            ui.label("No editor")
        }
    }
}

impl Default for EditorGrid {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_insert_and_content() {
        let mut editor = Editor::new();
        editor.insert_str("hello world");
        assert_eq!(editor.content(), "hello world");
        assert_eq!(editor.cursor(), Position { line: 0, column: 11 });
    }

    #[test]
    fn editor_cursor_clamp() {
        let mut editor = Editor::with_content("abc");
        let clamped = editor.clamp_position(Position { line: 100, column: 100 });
        assert_eq!(clamped.line, 0);
        assert_eq!(clamped.column, 3);
    }

    #[test]
    fn editor_selection() {
        let mut editor = Editor::with_content("hello world");
        editor.begin_selection();
        editor.move_cursor_right();
        editor.move_cursor_right();
        let sel = editor.selected_text();
        assert_eq!(sel, Some("he".to_string()));
    }

    #[test]
    fn editor_undo_redo() {
        let mut editor = Editor::new();
        editor.insert_str("hello");
        editor.insert_str(" world");
        assert_eq!(editor.content(), "hello world");

        editor.buffer.undo();
        assert_eq!(editor.content(), "hello");

        editor.buffer.redo();
        assert_eq!(editor.content(), "hello world");
    }

    #[test]
    fn editor_grid() {
        let mut grid = EditorGrid::new();
        grid.add_editor(Editor::with_content("second"));
        grid.set_active(1);
        assert_eq!(grid.active_editor().unwrap().content(), "second");
    }
}
