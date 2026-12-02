//! Domain models for automated restore drills and post-restore assertions.

use serde::{Deserialize, Serialize};

/// A user-defined SQL or Mongo assertion executed after a restore drill.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrillAssertion {
    /// Human-readable assertion label (e.g., `"ledger_balanced"`).
    pub name: String,
    /// SQL query (for Postgres `psql -t -A -c`) or `mongosh --eval` expression.
    pub query: String,
    /// Expected trimmed stdout string (e.g., `"0"` or `"true"`).
    pub expected: String,
}

/// Outcome of a single post-restore assertion.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrillAssertionOutcome {
    /// Assertion name.
    pub name: String,
    /// Whether actual output matched `expected`.
    pub passed: bool,
    /// Actual trimmed output or error.
    pub actual: String,
    /// Expected output.
    pub expected: String,
}

/// Result of a restore drill or sandbox preview run (with RTO duration).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrillResult {
    /// Backup ID tested.
    pub backup_id: u64,
    /// Overall pass/fail across restore + all assertions.
    pub passed: bool,
    /// Recovery time objective (RTO) measured in milliseconds.
    pub duration_ms: u64,
    /// Individual assertion outcomes.
    pub assertions: Vec<DrillAssertionOutcome>,
    /// Error message if restore itself failed.
    pub error: Option<String>,
}

