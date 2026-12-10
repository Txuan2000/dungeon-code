//! TextMate grammars and tokenization on Oniguruma, token colors.

pub mod grammar;
pub mod tokenizer;

use crate::grammar::Grammar;
use crate::tokenizer::Tokenizer;
use std::sync::{Arc, RwLock};

/// TextMate grammar registry for language syntax parsing.
pub struct TextMate {
    /// Loaded grammars indexed by language ID.
    grammars: Arc<RwLock<std::collections::HashMap<String, Grammar>>>,
    /// Default tokenizer for unknown languages.
    default_tokenizer: Tokenizer,
}

impl TextMate {
    /// Create a new TextMate instance.
    pub fn new() -> Self {
        Self {
            grammars: Arc::new(RwLock::new(std::collections::HashMap::new())),
            default_tokenizer: Tokenizer::new(),
        }
    }

    /// Register a grammar for a language.
    pub fn register_grammar(&mut self, lang: Grammar) {
        let name = lang.id.to_string();
        self.grammars.write().unwrap().insert(name, lang);
    }

    /// Get the grammar for a language.
    pub fn grammar(&self, lang: &str) -> Option<Grammar> {
        self.grammars.read().unwrap().get(lang).cloned()
    }

    /// Tokenize content with the given grammar.
    pub fn tokenize(&self, grammar_id: &str, content: &str) -> Vec<String> {
        let grammars = self.grammars.read().unwrap();
        if let Some(_g) = grammars.get(grammar_id) {
            // Return tokens using default tokenizer
            self.default_tokenizer.tokenize(content)
        } else {
            self.default_tokenizer.tokenize(content)
        }
    }
}

impl Default for TextMate {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_textmate_new() {
        let tm = TextMate::new();
        // Basic construction test
        assert!(tm.grammar("unknown").is_none());
    }
}