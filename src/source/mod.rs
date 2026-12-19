//! Source file loading with the same validation rules as the C implementation.

use std::io::Read;

/// Maximum number of bytes accepted for a single source file.
///
/// Mirrors the default `CONFIG_TRACEY_MAX_SOURCE_SIZE` (65536).
pub const MAX_SOURCE_SIZE: usize = 65536;

/// Outcome/error codes mirroring `enum tracey_source_error`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceError {
    Ok,
    InvalidPath,
    OpenFailed,
    NotRegularFile,
    TooLarge,
    ReadFailed,
    NoMemory,
}

impl SourceError {
    /// Human-readable message matching `tracey_source_error_string`.
    pub fn message(self) -> &'static str {
        match self {
            SourceError::Ok => "No error",
            SourceError::InvalidPath => "Invalid source file path",
            SourceError::OpenFailed => "Failed to open source file",
            SourceError::NotRegularFile => "Source path is not a regular file",
            SourceError::TooLarge => "Source file exceeds the configured maximum size",
            SourceError::ReadFailed => "Failed to read source file contents",
            SourceError::NoMemory => "Out of memory while reading source file",
        }
    }
}

impl std::fmt::Display for SourceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for SourceError {}

/// Owned snapshot of a source file loaded into memory.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Source {
    pub path: String,
    pub content: Vec<u8>,
}

/// Read a source file from disk, mirroring `tracey_source_read`.
///
/// Symlinks are rejected (the C implementation uses `O_NOFOLLOW`), only
/// regular files are accepted, and files larger than [`MAX_SOURCE_SIZE`]
/// are refused before any read.
#[cfg(target_os = "linux")]
fn open_source_file(path: &str) -> Result<std::fs::File, SourceError> {
    use std::os::unix::fs::OpenOptionsExt;

    // Linux O_NOFOLLOW differs per architecture (arch/arm64 uses 1 << 15;
    // asm-generic architectures use 1 << 17). Reject symlinks atomically at
    // open time so a path swap cannot bypass the check.
    #[cfg(target_arch = "aarch64")]
    const O_NOFOLLOW: i32 = 0x8000;
    #[cfg(not(target_arch = "aarch64"))]
    const O_NOFOLLOW: i32 = 0x20000;
    let mut options = std::fs::OpenOptions::new();
    options.read(true).custom_flags(O_NOFOLLOW);
    options.open(path).map_err(|_| SourceError::OpenFailed)
}

#[cfg(not(target_os = "linux"))]
fn open_source_file(path: &str) -> Result<std::fs::File, SourceError> {
    let link_meta = std::fs::symlink_metadata(path).map_err(|_| SourceError::OpenFailed)?;
    if link_meta.file_type().is_symlink() {
        return Err(SourceError::OpenFailed);
    }
    std::fs::File::open(path).map_err(|_| SourceError::OpenFailed)
}

pub fn read_source(path: &str) -> Result<Source, SourceError> {
    if path.is_empty() {
        return Err(SourceError::InvalidPath);
    }

    let mut file = open_source_file(path)?;
    let meta = file.metadata().map_err(|_| SourceError::OpenFailed)?;
    if !meta.is_file() {
        return Err(SourceError::NotRegularFile);
    }

    let size = meta.len();
    if size > MAX_SOURCE_SIZE as u64 {
        return Err(SourceError::TooLarge);
    }

    let size = usize::try_from(size).map_err(|_| SourceError::TooLarge)?;
    let mut content = vec![0u8; size];
    file.read_exact(&mut content)
        .map_err(|_| SourceError::ReadFailed)?;

    Ok(Source {
        path: path.to_string(),
        content,
    })
}
