//! Typed error enum for encryption at rest, key wrapping, and OS keyring storage.

use thiserror::Error;

/// Errors returned by [`crate::security`] operations.
#[derive(Debug, Error)]
pub enum SecurityError {
    /// Cryptographic encryption, decryption, or CSPRNG error.
    #[error("Cryptographic error: {0}")]
    Crypto(String),

    /// Corrupt or unsupported encrypted archive header or frame.
    #[error("Corrupt encrypted archive: {0}")]
    CorruptArchive(String),

    /// Invalid printable recovery key format or checksum.
    #[error("Invalid recovery key format")]
    InvalidRecoveryKey,

    /// OS keyring or sealed secret vault operation failed.
    #[error("Secret vault error: {0}")]
    Vault(String),

    /// Filesystem I/O error.
    #[error("Security I/O error: {0}")]
    Io(#[from] std::io::Error),
}
