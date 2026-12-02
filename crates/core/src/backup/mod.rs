//! Backup, restore, and database wipe feature module.

pub mod engine;
pub mod error;
pub mod manifest;
pub mod model;
pub mod repository;
pub mod service;

pub use engine::{CommandOutput, CommandRunner, CommandSpec, TokioCommandRunner};
pub use error::BackupError;
pub use manifest::{
    BackupManifest, compute_path_sha256, manifest_path_for, verify_manifest_if_present,
    write_manifest,
};
pub use model::{BackupEntry, BackupRunResult, BackupSourceKind, BackupStatus, RestoreTarget};
pub use repository::{BackupRepository, RecordBackupInput, StoreBackupRepository};
pub use service::{BackupService, DefaultBackupService};
