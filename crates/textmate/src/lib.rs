//! TextMate grammars and tokenization on Oniguruma, token colors.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod grammar;
pub mod tokenizer;

pub struct TextMate {}

impl TextMate {
    pub fn new() -> Self {
        Self {}
    }
}