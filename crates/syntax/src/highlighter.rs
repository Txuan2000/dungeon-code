//! Syntax highlighter using Tree-sitter language detection.

use crate::buffer::{Offset, RopeBuffer};

/// Language identifier for syntax highlighting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LanguageId {
    /// Plain text, no highlighting
    Plain,
    /// Rust programming language
    Rust,
    /// TypeScript/JavaScript
    TypeScript,
    /// JSON
    Json,
    /// Markdown
    Markdown,
    /// Unknown/custom language
    Custom(&'static str),
}

impl Default for LanguageId {
    fn default() -> Self {
        Self::Plain
    }
}

impl std::fmt::Display for LanguageId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LanguageId::Plain => write!(f, "plaintext"),
            LanguageId::Rust => write!(f, "rust"),
            LanguageId::TypeScript => write!(f, "typescript"),
            LanguageId::Json => write!(f, "json"),
            LanguageId::Markdown => write!(f, "markdown"),
            LanguageId::Custom(s) => write!(f, "{}", s),
        }
    }
}

/// A syntax highlight node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighlightNode {
    /// Byte offset start of the node.
    pub start: Offset,
    /// Byte offset end of the node.
    pub end: Offset,
    /// The language ID for highlighting.
    pub language: LanguageId,
}

/// Syntax highlighter that extracts language from file context.
pub struct Highlighter {
    /// Current language being highlighted.
    language: LanguageId,
    /// Whether to enable incremental parsing.
    incremental: bool,
}

impl Highlighter {
    /// Create a new syntax highlighter for the given language.
    pub fn new(language: LanguageId) -> Self {
        Self {
            language,
            incremental: true,
        }
    }

    /// Detect language from file extension.
    pub fn from_extension(ext: &str) -> LanguageId {
        match ext {
            "rs" => LanguageId::Rust,
            "ts" | "tsx" | "js" | "jsx" => LanguageId::TypeScript,
            "json" => LanguageId::Json,
            "md" => LanguageId::Markdown,
            _ => LanguageId::Plain,
        }
    }

    /// Set the language to highlight.
    pub fn set_language(&mut self, lang: LanguageId) {
        self.language = lang;
    }

    /// Get the current language.
    pub fn language(&self) -> LanguageId {
        self.language
    }

    /// Highlight a buffer and return the highlight nodes.
    pub fn highlight(&self, buffer: &RopeBuffer) -> Vec<HighlightNode> {
        let content = buffer.to_string();
        self.highlight_content(&content)
    }

    /// Highlight content string and return nodes.
    pub fn highlight_content(&self, content: &str) -> Vec<HighlightNode> {
        // Simple syntax highlighting - return full content as single node
        // Real implementation would use tree-sitter parsed
        vec![HighlightNode {
            start: Offset::start(),
            end: Offset(content.len()),
            language: self.language,
        }]
    }

    /// Enable or disable incremental parsing.
    pub fn set_incremental(&mut self, incremental: bool) {
        self.incremental = incremental;
    }
}

impl Default for Highlighter {
    fn default() -> Self {
        Self::new(LanguageId::Plain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_highlighter_new() {
        let hl = Highlighter::new(LanguageId::Rust);
        assert_eq!(hl.language(), LanguageId::Rust);
    }

    #[test]
    fn test_language_from_extension() {
        assert_eq!(Highlighter::from_extension("rs"), LanguageId::Rust);
        assert_eq!(Highlighter::from_extension("ts"), LanguageId::TypeScript);
        assert_eq!(Highlighter::from_extension("json"), LanguageId::Json);
        assert_eq!(Highlighter::from_extension("md"), LanguageId::Markdown);
        assert_eq!(Highlighter::from_extension("unknown"), LanguageId::Plain);
    }

    #[test]
    fn test_highlight_content() {
        let hl = Highlighter::new(LanguageId::Rust);
        let nodes = hl.highlight_content("hello world");
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].start, Offset(0));
        assert_eq!(nodes[0].end, Offset(11));
    }
}
