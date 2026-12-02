//! Schema drift diff between consecutive PostgreSQL SQL dumps (P2-06).

use std::collections::BTreeSet;

/// Summary of DDL changes detected between two consecutive SQL backups.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SchemaDriftReport {
    /// DDL objects present in the new dump but not the previous dump.
    pub added: Vec<String>,
    /// DDL objects present in the previous dump but removed in the new dump.
    pub removed: Vec<String>,
}

impl SchemaDriftReport {
    /// Returns `true` if any schema drift was detected.
    pub fn has_drift(&self) -> bool {
        !self.added.is_empty() || !self.removed.is_empty()
    }
}

/// Extracts normalized DDL object signatures (`CREATE TABLE`, `CREATE INDEX`, `CREATE EXTENSION`)
/// from a plain SQL dump and computes added/removed objects.
pub fn diff_pg_sql_schemas(previous_sql: &str, current_sql: &str) -> SchemaDriftReport {
    let old_set = extract_ddl_signatures(previous_sql);
    let new_set = extract_ddl_signatures(current_sql);

    let added = new_set.difference(&old_set).cloned().collect();
    let removed = old_set.difference(&new_set).cloned().collect();
    SchemaDriftReport { added, removed }
}

fn extract_ddl_signatures(sql: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    for line in sql.lines() {
        let trimmed = line.trim();
        let upper = trimmed.to_ascii_uppercase();
        if upper.starts_with("CREATE TABLE ")
            || upper.starts_with("CREATE UNIQUE INDEX ")
            || upper.starts_with("CREATE INDEX ")
            || upper.starts_with("CREATE EXTENSION ")
        {
            let sig = trimmed.trim_end_matches(['(', '{', ';', ' ']).to_string();
            set.insert(sig);
        }
    }
    set
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_added_and_removed_tables_and_indexes() {
        let old_sql =
            "CREATE TABLE public.users (\n);\nCREATE INDEX idx_old ON public.users (id);\n";
        let new_sql = "CREATE TABLE public.users (\n);\nCREATE TABLE public.ledger (\n);\n";
        let diff = diff_pg_sql_schemas(old_sql, new_sql);
        assert!(diff.has_drift());
        assert_eq!(diff.added, vec!["CREATE TABLE public.ledger"]);
        assert_eq!(
            diff.removed,
            vec!["CREATE INDEX idx_old ON public.users (id)"]
        );
    }
}
