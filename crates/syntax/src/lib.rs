//! Syntax highlighting, Tree-sitter integration, rope-based text buffers.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod highlighter;
pub mod buffer;

pub use highlighter::{HighlightSpan, Highlighter, LanguageId, TokenType};
pub use buffer::{Offset, Position, RopeBuffer};

/// Syntax module for language detection and Tree-sitter integration.
pub struct Syntax {
    /// The current language being parsed.
    language: Option<LanguageId>,
}

impl Syntax {
    /// Create a new Syntax instance.
    pub fn new() -> Self {
        Self { language: None }
    }

    /// Detect language from file path.
    pub fn detect_language(path: &str) -> LanguageId {
        let ext = std::path::Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        Highlighter::from_extension(ext)
    }

    /// Set the language to use for parsing.
    pub fn set_language(&mut self, lang: LanguageId) {
        self.language = Some(lang);
    }

    /// Get the current language (defaults to Plain).
    pub fn language(&self) -> LanguageId {
        self.language.unwrap_or(LanguageId::Plain)
    }
}

impl Default for Syntax {
    fn default() -> Self {
        Self::new()
    }
}