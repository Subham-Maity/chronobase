//! Tamper-evident hash-chained NDJSON audit ledger under `<data_dir>/logs/audit.jsonl` (P4-05).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::bridge::crypto::hex_encode;
use crate::store::local_timestamp;

const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// Single hash-chained entry in `logs/audit.jsonl`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditRecord {
    /// Local timestamp (`YYYY-MM-DD HH:MM:SS`).
    pub timestamp: String,
    /// Event identifier (e.g., `"backup"`, `"pin_backup"`, `"forensic_freeze"`).
    pub event: String,
    /// Event detail string (credentials must never be included).
    pub detail: String,
    /// SHA-256 hex digest of the previous entry (or 64 zeros for genesis).
    #[serde(default)]
    pub prev_hash: String,
    /// SHA-256 hex digest of `prev_hash | timestamp | event | detail`.
    #[serde(default)]
    pub hash: String,
}

fn compute_entry_hash(prev_hash: &str, timestamp: &str, event: &str, detail: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(prev_hash.as_bytes());
    hasher.update(b"|");
    hasher.update(timestamp.as_bytes());
    hasher.update(b"|");
    hasher.update(event.as_bytes());
    hasher.update(b"|");
    hasher.update(detail.as_bytes());
    hex_encode(&hasher.finalize())
}

fn read_last_hash(path: &Path) -> String {
    let Ok(raw) = fs::read_to_string(path) else {
        return GENESIS_HASH.to_string();
    };
    for line in raw.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(rec) = serde_json::from_str::<AuditRecord>(trimmed)
            && !rec.hash.is_empty()
        {
            return rec.hash;
        }
        break;
    }
    GENESIS_HASH.to_string()
}

/// Appends a hash-chained audit event line to `<data_dir>/logs/audit.jsonl`.
pub fn append_audit_event(data_dir: &Path, event: &str, detail: &str) {
    let logs_dir = data_dir.join("logs");
    if fs::create_dir_all(&logs_dir).is_err() {
        return;
    }
    let path = logs_dir.join("audit.jsonl");
    let prev_hash = read_last_hash(&path);
    let timestamp = local_timestamp();
    let hash = compute_entry_hash(&prev_hash, &timestamp, event, detail);
    let rec = AuditRecord {
        timestamp,
        event: event.to_string(),
        detail: detail.to_string(),
        prev_hash,
        hash,
    };
    let Ok(line) = serde_json::to_string(&rec) else {
        return;
    };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{line}");
    }
}

/// Verifies the entire hash chain in `<data_dir>/logs/audit.jsonl`.
/// Returns `Ok(count)` of verified entries, or `Err(reason)` on tampering.
pub fn verify_audit_log_chain(data_dir: &Path) -> Result<usize, String> {
    let path = data_dir.join("logs").join("audit.jsonl");
    if !path.exists() {
        return Ok(0);
    }
    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut expected_prev = GENESIS_HASH.to_string();
    let mut count = 0usize;
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let rec: AuditRecord = serde_json::from_str(trimmed)
            .map_err(|e| format!("Corrupt audit line {}: {e}", idx + 1))?;
        if rec.prev_hash != expected_prev {
            return Err(format!(
                "Audit chain broken at line {}: prev_hash mismatch",
                idx + 1
            ));
        }
        let expected_hash =
            compute_entry_hash(&rec.prev_hash, &rec.timestamp, &rec.event, &rec.detail);
        if rec.hash != expected_hash {
            return Err(format!(
                "Audit entry tampered at line {}: hash mismatch",
                idx + 1
            ));
        }
        expected_prev = rec.hash;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn hash_chain_verifies_and_detects_tampering() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("chronobase_audit_test_{nanos}"));
        fs::create_dir_all(&dir).expect("mkdir");

        append_audit_event(&dir, "backup", "id=1");
        append_audit_event(&dir, "pin_backup", "id=1");
        assert_eq!(verify_audit_log_chain(&dir).expect("valid chain"), 2);

        // Tamper with line 1
        let p = dir.join("logs").join("audit.jsonl");
        let tampered = fs::read_to_string(&p)
            .expect("read")
            .replace("id=1", "id=999");
        fs::write(&p, tampered).expect("write");
        assert!(verify_audit_log_chain(&dir).is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
