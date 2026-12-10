//! theme module - color definitions and theme management.

use egui::Color32;
use std::collections::HashMap;

/// A color definition for syntax highlighting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Color {
    /// Foreground color (text color).
    pub foreground: Option<Color32>,
    /// Background color.
    pub background: Option<Color32>,
    /// Text decoration (underline, strikethrough).
    pub decoration: Option<TextDecoration>,
}

impl Color {
    /// Create a new color with the given foreground.
    pub fn fg(foreground: Color32) -> Self {
        Self {
            foreground: Some(foreground),
            ..Default::default()
        }
    }

    /// Create a new color with the given foreground and background.
    pub fn fg_bg(foreground: Color32, background: Color32) -> Self {
        Self {
            foreground: Some(foreground),
            background: Some(background),
            decoration: None,
        }
    }
}

/// Text decoration options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextDecoration {
    /// Underline the text.
    Underline,
    /// Strikethrough the text.
    Strikethrough,
    /// Italicize the text.
    Italic,
}

/// A syntax theme defining colors for different token types.
#[derive(Debug, Clone)]
pub struct Theme {
    /// Theme name.
    pub name: String,
    /// Colors for different token types.
    pub colors: HashMap<TokenType, Color>,
    /// Editor background color.
    pub background: Color32,
    /// Editor foreground color.
    pub foreground: Color32,
}

/// Token types for syntax highlighting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenType {
    /// Comments.
    Comment,
    /// String literals.
    String,
    /// Keywords.
    Keyword,
    /// Function names.
    Function,
    /// Type names.
    Type,
    /// Variable names.
    Variable,
    /// Numbers.
    Number,
    /// Operators.
    Operator,
    /// Punctuation.
    Punctuation,
    /// Preprocessor directives.
    Preprocessor,
    /// Attribute/annotation.
    Attribute,
    /// Property name.
    Property,
    /// Class name.
    ClassName,
    /// Module name.
    ModuleName,
    /// Tag name.
    TagName,
}

impl Default for TokenType {
    fn default() -> Self {
        Self::Comment
    }
}

impl Theme {
    /// Create a new theme with the given name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            colors: HashMap::new(),
            background: Color32::from_rgb(30, 30, 30),
            foreground: Color32::from_rgb(200, 200, 200),
        }
    }

    /// Add or update a color for a token type.
    pub fn set_color(&mut self, token_type: TokenType, color: Color) {
        self.colors.insert(token_type, color);
    }

    /// Get the color for a token type.
    pub fn color(&self, token_type: TokenType) -> Color {
        self.colors.get(&token_type).copied().unwrap_or_default()
    }

    /// Create a default dark theme.
    pub fn dark() -> Self {
        let mut theme = Self::new("default-dark");
        theme.background = Color32::from_rgb(20, 20, 20);
        theme.foreground = Color32::from_rgb(200, 200, 200);
        
        theme.set_color(TokenType::Comment, Color::fg(Color32::from_rgb(128, 128, 128)));
        theme.set_color(TokenType::String, Color::fg(Color32::from_rgb(147, 205, 74)));
        theme.set_color(TokenType::Keyword, Color::fg(Color32::from_rgb(183, 139, 255)));
        theme.set_color(TokenType::Function, Color::fg(Color32::from_rgb(173, 214, 255)));
        theme.set_color(TokenType::Type, Color::fg(Color32::from_rgb(86, 156, 214)));
        theme.set_color(TokenType::Variable, Color::fg(Color32::from_rgb(209, 154, 231)));
        theme.set_color(TokenType::Number, Color::fg(Color32::from_rgb(181, 206, 168)));
        theme.set_color(TokenType::Operator, Color::fg(Color32::from_rgb(221, 220, 202)));
        theme.set_color(TokenType::Punctuation, Color::fg(Color32::from_rgb(221, 220, 202)));
        theme
    }

    /// Create a default light theme.
    pub fn light() -> Self {
        let mut theme = Self::new("default-light");
        theme.background = Color32::from_rgb(245, 245, 245);
        theme.foreground = Color32::from_rgb(0, 0, 0);
        
        theme.set_color(TokenType::Comment, Color::fg(Color32::from_rgb(136, 136, 136)));
        theme.set_color(TokenType::String, Color::fg(Color32::from_rgb(181, 206, 168)));
        theme.set_color(TokenType::Keyword, Color::fg(Color32::from_rgb(63, 102, 150)));
        theme
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::dark()
    }
}

/// Theme registry for loading and managing themes.
pub struct ThemeRegistry {
    /// Available themes.
    themes: HashMap<String, Theme>,
    /// Currently active theme.
    active: Option<String>,
}

impl ThemeRegistry {
    /// Create a new theme registry.
    pub fn new() -> Self {
        Self {
            themes: HashMap::new(),
            active: None,
        }
    }

    /// Register a theme.
    pub fn register(&mut self, theme: Theme) {
        let name = theme.name.clone();
        self.themes.insert(name, theme);
    }

    /// Get the active theme.
    pub fn active_theme(&self) -> Option<&Theme> {
        self.active.as_ref().and_then(|name| self.themes.get(name))
    }

    /// Set the active theme by name.
    pub fn set_active(&mut self, name: &str) -> bool {
        if self.themes.contains_key(name) {
            self.active = Some(name.to_string());
            true
        } else {
            false
        }
    }

    /// Get a theme by name.
    pub fn get(&self, name: &str) -> Option<&Theme> {
        self.themes.get(name)
    }

    /// List available theme names.
    pub fn list(&self) -> Vec<&str> {
        self.themes.keys().map(|s| s.as_str()).collect()
    }
}

impl Default for ThemeRegistry {
    fn default() -> Self {
        let mut registry = Self::new();
        registry.register(Theme::dark());
        registry.register(Theme::light());
        registry.active = Some("default-dark".to_string());
        registry
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_theme_dark() {
        let theme = Theme::dark();
        assert_eq!(theme.name, "default-dark");
    }

    #[test]
    fn test_theme_registry() {
        let registry = ThemeRegistry::default();
        assert!(registry.active_theme().is_some());
    }

    #[test]
    fn test_color_fg() {
        let color = Color::fg(Color32::RED);
        assert!(color.foreground.is_some());
        assert!(color.background.is_none());
        assert!(color.decoration.is_none());
    }
}
