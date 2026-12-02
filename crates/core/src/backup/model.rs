//! Domain models for backup snapshots and restore operations.

use serde::{Deserialize, Serialize};

use crate::connection::DbKind;
use crate::secret::Secret;

/// Outcome status of a backup attempt (matches ChronoBase v1 JSON schema).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackupStatus {
    /// Backup completed and artifact was written to disk.
    Success,
    /// Backup failed; `error_msg` holds the reason.
    Failed,
}

impl BackupStatus {
    /// Returns `"success"` or `"failed"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failed => "failed",
        }
    }
}

/// Origin of a recorded backup snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupSourceKind {
    /// Backup triggered from a direct local/remote database connection.
    #[default]
    Direct,
    /// Snapshot pulled from a remote VPS agent via encrypted bridge.
    VpsPull,
}

/// A recorded backup snapshot in history (matches ChronoBase v1 JSON schema).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupEntry {
    /// Auto-incremented unique identifier.
    pub id: u64,
    /// ID of the source connection (or VPS peer ID for `VpsPull`).
    pub connection_id: u64,
    /// Snapshot of connection name at backup time.
    pub connection_name: String,
    /// Snapshot of group name at backup time.
    pub group_name: String,
    /// Database engine kind.
    #[serde(rename = "type")]
    pub db_type: DbKind,
    /// Origin kind (`direct` or `vps_pull`).
    #[serde(default)]
    pub source_kind: BackupSourceKind,
    /// Relative path under `backups/` (new) or legacy absolute path (v1).
    pub file_path: String,
    /// Total size in bytes of the `.sql` file or BSON directory.
    pub file_size: u64,
    /// Outcome status.
    pub status: BackupStatus,
    /// Error message when `status == BackupStatus::Failed`.
    #[serde(default)]
    pub error_msg: Option<String>,
    /// Creation timestamp (`YYYY-MM-DD HH:MM:SS` local time, matching v1).
    pub created_at: String,
    /// Whether this snapshot is encrypted at rest (`CBENC1`).
    #[serde(default)]
    pub encrypted: bool,
    /// Whether this snapshot is gzip-compressed.
    #[serde(default)]
    pub compressed: bool,
    /// Whether structural post-backup verification passed.
    #[serde(default)]
    pub verified: bool,
    /// Relative path to per-run captured log file under `logs/`.
    #[serde(default)]
    pub log_file: Option<String>,
    /// Legal hold / pin flag: prevents automatic retention or accidental deletion.
    #[serde(default)]
    pub pinned: bool,
    /// Marked as immutable forensic evidence during Forensic Freeze mode.
    #[serde(default)]
    pub forensic_evidence: bool,
    /// Optional size/row anomaly warning detected after backup.
    #[serde(default)]
    pub anomaly_warning: Option<String>,
    /// Runtime-only flag set when a `Success` entry's file cannot be found on disk.
    #[serde(skip)]
    pub missing_on_disk: bool,
}

/// Result of running a single connection backup with error capture.
#[derive(Debug, Clone)]
pub struct BackupRunResult {
    /// Connection ID that was backed up.
    pub connection_id: u64,
    /// Connection name.
    pub connection_name: String,
    /// Recorded backup entry (whether success or failed).
    pub entry: BackupEntry,
}

/// Target destination mode for restoring a snapshot.
#[derive(Debug, Clone)]
pub enum RestoreTarget {
    /// Overwrite the original connection's database.
    SameDatabase,
    /// Push the snapshot to a user-supplied target database URL.
    DifferentDatabase(Secret),
    /// Restore only specific tables/collections into a different target database URL.
    PartialDifferentDatabase {
        /// Target database URL.
        url: Secret,
        /// Table names (Postgres `--table`) or `db.collection` namespaces (Mongo `--nsInclude`).
        objects: Vec<String>,
    },
    /// Migrate/overwrite a destination database (uses `--drop` on MongoDB and `--single-transaction` on Postgres).
    MigrateDatabase(Secret),
}
