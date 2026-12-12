//! Rope-based text buffer with undo/redo support.
//!
//! Provides an efficient, Unicode-correct text buffer with line/column/byte-offset
//! position conversions and a persistent undo/redo history.
//!
//! Note: Currently backed by String for simplicity; migrate to ropey when its API stabilizes.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use unicode_segmentation::UnicodeSegmentation;

/// A position in the buffer expressed as (line, column) where both are 0-based.
/// Column is measured in Unicode grapheme clusters (visual characters).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Position {
    /// 0-based line index.
    pub line: usize,
    /// 0-based column index in grapheme clusters on that line.
    pub column: usize,
}

impl Position {
    /// Create a new position at the start of the buffer.
    pub fn start() -> Self {
        Position { line: 0, column: 0 }
    }

    /// Check if this position is at the start of a line (column 0).
    pub fn is_start_of_line(self) -> bool {
        self.column == 0
    }
}

impl Default for Position {
    fn default() -> Self {
        Self::start()
    }
}

/// A byte offset in the buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Offset(pub usize);

impl Offset {
    /// Create an offset of 0 (start of buffer).
    pub fn start() -> Self {
        Offset(0)
    }
}

/// A single edit operation that can be undone or redone.
#[derive(Debug, Clone)]
pub struct Edit {
    /// The byte offset where the edit occurred.
    pub offset: Offset,
    /// The text that was removed (empty for pure insertions).
    pub deleted: String,
    /// The text that was inserted (empty for pure deletions).
    pub inserted: String,
}

/// Result of an edit operation containing the new position.
#[derive(Debug, Clone)]
pub struct EditResult {
    /// The new cursor position after the edit.
    pub position: Position,
    /// The new byte offset after the edit.
    pub offset: Offset,
}

/// A text buffer with undo/redo support.
#[derive(Clone)]
pub struct RopeBuffer {
    /// The underlying text storage.
    text: String,
    /// Undo stack (most recent edit at the back).
    undo_stack: VecDeque<Edit>,
    /// Redo stack (most recent undone edit at the back).
    redo_stack: VecDeque<Edit>,
    /// Maximum number of edits to keep in history.
    max_history: usize,
}

impl RopeBuffer {
    /// Create a new empty buffer.
    pub fn new() -> Self {
        Self {
            text: String::new(),
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            max_history: 1000,
        }
    }

    /// Create a new buffer with initial content.
    pub fn with_content(content: &str) -> Self {
        Self {
            text: content.to_string(),
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            max_history: 1000,
        }
    }

    /// Get the total number of lines in the buffer.
    pub fn line_count(&self) -> usize {
        if self.text.is_empty() {
            return 0;
        }
        self.text.lines().count()
    }

    /// Get the total number of bytes in the buffer.
    pub fn len(&self) -> usize {
        self.text.len()
    }

    /// Check if the buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Get the entire buffer content as a String.
    pub fn to_string(&self) -> String {
        self.text.clone()
    }

    /// Get a slice of the buffer between two byte offsets.
    pub fn slice(&self, start: Offset, end: Offset) -> String {
        let start = start.0.min(self.text.len());
        let end = end.0.min(self.text.len());
        if start >= end {
            return String::new();
        }
        self.text[start..end].to_string()
    }

    /// Convert a byte offset to a Position (line, column).
    pub fn offset_to_position(&self, offset: Offset) -> Position {
        let byte_offset = offset.0.min(self.text.len());
        let (line, column) = byte_offset_to_position(&self.text, byte_offset);
        Position { line, column }
    }

    /// Convert a Position (line, column) to a byte offset.
    pub fn position_to_offset(&self, pos: Position) -> Offset {
        let line = pos.line.min(self.line_count().saturating_sub(1));
        let line_start = line_start_byte(&self.text, line);
        let line_str = self.line_text(line).unwrap_or_default();
        let byte_col = line_str
            .grapheme_indices(true)
            .nth(pos.column)
            .map(|(i, _)| i)
            .unwrap_or_else(|| line_str.len());
        Offset(line_start + byte_col.min(line_str.len()))
    }

