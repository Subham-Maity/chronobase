//! Compliance report export (JSON & CSV) for SOC 2 / ISO 27001 / PCI-DSS audits (P4-06).

use serde::Serialize;

use crate::backup::BackupStatus;
use crate::store::{JsonStore, local_timestamp, verify_audit_log_chain};

/// Structured compliance summary generated from the live ChronoBase store.
#[derive(Debug, Clone, Serialize)]
pub struct ComplianceReport {
    /// Generation timestamp (`YYYY-MM-DD HH:MM:SS`).
    pub generated_at: String,
    /// Whether encryption-at-rest (`CBENC1`) is enabled globally.
    pub encrypt_at_rest: bool,
    /// Whether automatic retention is enabled.
    pub retention_enabled: bool,
    /// Whether Forensic Freeze mode is active.
    pub forensic_freeze: bool,
    /// Total configured connections.
    pub total_connections: usize,
    /// Total successful snapshots recorded.
    pub total_success_snapshots: usize,
    /// Count of encrypted snapshots.
    pub encrypted_snapshots: usize,
    /// Count of structurally verified snapshots.
    pub verified_snapshots: usize,
    /// Count of legal-hold pinned snapshots.
    pub pinned_snapshots: usize,
    /// Audit log hash-chain verification status.
    pub audit_chain_valid: bool,
    /// Number of verified entries in `logs/audit.jsonl`.
    pub audit_entries_verified: usize,
}

/// Builds a [`ComplianceReport`] from the current store and audit log.
pub fn generate_compliance_report(store: &JsonStore) -> ComplianceReport {
    let (audit_chain_valid, audit_entries_verified) = match verify_audit_log_chain(store.data_dir())
    {
        Ok(n) => (true, n),
        Err(_) => (false, 0),
    };

    store.read_with(|d| {
        let success: Vec<_> = d
            .backups
            .iter()
            .filter(|b| b.status == BackupStatus::Success)
            .collect();
        ComplianceReport {
            generated_at: local_timestamp(),
            encrypt_at_rest: d.settings.encrypt_at_rest,
            retention_enabled: d.settings.retention.enabled,
            forensic_freeze: d.settings.forensic_freeze,
            total_connections: d.connections.len(),
            total_success_snapshots: success.len(),
            encrypted_snapshots: success.iter().filter(|b| b.encrypted).count(),
            verified_snapshots: success.iter().filter(|b| b.verified).count(),
            pinned_snapshots: success.iter().filter(|b| b.pinned).count(),
            audit_chain_valid,
            audit_entries_verified,
        }
    })
}

/// Formats a [`ComplianceReport`] as CSV for spreadsheet/auditor import.
pub fn compliance_report_to_csv(r: &ComplianceReport) -> String {
    format!(
        "generated_at,encrypt_at_rest,retention_enabled,forensic_freeze,total_connections,total_success_snapshots,encrypted_snapshots,verified_snapshots,pinned_snapshots,audit_chain_valid,audit_entries_verified\n{},{},{},{},{},{},{},{},{},{},{}\n",
        r.generated_at,
        r.encrypt_at_rest,
        r.retention_enabled,
        r.forensic_freeze,
        r.total_connections,
        r.total_success_snapshots,
        r.encrypted_snapshots,
        r.verified_snapshots,
        r.pinned_snapshots,
        r.audit_chain_valid,
        r.audit_entries_verified
    )
}
