use thiserror::Error;

/// Unified error type for `audioflow-core`.
#[derive(Debug, Error)]
pub enum AudioFlowError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Invalid input: {0}")]
    InvalidInput(String),

    #[error("Required binary '{0}' is missing")]
    BinaryMissing(String),

    #[error("Binary verification failed: {0}")]
    Verification(String),

    #[error("Search failed: {0}")]
    Search(String),

    #[error("Download failed: {0}")]
    Download(String),

    #[error("Operation cancelled")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, AudioFlowError>;
