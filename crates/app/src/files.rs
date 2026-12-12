//! Workspace file helpers: explorer scan and language detection.

use std::path::{Path, PathBuf};

/// One explorer entry.
pub struct Node {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub children: Vec<Node>,
}

const SKIP_DIRS: &[&str] = &[".git", "target", "node_modules", ".dng"];

/// Explorer entries: folders first, then files, case-insensitive. Skips build/VCS dirs.
pub fn scan(dir: &Path, depth: usize) -> Vec<Node> {
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut entries: Vec<_> = read.flatten().map(|e| e.path()).collect();
    entries.sort_by_key(|p| (!p.is_dir(), p.file_name().map(|n| n.to_string_lossy().to_lowercase())));
    entries
        .into_iter()
        .filter(|p| !(p.is_dir() && SKIP_DIRS.iter().any(|s| p.ends_with(s))))
        .map(|p| {
            let is_dir = p.is_dir();
            // shortcut: eager scan capped at depth 8; switch to lazy loading on expand for huge repos.
            let children = if is_dir && depth < 8 { scan(&p, depth + 1) } else { Vec::new() };
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            Node { path: p, name, is_dir, children }
        })
        .collect()
}

/// Tree-sitter language name for a file, as gpui-component's highlighter names them.
pub fn language_for(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "rs" => "rust",
        "toml" => "toml",
        "md" => "markdown",
        "json" | "jsonc" => "json",
        "ts" => "typescript",
        "tsx" => "tsx",
        "js" | "mjs" => "javascript",
        "py" => "python",
        "yml" | "yaml" => "yaml",
        "sh" => "bash",
        _ => "text",
    }
}

/// Human label for the status bar.
pub fn language_label(path: &Path) -> &'static str {
    match language_for(path) {
        "rust" => "Rust",
        "toml" => "TOML",
        "markdown" => "Markdown",
        "json" => "JSON",
        "typescript" | "tsx" => "TypeScript",
        "javascript" => "JavaScript",
        "python" => "Python",
        "yaml" => "YAML",
        "bash" => "Shell",
        _ => "Plain Text",
    }
}

/// A single path component typed by the user: no separators, not empty, not `.`/`..`.
fn valid_name(name: &str) -> std::io::Result<&str> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("Tên không hợp lệ: {name:?}")));
    }
    Ok(name)
}

/// Create an empty file `name` in `dir`; fails if it exists.
pub fn create_file(dir: &Path, name: &str) -> std::io::Result<PathBuf> {
    let path = dir.join(valid_name(name)?);
    std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
    Ok(path)
}

/// Create folder `name` in `dir`; fails if it exists.
pub fn create_dir(dir: &Path, name: &str) -> std::io::Result<PathBuf> {
    let path = dir.join(valid_name(name)?);
    std::fs::create_dir(&path)?;
    Ok(path)
}

/// Rename `path` to `new_name` in the same folder; refuses to overwrite.
pub fn rename(path: &Path, new_name: &str) -> std::io::Result<PathBuf> {
    let target = path.with_file_name(valid_name(new_name)?);
    if target.exists() {
        return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, format!("{} đã tồn tại", target.display())));
    }
    std::fs::rename(path, &target)?;
    Ok(target)
}

/// Delete a file, or a folder with everything in it.
pub fn delete(path: &Path) -> std::io::Result<()> {
    if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_rename_delete() {
        let dir = std::env::temp_dir().join(format!("dng-ops-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = create_file(&dir, "a.rs").unwrap();
        assert!(create_file(&dir, "a.rs").is_err());
        assert!(create_file(&dir, "../x").is_err());
        let sub = create_dir(&dir, "sub").unwrap();
        std::fs::write(sub.join("x"), "1").unwrap();
        let g = rename(&f, "b.rs").unwrap();
        assert!(g.exists() && !f.exists());
        assert!(rename(&g, "sub").is_err());
        delete(&sub).unwrap();
        delete(&g).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn scan_sorts_folders_first_and_skips_build_dirs() {
        let dir = std::env::temp_dir().join(format!("dng-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("target")).unwrap();
        std::fs::write(dir.join("b.rs"), "").unwrap();
        std::fs::write(dir.join("A.toml"), "").unwrap();
        let names: Vec<String> = scan(&dir, 0).into_iter().map(|n| n.name).collect();
        assert_eq!(names, ["src", "A.toml", "b.rs"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn language_mapping() {
        assert_eq!(language_for(Path::new("a/main.rs")), "rust");
        assert_eq!(language_label(Path::new("Cargo.toml")), "TOML");
        assert_eq!(language_label(Path::new("x.unknown")), "Plain Text");
    }
}
