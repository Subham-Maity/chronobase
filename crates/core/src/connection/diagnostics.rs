//! URL diagnostics for connection poolers, strict TLS, and tool version mismatches (P2-12, P2-14).

use crate::connection::DbKind;

/// Advisory warnings detected from a database connection URL.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectionDiagnostics {
    /// True if the URL appears to target a PgBouncer/Supavisor transaction pooler.
    pub is_pooler: bool,
    /// True if strict TLS (`sslmode=verify-full` or `tls=true`) is active.
    pub strict_tls: bool,
    /// Actionable warnings for the operator.
    pub warnings: Vec<String>,
}

/// Inspects a PostgreSQL or MongoDB URL for pooler ports/hosts and TLS strictness.
pub fn inspect_connection_url(db_type: DbKind, url: &str) -> ConnectionDiagnostics {
    let lower = url.to_ascii_lowercase();
    let mut diag = ConnectionDiagnostics::default();

    match db_type {
        DbKind::Postgres => {
            if lower.contains(":6432")
                || lower.contains(":6543")
                || lower.contains("pooler.supabase.com")
                || lower.contains("pgbouncer")
            {
                diag.is_pooler = true;
                diag.warnings.push(
                    "Transaction pooler detected (port 6432/6543 or pooler host). Use the direct database port (5432) for reliable pg_dump backups."
                        .into(),
                );
            }
            if lower.contains("sslmode=verify-full") {
                diag.strict_tls = true;
            } else if !lower.contains("localhost") && !lower.contains("127.0.0.1") {
                diag.warnings.push(
                    "Consider appending ?sslmode=verify-full for strict TLS certificate verification on remote PostgreSQL hosts."
                        .into(),
                );
            }
        }
        DbKind::Mongodb => {
            if lower.contains("tls=true")
                || lower.contains("ssl=true")
                || lower.starts_with("mongodb+srv://")
            {
                diag.strict_tls = true;
            }
        }
        DbKind::Mysql => {
            if lower.contains("ssl-mode=verify_identity") || lower.contains("sslmode=verify-full") {
                diag.strict_tls = true;
            }
        }
        DbKind::Sqlite => {
            diag.strict_tls = true;
        }
        DbKind::Redis => {
            if lower.starts_with("rediss://") {
                diag.strict_tls = true;
            }
        }
    }

    diag
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_pgbouncer_pooler_and_strict_tls() {
        let d = inspect_connection_url(
            DbKind::Postgres,
            "postgresql://u:p@aws-0.pooler.supabase.com:6543/postgres",
        );
        assert!(d.is_pooler);
        assert!(!d.strict_tls);
        assert!(!d.warnings.is_empty());

        let d2 = inspect_connection_url(
            DbKind::Postgres,
            "postgresql://u:p@db.example.com:5432/prod?sslmode=verify-full",
        );
        assert!(!d2.is_pooler);
        assert!(d2.strict_tls);
    }
}
