//! Typed errors for release checking, verified downloading, and self-updating.

use thiserror::Error;

/// Errors returned by [`crate::updater::UpdaterService`].
#[derive(Debug, Error)]
pub enum UpdaterError {
    /// Network or HTTP client failure while querying GitHub or downloading an asset.
    #[error("Update network error: {0}")]
    Http(String),

    /// Failed to parse GitHub release metadata or checksum manifest.
    #[error("Invalid release metadata: {0}")]
    Parse(String),

    /// No matching installer/archive was published for the current OS/architecture.
    #[error("No release package is available for this platform")]
    UnsupportedPlatform,

    /// Refused to download from an untrusted URL outside ChronoBase's GitHub release origins.
    #[error("Refusing to download from untrusted URL: {0}")]
    UntrustedUrl(String),

    /// `SHA256SUMS.txt` was missing or did not list the downloaded artifact.
    #[error("Release checksum verification failed: {0}")]
    ChecksumMissing(String),

    /// Downloaded file SHA-256 digest did not match `SHA256SUMS.txt`.
    #[error("Checksum mismatch for {file}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        /// Artifact filename.
        file: String,
        /// Expected lowercase hex digest from `SHA256SUMS.txt`.
        expected: String,
        /// Actual computed lowercase hex digest.
        actual: String,
    },

    /// Filesystem or process launch error.
    #[error("Update I/O error: {0}")]
    Io(#[from] std::io::Error),
}
