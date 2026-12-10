//! Extension views.

/// Trait that extensions implement to provide UI views.
pub trait ViewProvider {
    /// Get the name of the view.
    fn view_name(&self) -> &str;

    /// Get the UI content for this view.
    fn render(&self) -> anyhow::Result<String>;
}

/// A view provided by an extension.
#[derive(Clone)]
pub struct View {
    /// Unique identifier for the view.
    pub id: String,
    /// Human-readable name of the view.
    pub name: String,
    /// The view provider function.
    pub render_fn: std::sync::Arc<dyn Fn() -> anyhow::Result<String> + Send + Sync + 'static>,
}

impl View {
    /// Create a new view.
    pub fn new(name: String, render_fn: impl Fn() -> anyhow::Result<String> + Send + Sync + 'static) -> Self {
        View {
            id: uuid::Uuid::new_v4().to_string(),
            name,
            render_fn: std::sync::Arc::new(render_fn),
        }
    }

    /// Get the rendered view content.
    pub fn render(&self) -> anyhow::Result<String> {
        (self.render_fn)()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_view_creation() {
        let view = View::new(
            "Test".to_string(),
            Box::new(|| Ok("Test view".to_string())),
        );
        assert!(!view.id.is_empty());
        assert_eq!(view.name, "Test");
        assert!(view.render_fn().is_ok());
    }
}