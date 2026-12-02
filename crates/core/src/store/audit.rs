//! Append-only NDJSON audit ledger under `<data_dir>/logs/audit.jsonl` (P2-11).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use serde::Serialize;

use crate::store::local_timestamp;

#[derive(Serialize)]
struct AuditRecord<'a> {
    timestamp: String,
    event: &'a str,
    detail: &'a str,
}

/// Appends an immutable audit event line to `<data_dir>/logs/audit.jsonl`.
pub fn append_audit_event(data_dir: &Path, event: &str, detail: &str) {
    let logs_dir = data_dir.join("logs");
    if fs::create_dir_all(&logs_dir).is_err() {
        return;
    }
    let path = logs_dir.join("audit.jsonl");
    let rec = AuditRecord {
        timestamp: local_timestamp(),
        event,
        detail,
    };
    let Ok(line) = serde_json::to_string(&rec) else {
        return;
    };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{line}");
    }
}