    /// Get the text of a specific line.
    pub fn line_text(&self, line: usize) -> Option<String> {
        if line < self.line_count() {
            self.text.lines().nth(line).map(|s| s.to_string())
        } else {
            None
        }
    }

    /// Insert text at the given byte offset.
    pub fn insert(&mut self, offset: Offset, text: &str) -> EditResult {
        let byte_offset = offset.0.min(self.text.len());
        self.text.insert_str(byte_offset, text);

        let edit = Edit {
            offset,
            deleted: String::new(),
            inserted: text.to_string(),
        };
        self.push_undo(edit);

        let pos = self.offset_to_position(Offset(byte_offset + text.len()));
        EditResult {
            position: pos,
            offset: Offset(byte_offset + text.len()),
        }
    }

    /// Delete text between two byte offsets.
    pub fn delete(&mut self, start: Offset, end: Offset) -> EditResult {
        let start_byte = start.0.min(self.text.len());
        let end_byte = end.0.min(self.text.len());
        if start_byte >= end_byte {
            return EditResult {
                position: self.offset_to_position(start),
                offset: start,
            };
        }

        let deleted = self.slice(start, Offset(end_byte));
        self.text.drain(start_byte..end_byte);

        let edit = Edit {
            offset: start,
            deleted,
            inserted: String::new(),
        };
        self.push_undo(edit);

        let pos = self.offset_to_position(start);
        EditResult {
            position: pos,
            offset: start,
        }
    }

    /// Replace text between two byte offsets with new text.
    pub fn replace(&mut self, start: Offset, end: Offset, text: &str) -> EditResult {
        let start_byte = start.0.min(self.text.len());
        let end_byte = end.0.min(self.text.len());
        if start_byte >= end_byte {
            return self.insert(start, text);
        }

        let deleted = self.slice(start, Offset(end_byte));
        self.text.drain(start_byte..end_byte);
        self.text.insert_str(start_byte, text);

        let edit = Edit {
            offset: start,
            deleted,
            inserted: text.to_string(),
        };
        self.push_undo(edit);

        let pos = self.offset_to_position(Offset(start_byte + text.len()));
        EditResult {
            position: pos,
            offset: Offset(start_byte + text.len()),
        }
    }

    /// Undo the last edit.
    pub fn undo(&mut self) -> Option<EditResult> {
        let edit = self.undo_stack.pop_back()?;
        match edit.deleted.is_empty() {
            // Last edit was an insertion -> undo by deleting the inserted text
            true => {
                let start = edit.offset;
                let end = Offset(start.0 + edit.inserted.len());
                self.delete(start, end);
                self.redo_stack.push_back(edit);
                Some(EditResult {
                    position: self.offset_to_position(start),
                    offset: start,
                })
            }
            // Last edit was a deletion -> undo by re-inserting the deleted text
            false => {
                let result = self.insert(edit.offset, &edit.deleted);
                self.redo_stack.push_back(edit);
                Some(result)
            }
        }
    }

    /// Redo the last undone edit.
    pub fn redo(&mut self) -> Option<EditResult> {
        let edit = self.redo_stack.pop_back()?;
        match edit.inserted.is_empty() {
            // Last undone edit was a deletion -> redo by deleting again
            true => {
                let start = edit.offset;
                let end = Offset(start.0 + edit.deleted.len());
                self.delete(start, end);
                self.undo_stack.push_back(edit);
                Some(EditResult {
                    position: self.offset_to_position(start),
                    offset: start,
                })
            }
            // Last undone edit was an insertion -> redo by inserting again
            false => {
                let result = self.insert(edit.offset, &edit.inserted);
                self.undo_stack.push_back(edit);
                Some(result)
            }
        }
    }

