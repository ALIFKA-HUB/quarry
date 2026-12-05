use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum QuarryError {
    #[error("corrupt segment: {0}")]
    CorruptSegment(&'static str),
    #[error("segment checksum mismatch: expected {expected:#010x}, got {actual:#010x}")]
    ChecksumMismatch { expected: u32, actual: u32 },
    #[error("unsupported segment version: {0}")]
    UnsupportedVersion(u16),
    #[error("lz4 decompression failed: {0}")]
    Decompression(String),
    #[error("invalid binary format: {0}")]
    InvalidFormat(&'static str),
}

pub type Result<T> = std::result::Result<T, QuarryError>;
