use std::process::Command;
use std::path::Path;

pub fn parse_porcelain(text: &str) -> Vec<(String, String)> {
    text.lines().filter_map(|line| {
        if line.len() < 4 { return None; }
        let status = line[..2].trim().to_string();
        let path = if line.starts_with('R') && line.contains(" -> ") {
            line.split(" -> ").last().map(|s| s.to_string()).unwrap_or_default()
        } else if line.len() > 3 {
            line[3..].trim().to_string()
        } else {
            "".to_string()
        };
        Some((status, path))
    }).collect()
}

pub fn parse_porcelain_xy(text: &str) -> Vec<(String, String)> {
    text.lines().filter_map(|line| {
        if line.len() < 4 { return None; }
        let status = line[..2].to_string();
        let path = if line.starts_with('R') && line.contains(" -> ") {
            line.split(" -> ").last().map(|s| s.to_string()).unwrap_or_default()
        } else {
            line[3..].to_string()
        };
        Some((status, path))
    }).collect()
}

pub fn is_staged(xy: &str) -> bool {
    if xy.is_empty() { return false; }
    let ch = xy.chars().next().unwrap();
    ch != ' ' && ch != '?'
}

pub fn status_xy(root: &Path) -> Result<Vec<(String, String)>, String> {
    let output = Command::new("git").args(["status", "--porcelain"]).current_dir(root).output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() { return Err(String::from_utf8_lossy(&output.stderr).into()); }
    Ok(parse_porcelain_xy(&String::from_utf8_lossy(&output.stdout)))
}

pub fn status(root: &Path) -> Result<Vec<(String, String)>, String> {
    let output = Command::new("git").args(["status", "--porcelain"]).current_dir(root).output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() { return Err(String::from_utf8_lossy(&output.stderr).into()); }
    Ok(parse_porcelain(&String::from_utf8_lossy(&output.stdout)))
}

pub fn stage(root: &Path, path: &str) -> Result<(), String> {
    let output = Command::new("git").args(["add", path]).current_dir(root).output().map_err(|e| e.to_string())?;
    if !output.status.success() { return Err(String::from_utf8_lossy(&output.stderr).into()); }
    Ok(())
}

pub fn unstage(root: &Path, path: &str) -> Result<(), String> {
    let output = Command::new("git").args(["restore", "--staged", path]).current_dir(root).output().map_err(|e| e.to_string())?;
    if !output.status.success() { return Err(String::from_utf8_lossy(&output.stderr).into()); }
    Ok(())
}

pub fn commit(root: &Path, message: &str) -> Result<String, String> {
    if message.trim().is_empty() { return Err("Empty commit message".to_string()); }
    let output = Command::new("git").args(["commit", "-m", message]).current_dir(root).output().map_err(|e| e.to_string())?;
    if !output.status.success() { return Err(String::from_utf8_lossy(&output.stderr).into()); }
    let hash = Command::new("git").args(["rev-parse", "--short", "HEAD"]).current_dir(root).output().map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&hash.stdout).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_parse_porcelain() {
        let input = "M  file.rs\n?? new.rs\nR  old -> new.rs";
        let parsed = parse_porcelain(input);
        assert_eq!(parsed, vec![("M".to_string(), "file.rs".to_string()), ("??".to_string(), "new.rs".to_string()), ("R".to_string(), "new.rs".to_string())]);
    }

    #[test]
        fn test_is_staged() {
            assert!(is_staged("M "));
            assert!(is_staged("A "));
            assert!(is_staged("MM"));
            assert!(!is_staged(" M"));
            assert!(!is_staged("??"));
            assert!(!is_staged(""));
        }

        #[test]
        fn test_parse_porcelain_xy() {
            let parsed = parse_porcelain_xy(" M a.rs\nM  b.rs\n?? c.rs\n");
            assert_eq!(parsed, vec![(" M".to_string(),"a.rs".to_string()),("M ".to_string(),"b.rs".to_string()),("??".to_string(),"c.rs".to_string())]);
        }

        #[test]
    fn test_git_integration() {
        let tmp = std::env::temp_dir().join("dng_test_git");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).map_err(|e| e.to_string()).unwrap();
        let root = &tmp;
        Command::new("git").args(["init"]).current_dir(root).status().map_err(|e| e.to_string()).unwrap();
        fs::write(root.join("test.txt"), "hello").map_err(|e| e.to_string()).unwrap();
        stage(root, "test.txt").expect("stage failed");
        Command::new("git").args(["config", "user.email", "t@t.com"]).current_dir(root).status().map_err(|e| e.to_string()).unwrap();
        Command::new("git").args(["config", "user.name", "t"]).current_dir(root).status().map_err(|e| e.to_string()).unwrap();
        commit(root, "initial commit").expect("commit failed");
        let s = status(root).expect("status failed");
        assert!(s.is_empty());
        let _ = fs::remove_dir_all(&tmp);
    }
}
