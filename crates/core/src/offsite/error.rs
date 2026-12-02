//! Typed error enum for offsite S3 uploads and downloads.

use thiserror::Error;

/// Errors returned by [`crate::offsite`] operations.
#[derive(Debug, Error)]
pub enum OffsiteError {
    /// Invalid S3 configuration (missing bucket, endpoint, or credentials).
    #[error("{0}")]
    Validation(String),

    /// HTTP transport or remote S3 error.
    #[error("Offsite S3 transfer failed: {0}")]
    Transfer(String),

    /// Filesystem I/O error.
    #[error("Offsite I/O error: {0}")]
    Io(#[from] std::io::Error),
}
