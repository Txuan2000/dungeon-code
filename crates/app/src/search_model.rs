//! SearchModel - điều phối tìm kiếm và lưu kết quả cho UI (Sidebar + Bottom Panel).

use dng_search::{Query, Search, SearchMatch, SearchResult};
use std::path::PathBuf;

/// Mô hình tìm kiếm: lưu truy vấn, kết quả và trạng thái cho UI.
pub struct SearchModel {
    search: Search,
    query: Query,
    result: Option<SearchResult>,
    is_searching: bool,
    error: Option<String>,
}

impl SearchModel {
    /// Tạo mô hình mới với truy vấn trống.
    pub fn new() -> Self {
        Self {
            search: Search::new(),
            query: Query::new(),
            result: None,
            is_searching: false,
            error: None,
        }
    }

    /// Cập nhật truy vấn tìm kiếm (xóa kết quả cũ và lỗi).
    pub fn set_query(&mut self, query: Query) {
        self.query = query;
        self.result = None;
        self.error = None;
    }

    /// Đặt mẫu tìm kiếm (text hoặc regex).
    pub fn set_pattern(&mut self, pattern: String) {
        self.query.pattern = pattern;
        self.result = None;
        self.error = None;
    }

    /// Bật/tắt phân biệt hoa thường.
    pub fn set_case_sensitive(&mut self, value: bool) {
        self.query.case_sensitive = value;
        self.result = None;
        self.error = None;
    }

    /// Bật/tắt chế độ regex.
    pub fn set_regex(&mut self, value: bool) {
        self.query.regex = value;
        self.result = None;
        self.error = None;
    }

    /// Chạy tìm kiếm trên thư mục `root`.
    pub fn run(&mut self, root: &std::path::Path) {
        self.is_searching = true;
        self.error = None;
        match self.search.run(&self.query, root) {
            Ok(result) => {
                self.result = Some(result);
                self.is_searching = false;
            }
            Err(e) => {
                self.error = Some(e.to_string());
                self.is_searching = false;
            }
        }
    }

    /// Nhận kết quả chạy ở luồng nền (lỗi là chuỗi mô tả, ví dụ regex sai).
    pub fn set_result(&mut self, result: Result<SearchResult, String>) {
        self.is_searching = false;
        match result {
            Ok(r) => {
                self.result = Some(r);
                self.error = None;
            }
            Err(e) => {
                self.result = None;
                self.error = Some(e);
            }
        }
    }

    /// Trả về kết quả tìm kiếm (nếu có).
    pub fn result(&self) -> Option<&SearchResult> {
        self.result.as_ref()
    }

    /// Trả về các lần khớp nhóm theo file.
    pub fn matches_by_file(&self) -> Vec<(PathBuf, Vec<&SearchMatch>)> {
        let Some(result) = &self.result else {
            return Vec::new();
        };
        let mut by_file: std::collections::BTreeMap<PathBuf, Vec<&SearchMatch>> =
            std::collections::BTreeMap::new();
        for m in &result.matches {
            by_file.entry(m.file.clone()).or_default().push(m);
        }
        by_file.into_iter().collect()
    }

    /// App đang tìm kiếm hay không.
    pub fn is_searching(&self) -> bool {
        self.is_searching
    }

    /// Lỗi tìm kiếm (regex sai, v.v.).
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Truy vấn hiện tại.
    pub fn query(&self) -> &Query {
        &self.query
    }
}

impl Default for SearchModel {
    fn default() -> Self {
        Self::new()
    }
}
