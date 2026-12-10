//! File system operations: read, write, create, delete.

use anyhow::{Context, Result};
use std::path::Path;
use tokio::fs;

/// Read the entire contents of a file as a string.
pub async fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path)
        .await
        .with_context(|| format!("read file {:?}", path))
}

/// Write a string to a file, creating it if it doesn't exist.
pub async fn write(path: &Path, content: &str) -> Result<()> {
    fs::write(path, content)
        .await
        .with_context(|| format!("write file {:?}", path))
}

/// Write a string to a file atomically by writing to a temp file then renaming.
pub async fn atomic_write(path: &Path, content: &str) -> Result<()> {
    let temp = path.with_extension("tmp");
    fs::write(&temp, content)
        .await
        .with_context(|| format!("write temp file {:?}", temp))?;
    tokio::fs::rename(&temp, path)
        .await
        .with_context(|| format!("rename temp file {:?} to {:?}", temp, path))?;
    Ok(())
}

/// Create a new directory, including all parent directories if needed.
pub async fn create_dir_all(path: &Path) -> Result<()> {
    fs::create_dir_all(path)
        .await
        .with_context(|| format!("create dir all {:?}", path))
}

/// Delete a file or directory.
pub async fn delete(path: &Path) -> Result<()> {
    if let Ok(metadata) = tokio::fs::metadata(path).await {
        if metadata.is_dir() {
            tokio::fs::remove_dir_all(path)
                .await
                .with_context(|| format!("delete dir {:?}", path))?;
        } else {
            tokio::fs::remove_file(path)
                .await
                .with_context(|| format!("delete file {:?}", path))?;
        }
    }
    Ok(())
}

/// Check if a path exists.
pub async fn exists(path: &Path) -> bool {
    tokio::fs::metadata(path).await.is_ok()
}

/// Canonicalize a path.
pub async fn canonicalize(path: &Path) -> Result<std::path::PathBuf> {
    fs::canonicalize(path)
        .await
        .with_context(|| format!("canonicalize {:?}", path))
}
