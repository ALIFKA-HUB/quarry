use thiserror::Error;

#[derive(Debug, Error)]
pub enum IngestError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("core engine error: {0}")]
    Core(#[from] quarry_core::error::QuarryError),
    #[error("manifest serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("watcher error: {0}")]
    Watch(#[from] notify::Error),
    #[error("catalog lock poisoned")]
    LockPoisoned,
}

pub type Result<T> = std::result::Result<T, IngestError>;
