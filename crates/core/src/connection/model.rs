//! Domain models for database connections.

use serde::{Deserialize, Serialize};

use crate::connection::tunnel::SshTunnelConfig;
use crate::retention::RetentionPolicy;
use crate::secret::Secret;

/// PostgreSQL dump output format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PgBackupFormat {
    /// Plain SQL script (`psql` restore).
    #[default]
    PlainSql,
    /// PostgreSQL custom archive (`-Fc`, supports parallel `pg_restore` and `--list` verification).
    Custom,
    /// PostgreSQL directory archive (`-Fd -j N`, supports parallel dump & restore).
    Directory,
}

impl PgBackupFormat {
    /// Returns `"plain_sql"`, `"custom"`, or `"directory"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PlainSql => "plain_sql",
            Self::Custom => "custom",
            Self::Directory => "directory",
        }
    }
}

/// Supported database engines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DbKind {
    /// PostgreSQL database (`pg_dump` / `psql`).
    Postgres,
    /// MongoDB database (`mongodump` / `mongorestore` / `mongosh`).
    Mongodb,
    /// MySQL / MariaDB database (`mysqldump` / `mysql`).
    Mysql,
    /// SQLite / libSQL database (`sqlite3` `.backup`).
    Sqlite,
    /// Redis / Valkey database (`redis-cli --rdb`).
    Redis,
}

impl DbKind {
    /// Returns the human-readable label for UI display.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Postgres => "PostgreSQL",
            Self::Mongodb => "MongoDB",
            Self::Mysql => "MySQL",
            Self::Sqlite => "SQLite",
            Self::Redis => "Redis",
        }
    }

    /// Returns the short lowercase identifier (`"postgres"`, `"mongodb"`, `"mysql"`, `"sqlite"`, `"redis"`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Postgres => "postgres",
            Self::Mongodb => "mongodb",
            Self::Mysql => "mysql",
            Self::Sqlite => "sqlite",
            Self::Redis => "redis",
        }
    }
}

/// A saved database connection entry (matches ChronoBase v1 JSON schema).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Connection {
    /// Auto-incremented unique identifier.
    pub id: u64,
    /// User-friendly display name.
    pub name: String,
    /// Logical group name (defaults to `"Default"`).
    pub group_name: String,
    /// Database engine kind.
    #[serde(rename = "type")]
    pub db_type: DbKind,
    /// Connection URI wrapped in `Secret` so it is never printed in logs.
    pub url: Secret,
    /// Optional user notes.
    #[serde(default)]
    pub notes: String,
    /// Creation timestamp (`YYYY-MM-DD HH:MM:SS` local time, matching v1).
    pub created_at: String,
    /// Optional per-connection backup retention override (`None` = use global policy).
    #[serde(default)]
    pub retention: Option<RetentionPolicy>,
    /// Optional per-connection backup/restore timeout in seconds (`None` = default 3600s).
    #[serde(default)]
    pub backup_timeout_secs: Option<u64>,
    /// PostgreSQL dump format (`PlainSql`, `Custom` `-Fc`, or `Directory` `-Fd`).
    #[serde(default)]
    pub pg_format: PgBackupFormat,
    /// Parallel worker count for `-Fd` directory dumps/restores (`None` = default).
    #[serde(default)]
    pub pg_jobs: Option<u32>,
    /// Also capture cluster roles/tablespaces via `pg_dumpall --globals-only`.
    #[serde(default)]
    pub include_globals: bool,
    /// Optional read-replica URL preferred for dumps (primary `url` is still used for restores).
    #[serde(default)]
    pub read_replica_url: Option<Secret>,
    /// Optional custom CA bundle path for strict TLS (`PGSSLROOTCERT`).
    #[serde(default)]
    pub tls_ca_cert: Option<String>,
    /// Pass `--oplog` to `mongodump` and `--oplogReplay` to `mongorestore` (replica sets).
    #[serde(default)]
    pub mongo_oplog: bool,
    /// Optional SSH bastion tunnel configuration for private databases.
    #[serde(default)]
    pub ssh_tunnel: Option<SshTunnelConfig>,
    /// Team workspace environment tag (e.g., `"prod"`, `"staging"`, `"dev"`).
    #[serde(default)]
    pub environment: Option<String>,
    /// Data residency guardrail region (e.g., `"EU"`, `"IN-FINANCE"`, `"US"`).
    #[serde(default)]
    pub residency_region: Option<String>,
}

/// Input payload for creating a new connection.
#[derive(Debug, Clone)]
pub struct CreateConnectionInput {
    /// Display name (required, non-empty).
    pub name: String,
    /// Group name (defaults to `"Default"` if blank).
    pub group_name: String,
    /// Database engine kind.
    pub db_type: DbKind,
    /// Connection URI.
    pub url: Secret,
    /// Optional notes.
    pub notes: String,
    /// Optional per-connection retention override.
    pub retention: Option<RetentionPolicy>,
    /// Optional per-connection timeout in seconds.
    pub backup_timeout_secs: Option<u64>,
    /// PostgreSQL dump format (`PlainSql`, `Custom`, `Directory`).
    pub pg_format: PgBackupFormat,
    /// Optional parallel jobs (`-j`) for `pg_dump -Fd` / `pg_restore`.
    pub pg_jobs: Option<u32>,
    /// Also capture cluster roles/tablespaces via `pg_dumpall --globals-only`.
    pub include_globals: bool,
}

/// Input payload for updating an existing connection.
#[derive(Debug, Clone)]
pub struct UpdateConnectionInput {
    /// Updated display name (required, non-empty).
    pub name: String,
    /// Updated group name (defaults to `"Default"` if blank).
    pub group_name: String,
    /// Updated database engine kind.
    pub db_type: DbKind,
    /// Updated connection URI.
    pub url: Secret,
    /// Updated notes.
    pub notes: String,
    /// Optional per-connection retention override.
    pub retention: Option<RetentionPolicy>,
    /// Optional per-connection timeout in seconds.
    pub backup_timeout_secs: Option<u64>,
    /// PostgreSQL dump format (`PlainSql`, `Custom`, `Directory`).
    pub pg_format: PgBackupFormat,
    /// Optional parallel jobs (`-j`) for `pg_dump -Fd` / `pg_restore`.
    pub pg_jobs: Option<u32>,
    /// Also capture cluster roles/tablespaces via `pg_dumpall --globals-only`.
    pub include_globals: bool,
}
