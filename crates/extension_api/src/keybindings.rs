//! Extension keybindings.

/// A keybinding registered by an extension.
#[derive(Clone)]
pub struct Keybinding {
    /// The key combination (e.g., "Ctrl+Shift+P").
    pub key: String,
    /// The modifier keys (e.g., ["Ctrl", "Shift"]).
    pub modifiers: Vec<String>,
    /// The action to perform when the keybinding is triggered.
    pub action: String,
}

impl Keybinding {
    /// Create a new keybinding.
    pub fn new(key: String, modifiers: Vec<String>, action: String) -> Self {
        Keybinding {
            key,
            modifiers,
            action,
        }
    }
}

/// Trait that extensions implement to provide keybindings.
pub trait KeybindingProvider {
    /// Get all keybindings registered by this extension.
    fn keybindings(&self) -> anyhow::Result<Vec<Keybinding>>;

    /// Handle a keybinding event.
    fn on_keybinding(&self, _keybinding: &Keybinding) -> anyhow::Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_keybinding_creation() {
        let kb = Keybinding::new(
            "F1".to_string(),
            vec!["Ctrl".to_string()],
            "show_help".to_string(),
        );
        assert_eq!(kb.key, "F1");
        assert_eq!(kb.modifiers, vec!["Ctrl"]);
        assert_eq!(kb.action, "show_help");
    }
}