    /// Check if there is an edit to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Check if there is an edit to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Clear the undo/redo history.
    pub fn clear_history(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    /// Set the maximum number of edits to keep in history.
    pub fn set_max_history(&mut self, max: usize) {
        self.max_history = max;
        while self.undo_stack.len() > self.max_history {
            self.undo_stack.pop_front();
        }
    }

    fn push_undo(&mut self, edit: Edit) {
        // Clear redo stack on new edit
        self.redo_stack.clear();

        if self.undo_stack.len() >= self.max_history {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(edit);
    }
}

impl Default for RopeBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for RopeBuffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RopeBuffer")
            .field("len", &self.len())
            .field("line_count", &self.line_count())
            .field("can_undo", &self.can_undo())
            .field("can_redo", &self.can_redo())
            .finish()
    }
}

/// Convert a byte offset to (line, column) position.
fn byte_offset_to_position(text: &str, byte_offset: usize) -> (usize, usize) {
    let mut line = 0;
    let mut column = 0;
    let mut current_byte = 0;

    for line_str in text.lines() {
        let line_len = line_str.len();
        if current_byte + line_len >= byte_offset {
            let remaining = byte_offset - current_byte;
            column = line_str[..remaining.min(line_len)].graphemes(true).count();
            return (line, column);
        }
        current_byte += line_len + 1; // +1 for newline
        line += 1;
    }

    // Offset is past the end of the last line (e.g., at the final newline)
    let last_line = text.lines().last().unwrap_or("");
    (line, last_line.graphemes(true).count())
}

/// Get the byte offset of the start of a given line.
fn line_start_byte(text: &str, line: usize) -> usize {
    let mut current_line = 0;
    let mut current_byte = 0;

    for line_str in text.lines() {
        if current_line == line {
            return current_byte;
        }
        current_byte += line_str.len() + 1; // +1 for newline
        current_line += 1;
    }

    current_byte
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_insert_and_to_string() {
        let mut buf = RopeBuffer::new();
        let result = buf.insert(Offset::start(), "hello world");
        assert_eq!(result.position, Position { line: 0, column: 11 });
        assert_eq!(buf.to_string(), "hello world");
    }

    #[test]
    fn buffer_delete() {
        let mut buf = RopeBuffer::with_content("hello world");
        let result = buf.delete(Offset(6), Offset(11));
        assert_eq!(buf.to_string(), "hello ");
        assert_eq!(result.position, Position { line: 0, column: 6 });
    }

    #[test]
    fn buffer_replace() {
        let mut buf = RopeBuffer::with_content("hello world");
        let result = buf.replace(Offset(6), Offset(11), "rust");
        assert_eq!(buf.to_string(), "hello rust");
        assert_eq!(result.position, Position { line: 0, column: 10 });
    }

    #[test]
    fn position_offset_roundtrip() {
        let content = "line one\nline two\nline three";
        let buf = RopeBuffer::with_content(content);
        for byte in 0..content.len() {
            let pos = buf.offset_to_position(Offset(byte));
            let offset = buf.position_to_offset(pos);
            assert_eq!(offset.0, byte, "roundtrip failed at byte {}", byte);
        }
    }

    #[test]
    fn undo_redo() {
        let mut buf = RopeBuffer::new();
        buf.insert(Offset::start(), "hello");
        buf.insert(Offset(5), " world");
        assert_eq!(buf.to_string(), "hello world");

        buf.undo();
        assert_eq!(buf.to_string(), "hello");

        buf.redo();
        assert_eq!(buf.to_string(), "hello world");
    }

    #[test]
    fn undo_clears_redo() {
        let mut buf = RopeBuffer::new();
        buf.insert(Offset::start(), "first");
        buf.insert(Offset(5), " second");
        buf.undo();
        assert!(buf.can_redo());
        buf.insert(Offset(5), " third");
        assert!(!buf.can_redo());
    }

    #[test]
    fn multi_line_position() {
        let buf = RopeBuffer::with_content("alpha\nbeta\ngamma");
        // byte 6 is at start of line 1 ("beta")
        let pos = buf.offset_to_position(Offset(6));
        assert_eq!(pos, Position { line: 1, column: 0 });
        // byte 8 is column 2 on line 1
        let pos = buf.offset_to_position(Offset(8));
        assert_eq!(pos, Position { line: 1, column: 2 });
    }
}
