//! Danh sách thư mục gần đây.

/// Đưa `path` lên đầu danh sách `list`, loại bỏ bản trùng lặp (không phân biệt hoa thường)
/// và cắt danh sách tối đa `cap` phần tử.
pub fn push_recent(list: &[String], path: &str, cap: usize) -> Vec<String> {
    let mut res = Vec::new();
    res.push(path.to_string());
    for item in list {
        if !item.eq_ignore_ascii_case(path) {
            res.push(item.clone());
        }
    }
    if cap > 0 && res.len() > cap {
        res.truncate(cap);
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_push_recent() {
        let list = vec!["/a".to_string(), "/b".to_string(), "/c".to_string()];
        let updated = push_recent(&list, "/b", 5);
        assert_eq!(updated[0], "/b");
        assert_eq!(updated.len(), 3);
        assert_eq!(updated, vec!["/b".to_string(), "/a".to_string(), "/c".to_string()]);

        let updated2 = push_recent(&list, "/d", 2);
        assert_eq!(updated2.len(), 2);
        assert_eq!(updated2, vec!["/d".to_string(), "/a".to_string()]);

        let updated_case = push_recent(&vec!["C:\\Project".to_string()], "c:\\project", 5);
        assert_eq!(updated_case.len(), 1);
        assert_eq!(updated_case[0], "c:\\project");
    }
}
