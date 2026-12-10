//! TextMate tokenizer.

use crate::Grammar;

/// Tokenizer for TextMate grammars.
pub struct Tokenizer {
    /// The current grammar being used.
    grammar: Option<Grammar>,
    /// Current position in the content.
    position: usize,
}

impl Tokenizer {
    /// Create a new tokenizer.
    pub fn new() -> Self {
        Self {
            grammar: None,
            position: 0,
        }
    }

    /// Tokenize content and return a list of token strings.
    pub fn tokenize(&self, content: &str) -> Vec<String> {
        let mut tokens = Vec::new();
        
        // Simple tokenization: split by whitespace and common delimiters
        for word in content.split_whitespace() {
            if !word.is_empty() {
                tokens.push(word.to_string());
            }
        }
        
        tokens
    }

    /// Tokenize with a specific grammar.
    pub fn tokenize_with_grammar(&self, grammar: &Grammar, content: &str) -> Vec<String> {
        let mut tokens = Vec::new();
        
        // Apply pattern matching from grammar
        for pattern in &grammar.patterns {
            // Simplified: just return the content split
            for token in content.split_whitespace() {
                if !token.is_empty() {
                    tokens.push(token.to_string());
                }
            }
        }
        
        tokens
    }

    /// Set the grammar to use for tokenization.
    pub fn set_grammar(&mut self, grammar: Grammar) {
        self.grammar = Some(grammar);
    }

    /// Get the current grammar.
    pub fn grammar(&self) -> Option<&Grammar> {
        self.grammar.as_ref()
    }

    /// Reset the tokenizer position.
    pub fn reset(&mut self) {
        self.position = 0;
    }
}

impl Default for Tokenizer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tokenize_simple() {
        let tokenizer = Tokenizer::new();
        let tokens = tokenizer.tokenize("fn main() { }");
        assert!(!tokens.is_empty());
    }

    #[test]
    fn test_tokenize_empty() {
        let tokenizer = Tokenizer::new();
        let tokens = tokenizer.tokenize("");
        assert!(tokens.is_empty());
    }
}
