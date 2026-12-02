//! Periodic bit-rot scrubber (P2-20) verifying SHA-256 manifests across stored backups.

use crate::backup::manifest::verify_manifest_if_present;
use crate::backup::{BackupRepository, BackupStatus};
use crate::store::JsonStore;

/// Failure details for a single snapshot during scrubbing.
#[derive(Debug, Clone)]
pub struct ScrubFailure {
    /// Backup ID.
    pub backup_id: u64,
    /// Relative path.
    pub file_path: String,
    /// Failure reason.
    pub reason: String,
}

/// Summary report returned by [`scrub_all_backups`].
#[derive(Debug, Clone, Default)]
pub struct ScrubReport {
    /// Total `Success` entries inspected.
    pub checked: usize,
    /// Snapshots with valid checksums.
    pub verified_ok: usize,
    /// Snapshots without a `.manifest.json` sidecar (legacy).
    pub no_manifest: usize,
    /// Snapshots missing on disk.
    pub missing: usize,
    /// Snapshots that failed SHA-256 verification.
    pub corrupted: Vec<ScrubFailure>,
}

/// Re-verifies SHA-256 checksums of all `Success` snapshots on disk against their `.manifest.json`.
pub fn scrub_all_backups(store: &JsonStore, repo: &dyn BackupRepository) -> ScrubReport {
    let mut report = ScrubReport::default();
    let Ok(entries) = repo.list() else {
        return report;
    };

    for entry in entries {
        if entry.status != BackupStatus::Success || entry.file_path.trim().is_empty() {
            continue;
        }
        report.checked += 1;
        let Ok(disk_path) = store.resolve_backup_path_checked(&entry.file_path) else {
            report.corrupted.push(ScrubFailure {
                backup_id: entry.id,
                file_path: entry.file_path,
                reason: "Invalid or escaped backup path".into(),
            });
            continue;
        };
        if !disk_path.exists() {
            report.missing += 1;
            continue;
        }
        match verify_manifest_if_present(&disk_path) {
            Ok(Some(_)) => report.verified_ok += 1,
            Ok(None) => report.no_manifest += 1,
            Err(err) => report.corrupted.push(ScrubFailure {
                backup_id: entry.id,
                file_path: entry.file_path,
                reason: err.to_string(),
            }),
        }
    }

    report
}

