#![allow(clippy::expect_used)]

use std::sync::atomic::{AtomicUsize, Ordering};
use tracey::source::{MAX_SOURCE_SIZE, Source, SourceError, read_source};

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

fn make_temp_file(content: &[u8]) -> std::path::PathBuf {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let path =
        std::env::temp_dir().join(format!("tracey_source_test_{}_{}", std::process::id(), id));
    std::fs::write(&path, content).expect("temp file must be writable");
    path
}

#[test]
fn source_stub() {
    assert!(Source::default().content.is_empty());
}

#[test]
fn source_reads_regular_file() {
    let content = b"int main() { return 0; }\n";
    let path = make_temp_file(content);
    let source = read_source(path.to_str().expect("utf8 path")).expect("read must succeed");
    assert_eq!(source.content.len(), content.len());
    assert_eq!(source.path, path.to_str().expect("utf8 path"));
    assert_eq!(source.content, content);
    std::fs::remove_file(&path).expect("unlink");
}

#[test]
fn source_reads_empty_file() {
    let path = make_temp_file(b"");
    let source = read_source(path.to_str().expect("utf8 path")).expect("read must succeed");
    assert_eq!(source.content.len(), 0);
    std::fs::remove_file(&path).expect("unlink");
}

#[test]
fn source_free_resets_snapshot() {
    let source = Source::default();
    assert!(source.path.is_empty());
    assert!(source.content.is_empty());
    let source = read_source("/definitely/not/a/file");
    assert!(source.is_err());
}

#[test]
fn source_missing_file_reports_open_failure() {
    let path = make_temp_file(b"");
    std::fs::remove_file(&path).expect("unlink");
    let err = read_source(path.to_str().expect("utf8 path")).expect_err("must fail");
    assert_eq!(err, SourceError::OpenFailed);
}

#[test]
fn source_rejects_invalid_paths() {
    assert_eq!(
        read_source("").expect_err("empty path"),
        SourceError::InvalidPath
    );
    assert_eq!(
        read_source("bad\0path").expect_err("nul path"),
        SourceError::OpenFailed
    );
}

#[test]
fn source_rejects_directory() {
    let err = read_source("/tmp").expect_err("directory must fail");
    assert_eq!(err, SourceError::NotRegularFile);
}

#[test]
fn source_rejects_symlink() {
    let target = make_temp_file(b"int x;");
    let link = std::env::temp_dir().join(format!(
        "tracey_source_link_{}_{}",
        std::process::id(),
        NEXT_ID.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(&target, &link).expect("symlink");
    let err = read_source(link.to_str().expect("utf8 path")).expect_err("symlink must fail");
    assert_eq!(err, SourceError::OpenFailed);
    std::fs::remove_file(&link).expect("unlink link");
    std::fs::remove_file(&target).expect("unlink target");
}

#[test]
fn source_rejects_too_large() {
    let content = vec![b'x'; MAX_SOURCE_SIZE + 1];
    let path = make_temp_file(&content);
    let err = read_source(path.to_str().expect("utf8 path")).expect_err("oversize must fail");
    assert_eq!(err, SourceError::TooLarge);
    std::fs::remove_file(&path).expect("unlink");
}

#[test]
fn source_preserves_raw_bytes_with_nul() {
    let content = b"a\0b\n\xff";
    let path = make_temp_file(content);
    let source = read_source(path.to_str().expect("utf8 path")).expect("read must succeed");
    assert_eq!(source.content, content);
    std::fs::remove_file(&path).expect("unlink");
}

#[test]
fn source_error_strings_are_stable() {
    assert_eq!(SourceError::Ok.message(), "No error");
    assert_eq!(
        SourceError::OpenFailed.message(),
        "Failed to open source file"
    );
    assert_eq!(
        SourceError::InvalidPath.message(),
        "Invalid source file path"
    );
    assert_eq!(
        SourceError::NotRegularFile.message(),
        "Source path is not a regular file"
    );
    assert_eq!(
        SourceError::TooLarge.message(),
        "Source file exceeds the configured maximum size"
    );
    assert_eq!(
        SourceError::ReadFailed.message(),
        "Failed to read source file contents"
    );
    assert_eq!(
        SourceError::NoMemory.message(),
        "Out of memory while reading source file"
    );
}
