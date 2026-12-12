//! Search query builder - hỗ trợ tìm kiếm text/thường và regex.

use regex::Regex;
use regex::RegexBuilder;
use thiserror::Error;

/// Lỗi khi biểu thức chính quy không hợp lệ.
#[derive(Debug, Error)]
#[error("biểu thức chính quy không hợp lệ: {0}")]
pub struct InvalidRegex(pub String);

/// Một truy vấn tìm kiếm: mẫu, tùy chọn case-sensitive/regex, và các đường dẫn gói hạn.
#[derive(Debug, Clone, Default)]
pub struct Query {
    /// Chuỗi mẫu (hoặc biểu thức chính quy khi `regex` bật).
    pub pattern: String,
    /// Có phân biệt hoa thường hay không.
    pub case_sensitive: bool,
    /// Có dùng chế độ regex hay không.
    pub regex: bool,
    /// Các đường dẫn gói hạn (trống = tìm toàn bộ thư mục gốc).
    pub paths: Vec<std::path::PathBuf>,
}

impl Query {
    /// Tạo truy vấn mới (mặc định: text, không phân biệt hoa thường, không regex).
    pub fn new() -> Self {
        Self::default()
    }

    /// Biên dịch pattern thành `Regex` khi `regex` bật. Trả về `InvalidRegex` nếu mẫu sai.
    pub fn compile_regex(&self) -> Result<Option<Regex>, InvalidRegex> {
        if !self.regex {
            return Ok(None);
        }
        let mut builder = RegexBuilder::new(&self.pattern);
        builder.case_insensitive(!self.case_sensitive);
        match builder.build() {
            Ok(re) => Ok(Some(re)),
            Err(e) => Err(InvalidRegex(e.to_string())),
        }
    }

    /// Kiểm tra một dòng văn bản có khớp pattern hay không.
    pub fn matches_line(&self, line: &str) -> bool {
        if self.pattern.is_empty() {
            return false;
        }
        if self.regex {
            match self.compile_regex() {
                Ok(Some(re)) => re.is_match(line),
                _ => false,
            }
        } else if self.case_sensitive {
            line.contains(&self.pattern)
        } else {
            line.to_lowercase().contains(&self.pattern.to_lowercase())
        }
    }

    /// Tìm cột của lần khớp đầu tiên trong dòng (1-based, 0 nếu không tìm thấy).
    pub fn match_column(&self, line: &str) -> usize {
        if self.pattern.is_empty() {
            return 0;
        }
        if self.regex {
            match self.compile_regex() {
                Ok(Some(re)) => re.find(line).map_or(0, |m| m.start() + 1),
                _ => 0,
            }
        } else if self.case_sensitive {
            line.find(&self.pattern).map_or(0, |p| p + 1)
        } else {
            line.to_lowercase()
                .find(&self.pattern.to_lowercase())
                .map_or(0, |p| p + 1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_case_insensitive_matches() {
        let q = Query {
            pattern: "hello".into(),
            case_sensitive: false,
            regex: false,
            ..Default::default()
        };
        assert!(q.matches_line("Hello World"));
        assert!(q.matches_line("say hello"));
        assert!(!q.matches_line("goodbye"));
    }

    #[test]
    fn text_case_sensitive_matches() {
        let q = Query {
            pattern: "Hello".into(),
            case_sensitive: true,
            regex: false,
            ..Default::default()
        };
        assert!(q.matches_line("Hello World"));
        assert!(!q.matches_line("hello world"));
    }

    #[test]
    fn regex_matches() {
        let q = Query {
            pattern: r"^fn\s+\w+".into(),
            case_sensitive: true,
            regex: true,
            ..Default::default()
        };
        assert!(q.matches_line("fn foo() {}"));
        assert!(!q.matches_line("let x = 1;"));
    }

    #[test]
    fn invalid_regex_reported() {
        let q = Query {
            pattern: "[".into(),
            case_sensitive: true,
            regex: true,
            ..Default::default()
        };
        assert!(q.compile_regex().is_err());
        assert!(!q.matches_line("anything"));
    }

    #[test]
    fn match_column_returns_position() {
        let q = Query {
            pattern: "world".into(),
            case_sensitive: false,
            regex: false,
            ..Default::default()
        };
        assert_eq!(q.match_column("hello world"), 7);
        assert_eq!(q.match_column("goodbye"), 0);
    }
}
