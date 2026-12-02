//! Offsite S3-compatible storage (AWS S3, Cloudflare R2, Backblaze B2, MinIO, Wasabi)
//! using pure-Rust AWS Signature Version 4 and OS `curl`.

pub mod error;
pub mod s3;

pub use error::OffsiteError;
pub use s3::{S3Config, download_file_from_s3, sign_s3_headers, upload_file_to_s3};
