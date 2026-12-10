//! TextMate grammar definitions.

use onig::Regex;

/// Grammar identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GrammarId(pub String);

impl GrammarId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

impl std::fmt::Display for GrammarId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A pattern within a TextMate grammar.
#[derive(Debug, Clone)]
pub struct Pattern {
    /// The regex pattern string.
    pub match_regex: String,
    /// The scope name for matched content.
    pub scope: String,
}

impl Pattern {
    /// Create a new pattern.
    pub fn new(match_regex: impl Into<String>, scope: impl Into<String>) -> Self {
        Self {
            match_regex: match_regex.into(),
            scope: scope.into(),
        }
    }
}

/// A TextMate grammar for syntax highlighting.
#[derive(Debug, Clone)]
pub struct Grammar {
    /// Unique identifier for this grammar.
    pub id: GrammarId,
    /// The scope name (e.g., "source.rs").
    pub scope_name: String,
    /// First-line comment regex pattern string.
    pub first_line_match: Option<String>,
    /// Patterns for tokenization.
    pub patterns: Vec<Pattern>,
}

impl Grammar {
    /// Parse a grammar from a JSON or YAML string.
    pub fn parse(content: &str) -> Result<Self, GrammarError> {
        let value: serde_json::Value = serde_json::from_str(content)
            .map_err(GrammarError::Parse)?;
        Self::from_json(value)
    }

    /// Create a grammar from a JSON value.
    pub fn from_json(value: serde_json::Value) -> Result<Self, GrammarError> {
        let id = value.get("repository")
            .and_then(|r| r.get("id"))
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string();
        
        let scope_name = value.get("scopeName")
            .and_then(|v| v.as_str())
            .unwrap_or("source.unknown")
            .to_string();

        Ok(Self {
            id: GrammarId::new(id),
            scope_name,
            first_line_match: None,
            patterns: Vec::new(),
        })
    }

    /// Add a pattern to this grammar.
    pub fn add_pattern(&mut self, pattern: Pattern) {
        self.patterns.push(pattern);
    }
}

/// Error type for grammar parsing.
#[derive(Debug, thiserror::Error)]
pub enum GrammarError {
    #[error("Failed to parse grammar JSON: {0}")]
    Parse(#[from] serde_json::Error),
    #[error("Invalid regex pattern: {0}")]
    Regex(String),
}

impl Default for Grammar {
    fn default() -> Self {
        Self {
            id: GrammarId::new("default"),
            scope_name: "source.unknown".to_string(),
            first_line_match: None,
            patterns: Vec::new(),
        }
    }
}
