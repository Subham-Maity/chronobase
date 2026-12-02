//! Backup size anomaly detection (P2-05) to catch ransomware or accidental mass deletes.

use crate::backup::{BackupEntry, BackupSourceKind, BackupStatus};

/// Result of comparing a new backup size against historical healthy snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnomalyWarning {
    /// Human-readable description of the anomaly.
    pub message: String,
    /// Median historical size in bytes.
    pub median_bytes: u64,
    /// Newly captured snapshot size in bytes.
    pub actual_bytes: u64,
}

/// Checks if `new_size` drops more than `drop_threshold_pct`% below the median of prior
/// successful snapshots for `(connection_id, source_kind)`.
///
/// Requires at least 3 prior healthy non-empty snapshots to establish a baseline.
pub fn detect_size_anomaly(
    connection_id: u64,
    source_kind: BackupSourceKind,
    new_size: u64,
    history: &[BackupEntry],
    drop_threshold_pct: u32,
) -> Option<AnomalyWarning> {
    if drop_threshold_pct == 0 || drop_threshold_pct >= 100 {
        return None;
    }
    let mut sizes: Vec<u64> = history
        .iter()
        .filter(|b| {
            b.connection_id == connection_id
                && b.source_kind == source_kind
                && b.status == BackupStatus::Success
                && b.file_size > 0
        })
        .take(10)
        .map(|b| b.file_size)
        .collect();

    if sizes.len() < 3 {
        return None;
    }
    sizes.sort_unstable();
    let median = sizes[sizes.len() / 2];
    if median == 0 {
        return None;
    }

    let min_expected = median.saturating_mul(u64::from(100 - drop_threshold_pct)) / 100;
    if new_size < min_expected {
        let drop_pct = 100u64.saturating_sub(new_size.saturating_mul(100) / median);
        return Some(AnomalyWarning {
            message: format!(
                "Backup size dropped {drop_pct}% (got {new_size} B vs median {median} B) — retention pruning paused"
            ),
            median_bytes: median,
            actual_bytes: new_size,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connection::DbKind;

    fn ok_entry(id: u64, size: u64) -> BackupEntry {
        BackupEntry {
            id,
            connection_id: 1,
            connection_name: "Prod".into(),
            group_name: "Default".into(),
            db_type: DbKind::Postgres,
            source_kind: BackupSourceKind::Direct,
            file_path: format!("Default/2026-12-03/db_{id}.sql"),
            file_size: size,
            status: BackupStatus::Success,
            error_msg: None,
            created_at: "2026-12-03 00:00:00".into(),
            encrypted: false,
            compressed: false,
            verified: true,
            log_file: None,
            pinned: false,
            forensic_evidence: false,
            anomaly_warning: None,
            missing_on_disk: false,
        }
    }

    #[test]
    fn detects_sharp_size_drop_and_ignores_normal_variance() {
        let history = vec![
            ok_entry(1, 100_000),
            ok_entry(2, 102_000),
            ok_entry(3, 98_000),
        ];
        assert!(
            detect_size_anomaly(1, BackupSourceKind::Direct, 90_000, &history, 50).is_none(),
            "10% variance should not alert"
        );
        let warn = detect_size_anomaly(1, BackupSourceKind::Direct, 10_000, &history, 50)
            .expect("90% drop must trigger anomaly");
        assert!(warn.message.contains("dropped"));
    }
}

