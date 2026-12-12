//! Quick Open (Ctrl+P) file index and Command Palette (Ctrl+Shift+P) command list.

use std::path::{Path, PathBuf};

const SKIP: &[&str] = &[".git", "target", ".dng", ".fastembed_cache", "node_modules"];
/// shortcut: index capped at 20k files; move to a background walker with `ignore` for huge repos.
const MAX_FILES: usize = 20_000;

/// All files under `root`, skipping build/VCS dirs, as paths relative to `root`.
pub fn list_files(root: &Path) -> Vec<PathBuf> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(read) = std::fs::read_dir(dir) else { return };
        for entry in read.flatten() {
            if out.len() >= MAX_FILES {
                return;
            }
            let path = entry.path();
            let name = entry.file_name();
            if SKIP.iter().any(|s| name == *s) {
                continue;
            }
            match entry.file_type() {
                Ok(t) if t.is_dir() => walk(root, &path, out),
                Ok(t) if t.is_file() => out.push(path.strip_prefix(root).unwrap_or(&path).to_path_buf()),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

/// Subsequence fuzzy score (higher is better), `None` when `query` doesn't match.
/// Rewards consecutive hits and hits in the file name.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i64> {
    if query.is_empty() {
        return Some(0);
    }
    let cand: Vec<char> = candidate.to_lowercase().chars().collect();
    let name_start = candidate.rfind(['/', '\\']).map_or(0, |i| candidate[..=i].chars().count());
    let mut score = 0i64;
    let mut pos = 0usize;
    let mut prev: Option<usize> = None;
    for q in query.to_lowercase().chars().filter(|c| !c.is_whitespace()) {
        let found = (pos..cand.len()).find(|&i| cand[i] == q)?;
        score += 1;
        if prev == Some(found.wrapping_sub(1)) {
            score += 5;
        }
        if found >= name_start {
            score += 3;
        }
        prev = Some(found);
        pos = found + 1;
    }
    Some(score * 100 - cand.len() as i64)
}

/// Filter + rank `items` by `query`, best first, at most `limit`.
pub fn rank<'a, T>(query: &str, items: &'a [T], text: impl Fn(&T) -> String, limit: usize) -> Vec<&'a T> {
    let mut scored: Vec<(i64, &T)> = items
        .iter()
        .filter_map(|it| fuzzy_score(query, &text(it)).map(|s| (s, it)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().take(limit).map(|(_, it)| it).collect()
}

/// Commands shown in the Command Palette: (id, label, shortcut).
pub const COMMANDS: &[(&str, &str, &str)] = &[
    ("new_file", "File: New File", "Ctrl+N"),
    ("open_file", "File: Open File...", "Ctrl+O"),
    ("open_folder", "File: Open Folder...", "Ctrl+Alt+O"),
    ("save", "File: Save", "Ctrl+S"),
    ("save_as", "File: Save As...", "Ctrl+Shift+S"),
    ("save_all", "File: Save All", "Ctrl+Alt+S"),
    ("close_tab", "View: Close Editor", "Ctrl+W"),
    ("close_all", "View: Close All Editors", "Ctrl+Alt+W"),
    ("toggle_sidebar", "View: Toggle Primary Side Bar", "Ctrl+B"),
    ("toggle_panel", "View: Toggle Panel", "Ctrl+J"),
    ("toggle_terminal", "View: Toggle Terminal", "Ctrl+`"),
    ("search", "Search: Find in Files", "Ctrl+Shift+F"),
    ("problems", "View: Show Problems / Run cargo check", "Ctrl+Shift+M"),
    ("output", "View: Show Output", ""),
    ("settings", "Preferences: Open Settings", "Ctrl+,"),
    ("switch_theme", "Preferences: Toggle Dark/Light Theme", ""),
    ("split_right", "View: Split Editor Right", "Ctrl+\\"),
    ("split_down", "View: Split Editor Down", ""),
    ("goto_line", "Go to Line...", "Ctrl+G"),
    ("close_split", "View: Close Editor Group", ""),
    ("check_updates", "Help: Check for Updates...", ""),
    ("about", "Help: About", ""),
    ("extensions", "View: Show Extensions", "Ctrl+Shift+X"),
    ("quit", "File: Exit", ""),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_prefers_file_name_and_consecutive() {
        assert!(fuzzy_score("xyz", "src/main.rs").is_none());
        let a = fuzzy_score("main", "src/main.rs").unwrap();
        let b = fuzzy_score("main", "m/a/i/n/other.rs").unwrap();
        assert!(a > b);
        let files = ["docs/readme.md", "src/main.rs", "crates/app/src/workspace.rs"];
        assert_eq!(*rank("wsp", &files, |s| s.to_string(), 10)[0], "crates/app/src/workspace.rs");
    }

    #[test]
    fn list_files_skips_target() {
        let dir = std::env::temp_dir().join(format!("dng-qo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("target/x")).unwrap();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("target/x/a.rs"), "").unwrap();
        std::fs::write(dir.join("src/b.rs"), "").unwrap();
        assert_eq!(list_files(&dir), [PathBuf::from("src").join("b.rs")]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn test_commands_consistency() {
        let mut ids = std::collections::HashSet::new();
        let mut shortcuts = std::collections::HashMap::new();

        for &(id, title, shortcut) in COMMANDS {
            assert!(ids.insert(id), "Duplicate command id: {}", id);

            let is_grouped = title.contains(": ");
            let starts_upper = title.chars().next().map_or(false, |c| c.is_uppercase());
            assert!(
                is_grouped || starts_upper,
                "Title must be 'Group: Name' or start with uppercase: '{}'",
                title
            );

            if !shortcut.is_empty() {
                if let Some(existing_id) = shortcuts.insert(shortcut, id) {
                    panic!("Duplicate shortcut '{}' used by '{}' and '{}'", shortcut, existing_id, id);
                }
            }
        }
    }
}
