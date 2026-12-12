//! Output log and Problems models (Bottom Panel "Output" / "Problems" tabs).

use std::path::PathBuf;

/// Log severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

/// One timestamped log line.
#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: LogLevel,
    pub message: String,
}

/// Bounded application log (newest last).
#[derive(Default)]
pub struct OutputLog {
    entries: Vec<LogEntry>,
}

const MAX_ENTRIES: usize = 1000;

impl OutputLog {
    pub fn log(&mut self, level: LogLevel, message: impl Into<String>) {
        let timestamp = chrono::Local::now().format("%H:%M:%S").to_string();
        self.entries.push(LogEntry { timestamp, level, message: message.into() });
        if self.entries.len() > MAX_ENTRIES {
            self.entries.drain(..self.entries.len() - MAX_ENTRIES);
        }
    }
    pub fn info(&mut self, message: impl Into<String>) {
        self.log(LogLevel::Info, message);
    }
    pub fn warn(&mut self, message: impl Into<String>) {
        self.log(LogLevel::Warn, message);
    }
    pub fn error(&mut self, message: impl Into<String>) {
        self.log(LogLevel::Error, message);
    }
    pub fn clear(&mut self) {
        self.entries.clear();
    }
    pub fn entries(&self) -> &[LogEntry] {
        &self.entries
    }
}

/// Problem severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// A diagnostic with a 1-based location.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub file: PathBuf,
    pub line: usize,
    pub column: usize,
    pub severity: Severity,
    pub message: String,
}

/// Parse `cargo check --message-format=short` output (`path:line:col: error: msg`).
/// Relative paths are resolved against `root`.
pub fn parse_cargo_short(output: &str, root: &std::path::Path) -> Vec<Problem> {
    output
        .lines()
        .filter_map(|line| {
            // Windows paths contain "C:" so split from the right side of "path:line:col: ".
            let (loc, rest) = line.split_once(": ")?;
            let (severity, message) = if let Some(m) = rest.strip_prefix("error: ") {
                (Severity::Error, m)
            } else if let Some(m) = rest.strip_prefix("warning: ") {
                (Severity::Warning, m)
            } else if let Some(m) = rest.strip_prefix("error[") {
                (Severity::Error, m.split_once("]: ").map_or(m, |(_, m)| m))
            } else {
                return None;
            };
            let mut parts = loc.rsplitn(3, ':');
            let column = parts.next()?.parse().ok()?;
            let line_no = parts.next()?.parse().ok()?;
            let file = PathBuf::from(parts.next()?);
            let file = if file.is_absolute() { file } else { root.join(file) };
            Some(Problem { file, line: line_no, column, severity, message: message.to_string() })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn parses_cargo_short_lines() {
        let out = "crates\\a\\src\\lib.rs:3:5: warning: unused variable: `x`\n\
                   src/main.rs:10:1: error[E0425]: cannot find value `y`\n\
                   C:\\w\\b.rs:1:2: error: boom\n\
                   warning: `a` (lib) generated 1 warning\n";
        let p = parse_cargo_short(out, Path::new("/root"));
        assert_eq!(p.len(), 3);
        assert_eq!((p[0].line, p[0].column, p[0].severity), (3, 5, Severity::Warning));
        assert_eq!(p[1].message, "cannot find value `y`");
        assert_eq!(p[1].severity, Severity::Error);
        assert_eq!(p[2].file, PathBuf::from("C:\\w\\b.rs"));
    }

    #[test]
    fn log_is_bounded() {
        let mut log = OutputLog::default();
        for i in 0..MAX_ENTRIES + 5 {
            log.info(i.to_string());
        }
        assert_eq!(log.entries().len(), MAX_ENTRIES);
        assert_eq!(log.entries()[0].message, "5");
    }
}
