//! Tests for the dng-files crate.

use dng_files::{read, write, exists, delete, create_dir_all};
use std::path::PathBuf;
use tempfile::tempdir;

#[tokio::test]
async fn write_then_read() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("hello.txt");

    write(&path, "hello world").await.unwrap();
    let content = read(&path).await.unwrap();
    assert_eq!(content, "hello world");
}

#[test]
fn exists_returns_true_after_write() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempdir().unwrap();
    let path = dir.path().join("exists.txt");

    assert!(!rt.block_on(exists(&path)));

    rt.block_on(write(&path, "data")).unwrap();
    assert!(rt.block_on(exists(&path)));
}

#[tokio::test]
async fn create_dir_all_works() {
    let dir = tempdir().unwrap();
    let deep = dir.path().join("a").join("b").join("c");
    create_dir_all(&deep).await.unwrap();
    assert!(deep.is_dir());
}

#[tokio::test]
async fn delete_removes_file() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("to_delete.txt");
    write(&path, "bye").await.unwrap();
    assert!(exists(&path).await);

    delete(&path).await.unwrap();
    assert!(!exists(&path).await);
}
