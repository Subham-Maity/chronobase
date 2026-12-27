//! Data model for in-flight and recently finished operations.

use serde::Serialize;

/// Category of a tracked, user-visible operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum OpKind {
    Backup,
    Restore,
    Copy,
    Sync,
    DbSync,
    Drill,
    Wipe,
    Scrub,
    Retention,
    VpsPull,
    Import,
    Preflight,
    Wal,
    Replication,
    Tools,
    Settings,
}

/// Current lifecycle state of a tracked operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum OpState {
    Running,
    Succeeded,
    Failed,
}

/// A point-in-time view of one tracked operation, running or recently finished.
#[derive(Debug, Clone, Serialize)]
pub struct OpSnapshot {
    pub id: u64,
    pub key: String,
    pub kind: OpKind,
    pub label: String,
    pub stage: String,
    pub percent: Option<u8>,
    pub state: OpState,
    pub error: Option<String>,
    pub started_at: String,
    pub elapsed_ms: u64,
}
