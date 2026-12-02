//! Backup, restore, and database wipe feature module.

pub mod anomaly;
pub mod engine;
pub mod error;
pub mod manifest;
pub mod masking;
pub mod model;
pub mod repository;
pub mod schema_diff;
pub mod scrubber;
pub mod service;

pub use anomaly::{AnomalyWarning, detect_size_anomaly};
pub use engine::{CommandOutput, CommandRunner, CommandSpec, TokioCommandRunner};
pub use error::BackupError;
pub use manifest::{
    BackupManifest, compute_path_sha256, manifest_path_for, verify_manifest_if_present,
    write_manifest,
};
pub use masking::{MaskStrategy, mask_value};
pub use model::{BackupEntry, BackupRunResult, BackupSourceKind, BackupStatus, RestoreTarget};
pub use repository::{BackupRepository, RecordBackupInput, StoreBackupRepository};
pub use schema_diff::{SchemaDriftReport, diff_pg_sql_schemas};
pub use scrubber::{ScrubFailure, ScrubReport, scrub_all_backups};
pub use service::{BackupService, DefaultBackupService};
