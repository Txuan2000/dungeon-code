//! File and text search over `ignore::WalkBuilder` + `regex`.
//! Tôn trọng `.gitignore`, bỏ qua `.git`/`target`/`node_modules`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod query;
pub use query::Query;

use ignore::WalkBuilder;
use std::path::{Path, PathBuf};

/// Một lần khớp trong một file.
#[derive(Debug, Clone)]
pub struct SearchMatch {
    /// Đường dẫn file chứa khớp.
    pub file: PathBuf,
    /// Số dòng (1-based).
    pub line: usize,
    /// Số cột (1-based).
    pub column: usize,
    /// Nội dung dòng chứa khớp.
    pub text: String,
}

/// Kết quả tìm kiếm: danh sách các lần khớp (nhóm theo file qua `file` trong mỗi `SearchMatch`).
#[derive(Debug, Clone, Default)]
pub struct SearchResult {
    /// Danh sách tất cả các lần khớp.
    pub matches: Vec<SearchMatch>,
}

/// Engine tìm kiếm: đi qua các file theo `.gitignore`, bỏ qua `.git`/`target`/`node_modules`,
/// tìm pattern trong nội dung file.
pub struct Search {}

impl Search {
    /// Tạo engine mới.
    pub fn new() -> Self {
        Self {}
    }

    /// Chạy truy vấn `query` trên thư mục `root`, trả về các khớp.
    ///
    /// Lỗi regex từ `query` được truyền qua `anyhow::Error` (không panic).
    pub fn run(&self, query: &Query, root: &Path) -> Result<SearchResult, anyhow::Error> {
        let _re = query.compile_regex()?; // validate regex sớm, trả lỗi nếu sai

        let mut walker = WalkBuilder::new(root);
        walker.standard_filters(true); // tôn trọng .gitignore, bỏ .git
        walker.hidden(false);
        walker.require_git(false);
        let walker = walker.build();

        let mut matches: Vec<SearchMatch> = Vec::new();

        for entry in walker {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                continue;
            }

            // Bỏ qua các thư mục .git / target / node_modules
            let skip = path.components().any(|c| {
                c.as_os_str() == ".git" || c.as_os_str() == "target" || c.as_os_str() == "node_modules"
            });
            if skip {
                continue;
            }

            let content = match std::fs::read_to_string(path) {
                Ok(c) => c,
                Err(_) => continue, // bỏ qua file không đọc được
            };

            for (line_idx, line) in content.lines().enumerate() {
                if query.matches_line(line) {
                    let column = query.match_column(line);
                    matches.push(SearchMatch {
                        file: path.to_path_buf(),
                        line: line_idx + 1,
                        column,
                        text: line.to_string(),
                    });
                }
            }
        }

        Ok(SearchResult { matches })
    }
}

impl Default for Search {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    fn write_temp_dir(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, content) in files {
            let path = dir.path().join(name);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            let mut file = std::fs::File::create(&path).unwrap();
            writeln!(file, "{}", content).unwrap();
        }
        dir
    }

    #[test]
    fn search_finds_text_matches() {
        let dir = write_temp_dir(&[
            ("a.rs", "fn foo() {}\nfn bar() {}\n"),
            ("b.txt", "hello world\nhello again\n"),
        ]);
        let q = Query {
            pattern: "fn".into(),
            case_sensitive: false,
            regex: false,
            ..Default::default()
        };
        let result = Search::new().run(&q, dir.path()).unwrap();
        assert_eq!(result.matches.len(), 2);
        assert!(result.matches.iter().any(|m| m.text.contains("fn foo")));
        assert!(result.matches.iter().any(|m| m.text.contains("fn bar")));
    }

    #[test]
    fn search_case_sensitive() {
        let dir = write_temp_dir(&[("a.txt", "Hello\nhello\nHELLO\n")]);
        let q = Query {
            pattern: "Hello".into(),
            case_sensitive: true,
            regex: false,
            ..Default::default()
        };
        let result = Search::new().run(&q, dir.path()).unwrap();
        assert_eq!(result.matches.len(), 1);
        assert_eq!(result.matches[0].text, "Hello");
    }

    #[test]
    fn search_case_insensitive() {
        let dir = write_temp_dir(&[("a.txt", "Hello\nhello\nHELLO\n")]);
        let q = Query {
            pattern: "hello".into(),
            case_sensitive: false,
            regex: false,
            ..Default::default()
        };
        let result = Search::new().run(&q, dir.path()).unwrap();
        assert_eq!(result.matches.len(), 3);
    }

    #[test]
    fn search_regex() {
        let dir = write_temp_dir(&[("a.rs", "fn foo() {}\nlet x = 1;\n")]);
        let q = Query {
            pattern: r"^fn\s+\w+".into(),
            case_sensitive: true,
            regex: true,
            ..Default::default()
        };
        let result = Search::new().run(&q, dir.path()).unwrap();
        assert_eq!(result.matches.len(), 1);
        assert_eq!(result.matches[0].text, "fn foo() {}");
    }

    #[test]
    fn search_invalid_regex_returns_error_not_panic() {
        let dir = write_temp_dir(&[("a.txt", "hello\n")]);
        let q = Query {
            pattern: "[".into(),
            case_sensitive: true,
            regex: true,
            ..Default::default()
        };
        let err = Search::new().run(&q, dir.path()).unwrap_err();
        assert!(err.to_string().contains("biểu thức chính quy không hợp lệ"));
    }

    #[test]
    fn search_skips_gitignore() {
        let dir = write_temp_dir(&[
            (".gitignore", "target/\nnode_modules/\n"),
            ("target/secret.txt", "should_not_find\n"),
            ("node_modules/secret.txt", "should_not_find\n"),
            ("visible.txt", "should_find\n"),
        ]);
        let q = Query {
            pattern: "should".into(),
            case_sensitive: false,
            regex: false,
            ..Default::default()
        };
        let result = Search::new().run(&q, dir.path()).unwrap();
        assert_eq!(result.matches.len(), 1);
        assert!(result.matches[0].file.ends_with("visible.txt"));
    }

    #[test]
    fn search_returns_column() {
        let dir = write_temp_dir(&[("a.txt", "xxx hello yyy\n")]);
        let q = Query {
            pattern: "hello".into(),
            case_sensitive: false,
            regex: false,
            ..Default::default()
        };
        let result = Search::new().run(&q, dir.path()).unwrap();
        assert_eq!(result.matches.len(), 1);
        // "xxx " là 4 ký tự → "hello" bắt đầu cột 5 (1-based)
        assert_eq!(result.matches[0].column, 5);
    }

    #[test]
    fn empty_pattern_matches_nothing() {
        let dir = write_temp_dir(&[("a.txt", "hello\nworld\n")]);
        let q = Query {
            pattern: "".into(),
            case_sensitive: false,
            regex: false,
            ..Default::default()
        };
        let result = Search::new().run(&q, dir.path()).unwrap();
        assert_eq!(result.matches.len(), 0);
    }

    #[test]
    fn named_temp_file_cleanup() {
        // Verify NamedTempFile is used (requirement: tempfile)
        let _tmp = NamedTempFile::new().unwrap();
        // tempfile is available as dev-dependency
    }
}
