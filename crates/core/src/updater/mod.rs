//! In-app GitHub release discovery, SHA-256 verified download, and self-update launch.

pub mod error;
pub mod model;
pub mod service;

pub use error::UpdaterError;
pub use model::{ReleaseAsset, ReleaseInfo, SemVer, UpdateCheckResult, parse_semver};
pub use service::{DefaultUpdaterService, UpdaterService};
