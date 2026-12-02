//! Portable secret-free config export and `.env` database URL importer (P3-25, P3-26).

use serde::Serialize;

use crate::connection::DbKind;
use crate::retention::RetentionPolicy;
use crate::schedule::Schedule;
use crate::store::JsonStore;

/// Secret-free connection summary for portable export.
#[derive(Debug, Clone, Serialize)]
pub struct ExportedConnection {
    /// Connection display name.
    pub name: String,
    /// Group name.
    pub group_name: String,
    /// Engine kind.
    pub db_type: DbKind,
    /// Masked URL (password replaced with `***`).
    pub masked_url: String,
    /// Notes.
    pub notes: String,
}

/// Secret-free portable configuration bundle.
#[derive(Debug, Clone, Serialize)]
pub struct ExportedConfig {
    /// Connections with masked credentials.
    pub connections: Vec<ExportedConnection>,
    /// Configured schedules.
    pub schedules: Vec<Schedule>,
    /// Global retention policy.
    pub retention: RetentionPolicy,
}

/// Exports connections (with passwords masked), schedules, and retention policy as JSON.
pub fn export_sanitized_config(store: &JsonStore) -> Result<String, serde_json::Error> {
    let data = store.read_with(|d| ExportedConfig {
        connections: d
            .connections
            .iter()
            .map(|c| ExportedConnection {
                name: c.name.clone(),
                group_name: c.group_name.clone(),
                db_type: c.db_type,
                masked_url: c.url.masked(),
                notes: c.notes.clone(),
            })
            .collect(),
        schedules: d.schedules.clone(),
        retention: d.settings.retention.clone(),
    });
    serde_json::to_string_pretty(&data)
}

/// Discovered database entry parsed from a `.env` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredEnvDb {
    /// Env variable name (e.g., `DATABASE_URL`).
    pub var_name: String,
    /// Inferred database engine.
    pub db_type: DbKind,
    /// Raw URL value.
    pub url: String,
}

/// Extracts database URLs (`postgres://`, `mongodb://`, `mysql://`, `sqlite://`, `redis://`) from `.env` text.
pub fn parse_env_database_urls(env_text: &str) -> Vec<DiscoveredEnvDb> {
    let mut found = Vec::new();
    for line in env_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim().strip_prefix("export ").unwrap_or(k.trim()).trim();
        let val = v.trim().trim_matches('"').trim_matches('\'').trim();
        let lower = val.to_ascii_lowercase();
        let db_type = if lower.starts_with("postgres://") || lower.starts_with("postgresql://") {
            Some(DbKind::Postgres)
        } else if lower.starts_with("mongodb://") || lower.starts_with("mongodb+srv://") {
            Some(DbKind::Mongodb)
        } else if lower.starts_with("mysql://") || lower.starts_with("mariadb://") {
            Some(DbKind::Mysql)
        } else if lower.starts_with("sqlite://") || lower.starts_with("file:///") {
            Some(DbKind::Sqlite)
        } else if lower.starts_with("redis://") || lower.starts_with("rediss://") {
            Some(DbKind::Redis)
        } else {
            None
        };
        if let Some(kind) = db_type {
            found.push(DiscoveredEnvDb {
                var_name: key.to_string(),
                db_type: kind,
                url: val.to_string(),
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_env_database_urls_across_engines() {
        let sample = r#"
# App env
DATABASE_URL="postgresql://u:p@localhost:5432/app"
MONGO_URI='mongodb+srv://u:p@cluster.mongodb.net/db'
REDIS_URL=rediss://default:pw@cache.local:6379
PORT=3000
"#;
        let parsed = parse_env_database_urls(sample);
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].db_type, DbKind::Postgres);
        assert_eq!(parsed[1].db_type, DbKind::Mongodb);
        assert_eq!(parsed[2].db_type, DbKind::Redis);
    }
}
