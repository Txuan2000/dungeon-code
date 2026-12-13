//! Settings data model - đọc/ghi settings.jsonc, truy cập typed.

use dng_config::{Settings, SettingsValue};
use std::path::PathBuf;

/// Tên file cấu hình.
const SETTINGS_FILE: &str = "settings.jsonc";

/// Quản lý cấu hình ứng dụng: đọc/ghi settings.jsonc, truy cập typed.
pub struct AppSettings {
    settings: Settings,
    path: PathBuf,
}

impl AppSettings {
    /// Tạo mới, tải từ `workspace_root/settings.jsonc` nếu có.
    pub fn new(workspace_root: &std::path::Path) -> Self {
        let path = workspace_root.join(SETTINGS_FILE);
        let mut settings = Settings::new();
        if let Ok(content) = std::fs::read_to_string(&path) {
            let cleaned = dng_config::strip_jsonc_comments(&content);
            // `save` writes a flat `{ "key": value }` map (Settings::to_json), so read it back as one.
            if let Ok(map) = serde_json::from_str::<std::collections::HashMap<String, SettingsValue>>(&cleaned) {
                for (key, value) in map {
                    settings.set(key, value);
                }
            }
        }
        Self { settings, path }
    }

    /// Trả về theme hiện tại ("dark" | "light").
    pub fn theme(&self) -> &str {
        self.settings
            .get("workbench.theme")
            .and_then(|v| v.as_str())
            .unwrap_or("dark")
    }

    /// Đặt theme (lưu dưới dạng JSON string).
    pub fn set_theme(&mut self, theme: &str) {
        self.settings
            .set("workbench.theme".to_string(), SettingsValue::String(theme.to_string()));
        let _ = self.save();
    }

    /// Kích thước font editor (mặc định 14).
    pub fn font_size(&self) -> f32 {
        self.settings
            .get("editor.fontSize")
            .and_then(|v| v.as_f64())
            .unwrap_or(14.0) as f32
    }

    /// Đặt kích thước font (lưu dưới dạng JSON number).
    pub fn set_font_size(&mut self, size: f32) {
        self.settings
            .set("editor.fontSize".to_string(), SettingsValue::Integer(size as i64));
        let _ = self.save();
    }

    /// Có dùng khoảng trắng thay tab hay không (mặc định true).
    pub fn insert_spaces(&self) -> bool {
        self.settings
            .get("editor.insertSpaces")
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    }

    /// Đặt insertSpaces (lưu dưới dạng JSON boolean).
    pub fn set_insert_spaces(&mut self, value: bool) {
        self.settings
            .set("editor.insertSpaces".to_string(), SettingsValue::Bool(value));
        let _ = self.save();
    }

    /// Số khoảng trắng của một tab (mặc định 4).
    pub fn tab_size(&self) -> usize {
        self.settings
            .get("editor.tabSize")
            .and_then(|v| v.as_f64())
            .map_or(4, |v| (v as usize).clamp(1, 16))
    }

    /// Đặt tabSize (lưu dưới dạng JSON number).
    pub fn set_tab_size(&mut self, size: usize) {
        self.settings
            .set("editor.tabSize".to_string(), SettingsValue::Integer(size.clamp(1, 16) as i64));
        let _ = self.save();
    }

    /// Icon theme đã chọn (`workbench.iconTheme`), nếu có.
    pub fn icon_theme(&self) -> Option<&str> {
        self.settings.get("workbench.iconTheme").and_then(|v| v.as_str())
    }

    /// Danh sách chuỗi trong cài đặt `key` (rỗng nếu thiếu).
    pub fn string_list(&self, key: &str) -> Vec<String> {
        match self.settings.get(key) {
            Some(SettingsValue::Array(items)) => items.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
            _ => Vec::new(),
        }
    }

    /// Đặt danh sách chuỗi cho `key` và lưu lại.
    pub fn set_string_list(&mut self, key: &str, items: Vec<String>) {
        self.set_value(key.to_string(), SettingsValue::Array(items.into_iter().map(SettingsValue::String).collect()));
    }

    /// Thêm (`on`) hoặc bỏ `item` khỏi danh sách chuỗi `key`, rồi lưu.
    pub fn toggle_in_list(&mut self, key: &str, item: &str, on: bool) {
        let mut list = self.string_list(key);
        list.retain(|x| x != item);
        if on {
            list.push(item.to_string());
        }
        self.set_value(key.to_string(), SettingsValue::Array(list.into_iter().map(SettingsValue::String).collect()));
    }

    /// Có tự động ngắt dòng hay không.
    pub fn word_wrap(&self) -> bool {
        self.settings
            .get("editor.wordWrap")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }

    /// Đặt wordWrap (lưu dưới dạng JSON boolean).
    pub fn set_word_wrap(&mut self, value: bool) {
        self.settings
            .set("editor.wordWrap".to_string(), SettingsValue::Bool(value));
        let _ = self.save();
    }

    pub fn trim_trailing_whitespace(&self) -> bool {
        self.settings
            .get("files.trimTrailingWhitespace")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }

    pub fn set_trim_trailing_whitespace(&mut self, value: bool) {
        self.settings
            .set("files.trimTrailingWhitespace".to_string(), SettingsValue::Bool(value));
        let _ = self.save();
    }

    pub fn insert_final_newline(&self) -> bool {
        self.settings
            .get("files.insertFinalNewline")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }

    pub fn set_insert_final_newline(&mut self, value: bool) {
        self.settings
            .set("files.insertFinalNewline".to_string(), SettingsValue::Bool(value));
        let _ = self.save();
    }

    /// Lưu settings vào file JSON.
    pub fn save(&self) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(&self.settings.to_json())
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        std::fs::write(&self.path, json)
    }

    /// Danh sách tất cả settings đã sắp xếp theo key (không nhảy dòng giữa các frame).
    pub fn all_settings_sorted(&self) -> Vec<(String, &SettingsValue)> {
        let mut items: Vec<_> = self.settings.data().iter().collect();
        items.sort_by(|a, b| a.0.cmp(b.0));
        items.into_iter().map(|(k, v)| (k.clone(), v)).collect()
    }

    /// Thiết lập giá trị tùy chỉnh cho key (dùng cho generic settings).
    pub fn set_value(&mut self, key: String, value: SettingsValue) {
        self.settings.set(key, value);
        let _ = self.save();
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self::new(std::env::current_dir().unwrap_or_default().as_path())
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_through_file() {
        let dir = std::env::temp_dir().join(format!("dng-set-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = AppSettings::new(&dir);
        s.set_trim_trailing_whitespace(true);
        s.set_insert_final_newline(true);
        s.set_theme("light");
        s.set_font_size(16.0);
        s.set_word_wrap(true);
        s.set_tab_size(2);
        let loaded = AppSettings::new(&dir);
        assert!(loaded.trim_trailing_whitespace());
        assert!(loaded.insert_final_newline());
        assert_eq!(loaded.theme(), "light");
        assert_eq!(loaded.font_size(), 16.0);
        assert!(loaded.word_wrap());
        assert_eq!(loaded.tab_size(), 2);
        let mut loaded = loaded;
        loaded.toggle_in_list("extensions.enabled", "a.b", true);
        loaded.toggle_in_list("extensions.enabled", "c.d", true);
        loaded.toggle_in_list("extensions.enabled", "a.b", false);
        assert_eq!(AppSettings::new(&dir).string_list("extensions.enabled"), ["c.d"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
