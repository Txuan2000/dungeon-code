//! Extension commands.

/// Trait that extensions implement to register their commands.
pub trait CommandRegistry {
    /// Get all commands registered by this extension.
    fn commands(&self) -> anyhow::Result<Vec<Command>>;

    /// Execute a command by name.
    fn execute(&self, name: &str, args: &[String]) -> anyhow::Result<()>;
}

/// A single command that an extension can register.
#[derive(Clone)]
pub struct Command {
    /// Unique identifier for the command.
    pub id: String,
    /// Human-readable name of the command.
    pub name: String,
    /// Description of what the command does.
    pub description: String,
    /// Function to execute when the command is run.
    pub handler: String,
}

impl Command {
    /// Create a new command.
    pub fn new(name: String, description: String, handler: String) -> Self {
        Command {
            id: uuid::Uuid::new_v4().to_string(),
            name,
            description,
            handler,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_command_creation() {
        let cmd = Command::new(
            "test-command".to_string(),
            "A test command".to_string(),
            "echo 'hello'".to_string(),
        );
        assert!(!cmd.id.is_empty());
        assert_eq!(cmd.name, "test-command");
        assert_eq!(cmd.description, "A test command");
        assert_eq!(cmd.handler, "echo 'hello'");
    }
}