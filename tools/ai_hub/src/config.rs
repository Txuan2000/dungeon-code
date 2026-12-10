use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HubConfig {
    pub embed_model: String,
    pub server_host: String,
    pub server_port: u16,
    pub default_cache_ttl_secs: i64,
}

impl Default for HubConfig {
    fn default() -> Self {
        Self {
            embed_model: "bge-small-en-v1.5".to_string(),
            server_host: "127.0.0.1".to_string(),
            server_port: 48721,
            default_cache_ttl_secs: 86_400,
        }
    }
}

#[derive(Debug, Clone)]
pub struct WorkspacePaths {
    pub root: PathBuf,
    pub dng_dir: PathBuf,
    pub db_path: PathBuf,
    pub fastembed_cache_dir: PathBuf,
    pub token_path: PathBuf,
    pub config_path: PathBuf,
}

impl WorkspacePaths {
    pub fn discover(explicit_root: Option<&Path>) -> Result<Self> {
        let start = match explicit_root {
            Some(p) => p.to_path_buf(),
            None => std::env::current_dir().context("read current working directory")?,
        };
        let canonical_start = fs::canonicalize(&start)
            .with_context(|| format!("resolve workspace root {}", start.display()))?;

        let root = if explicit_root.is_some() {
            canonical_start
        } else {
            find_project_root(&canonical_start).unwrap_or(canonical_start)
        };

        let dng_dir = root.join(".dng");
        Ok(Self {
            db_path: dng_dir.join("ai_hub.db"),
            fastembed_cache_dir: dng_dir.join("fastembed_cache"),
            token_path: dng_dir.join("server_token"),
            config_path: dng_dir.join("config.json"),
            dng_dir,
            root,
        })
    }

    pub fn ensure_initialized(&self) -> Result<String> {
        fs::create_dir_all(&self.dng_dir)
            .with_context(|| format!("create {}", self.dng_dir.display()))?;
        fs::create_dir_all(&self.fastembed_cache_dir)
            .with_context(|| format!("create {}", self.fastembed_cache_dir.display()))?;

        if !self.config_path.exists() {
            let cfg = HubConfig::default();
            let raw = serde_json::to_string_pretty(&cfg)?;
            fs::write(&self.config_path, raw)
                .with_context(|| format!("write {}", self.config_path.display()))?;
        }

        let token = if self.token_path.exists() {
            fs::read_to_string(&self.token_path)?.trim().to_string()
        } else {
            let new_token = format!(
                "dng_{}_{}",
                Uuid::new_v4().simple(),
                blake3::hash(Uuid::new_v4().as_bytes()).to_hex()
            );
            fs::write(&self.token_path, &new_token)
                .with_context(|| format!("write {}", self.token_path.display()))?;
            new_token
        };

        ensure_gitignore_entry(&self.root, ".dng/")?;
        Ok(token)
    }

    pub fn load_config(&self) -> Result<HubConfig> {
        if !self.config_path.exists() {
            return Ok(HubConfig::default());
        }
        let raw = fs::read_to_string(&self.config_path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    /// Resolves a workspace-relative path and rejects traversal or protected internal secrets.
    pub fn resolve_safe_path(&self, rel: &str, allow_write: bool) -> Result<PathBuf> {
        let rel_path = Path::new(rel);
        if rel_path.is_absolute() {
            bail!("absolute paths are not allowed; provide a path relative to workspace root");
        }
        for comp in rel_path.components() {
            match comp {
                Component::Normal(_) | Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    bail!("path traversal or root prefix is forbidden: {rel}");
                }
            }
        }

        let joined = self.root.join(rel_path);
        let normalized_str = rel.replace('\\', "/");
        if normalized_str == ".git" || normalized_str.starts_with(".git/") {
            bail!("direct access to .git is forbidden");
        }
        if normalized_str == ".dng/server_token"
            || (allow_write && (normalized_str == ".dng" || normalized_str.starts_with(".dng/")))
        {
            bail!("access to protected internal .dng state is forbidden");
        }

        if joined.exists() {
            let canon = fs::canonicalize(&joined)
                .with_context(|| format!("canonicalize {}", joined.display()))?;
            if !canon.starts_with(&self.root) {
                bail!("resolved path escapes workspace root: {rel}");
            }
            return Ok(canon);
        }

        // For new files, verify nearest existing ancestor is inside workspace root.
        let mut cursor = joined.parent();
        while let Some(parent) = cursor {
            if parent.exists() {
                let canon_parent = fs::canonicalize(parent)?;
                if !canon_parent.starts_with(&self.root) {
                    bail!("parent path escapes workspace root: {rel}");
                }
                return Ok(joined);
            }
            cursor = parent.parent();
        }
        bail!("invalid target path: {rel}");
    }

    pub fn relative_display(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }
}

fn find_project_root(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        if dir.join(".git").exists() || dir.join(".dng").exists() {
            return Some(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    None
}

fn ensure_gitignore_entry(root: &Path, entry: &str) -> Result<()> {
    let path = root.join(".gitignore");
    if !path.exists() {
        fs::write(&path, format!("{entry}\n"))?;
        return Ok(());
    }
    let content = fs::read_to_string(&path)?;
    if content.lines().any(|line| line.trim() == entry) {
        return Ok(());
    }
    let mut updated = content;
    if !updated.ends_with('\n') && !updated.is_empty() {
        updated.push('\n');
    }
    updated.push_str(entry);
    updated.push('\n');
    fs::write(&path, updated)?;
    Ok(())
}
