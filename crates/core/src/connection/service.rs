//! Business logic for managing database connections.

use std::sync::Arc;

use url::Url;

use crate::connection::{
    Connection, ConnectionError, ConnectionRepository, CreateConnectionInput, DbKind,
    UpdateConnectionInput,
};

/// Service interface for connection CRUD and group queries.
pub trait ConnectionService: Send + Sync {
    /// Lists connections sorted by group and name, optionally filtered by group and type.
    fn list_filtered(
        &self,
        group: Option<&str>,
        db_type: Option<DbKind>,
    ) -> Result<Vec<Connection>, ConnectionError>;

    /// Finds a single connection by ID.
    fn get(&self, id: u64) -> Result<Connection, ConnectionError>;

    /// Lists all distinct group names sorted alphabetically.
    fn list_groups(&self) -> Result<Vec<String>, ConnectionError>;

    /// Validates and creates a new connection.
    fn create(&self, input: CreateConnectionInput) -> Result<Connection, ConnectionError>;

    /// Validates and updates an existing connection.
    fn update(&self, id: u64, input: UpdateConnectionInput) -> Result<Connection, ConnectionError>;

    /// Deletes a connection by ID (existing backup files on disk are kept).
    fn delete(&self, id: u64) -> Result<(), ConnectionError>;
}

/// Default [`ConnectionService`] backed by a [`ConnectionRepository`].
pub struct DefaultConnectionService {
    repo: Arc<dyn ConnectionRepository>,
}

impl DefaultConnectionService {
    /// Creates a new service using the given repository.
    pub fn new(repo: Arc<dyn ConnectionRepository>) -> Self {
        Self { repo }
    }
}

fn validate_connection_fields(
    name: &str,
    db_type: DbKind,
    url_raw: &str,
) -> Result<(), ConnectionError> {
    if name.trim().is_empty() {
        return Err(ConnectionError::Validation(
            "Connection name is required".to_string(),
        ));
    }
    let trimmed_url = url_raw.trim();
    if trimmed_url.is_empty() {
        return Err(ConnectionError::Validation(
            "Connection URL is required".to_string(),
        ));
    }

    let parsed = Url::parse(trimmed_url).map_err(|_| {
        ConnectionError::Validation("Connection URL is not a valid URL".to_string())
    })?;

    let scheme = parsed.scheme();
    match db_type {
        DbKind::Postgres if scheme != "postgres" && scheme != "postgresql" => {
            return Err(ConnectionError::Validation(
                "PostgreSQL URL must start with postgres:// or postgresql://".to_string(),
            ));
        }
        DbKind::Mongodb if scheme != "mongodb" && scheme != "mongodb+srv" => {
            return Err(ConnectionError::Validation(
                "MongoDB URL must start with mongodb:// or mongodb+srv://".to_string(),
            ));
        }
        DbKind::Mysql if scheme != "mysql" && scheme != "mariadb" => {
            return Err(ConnectionError::Validation(
                "MySQL URL must start with mysql:// or mariadb://".to_string(),
            ));
        }
        DbKind::Sqlite if scheme != "sqlite" && scheme != "file" => {
            return Err(ConnectionError::Validation(
                "SQLite URL must start with sqlite:/// or file:///".to_string(),
            ));
        }
        DbKind::Redis if scheme != "redis" && scheme != "rediss" => {
            return Err(ConnectionError::Validation(
                "Redis URL must start with redis:// or rediss://".to_string(),
            ));
        }
        _ => {}
    }

    Ok(())
}

impl ConnectionService for DefaultConnectionService {
    fn list_filtered(
        &self,
        group: Option<&str>,
        db_type: Option<DbKind>,
    ) -> Result<Vec<Connection>, ConnectionError> {
        let all = self.repo.list()?;
        Ok(all
            .into_iter()
            .filter(|c| {
                group.is_none_or(|g| g.is_empty() || c.group_name == g)
                    && db_type.is_none_or(|t| c.db_type == t)
            })
            .collect())
    }

    fn get(&self, id: u64) -> Result<Connection, ConnectionError> {
        self.repo
            .find_by_id(id)?
            .ok_or(ConnectionError::NotFound(id))
    }

    fn list_groups(&self) -> Result<Vec<String>, ConnectionError> {
        self.repo.list_groups()
    }

    fn create(&self, input: CreateConnectionInput) -> Result<Connection, ConnectionError> {
        validate_connection_fields(&input.name, input.db_type, input.url.expose())?;
        self.repo.create(input)
    }

    fn update(&self, id: u64, input: UpdateConnectionInput) -> Result<Connection, ConnectionError> {
        validate_connection_fields(&input.name, input.db_type, input.url.expose())?;
        self.repo.update(id, input)
    }

    fn delete(&self, id: u64) -> Result<(), ConnectionError> {
        self.repo.delete(id)
    }
}

/// Tests connectivity to a PostgreSQL or MongoDB URL with a 10s timeout and returns
/// a concise server banner or actionable error hint (never logging secrets).
pub async fn test_connection_url(
    db_type: DbKind,
    url: &crate::secret::Secret,
    tools: &crate::tools::ToolStatus,
    data_dir: &std::path::Path,
) -> Result<String, ConnectionError> {
    validate_connection_fields("test", db_type, url.expose())?;
    let timeout = std::time::Duration::from_secs(10);
    let runner = crate::backup::TokioCommandRunner::new();
    use crate::backup::CommandRunner;

    match db_type {
        DbKind::Postgres => {
            let bin = tools.psql.clone().ok_or_else(|| {
                ConnectionError::Validation(
                    "psql not found — install PostgreSQL client tools on the Setup tab".into(),
                )
            })?;
            let (clean_url, password) = crate::secret::split_postgres_url(url.expose())
                .map_err(|e| ConnectionError::Validation(format!("Invalid PostgreSQL URL: {e}")))?;
            let mut env = Vec::new();
            if let Some(pw) = password {
                env.push(("PGPASSWORD".to_string(), pw));
            }
            let out = runner
                .run(crate::backup::CommandSpec {
                    program: bin,
                    args: vec![
                        clean_url,
                        "-t".into(),
                        "-A".into(),
                        "-c".into(),
                        "SELECT version();".into(),
                    ],
                    env,
                    timeout,
                })
                .await
                .map_err(|e| ConnectionError::Validation(e.to_string()))?;
            if out.success {
                Ok("PostgreSQL connection succeeded".to_string())
            } else {
                Err(ConnectionError::Validation(friendly_conn_error(
                    &out.stderr_tail,
                )))
            }
        }
        DbKind::Mongodb => {
            let bin = tools.mongosh.clone().ok_or_else(|| {
                ConnectionError::Validation(
                    "mongosh not found — install MongoDB Shell or Database Tools".into(),
                )
            })?;
            let script = format!(
                "const db = connect({}); printjson(db.runCommand({{ ping: 1 }}));\n",
                serde_json::to_string(url.expose()).unwrap_or_default()
            );
            let js_file = crate::backup::engine::TempSecretFile::create(
                data_dir,
                "mongosh_test",
                "js",
                &script,
            )
            .map_err(|e| ConnectionError::Validation(e.to_string()))?;
            let out = runner
                .run(crate::backup::CommandSpec {
                    program: bin,
                    args: vec![
                        "--nodb".into(),
                        "--quiet".into(),
                        "--file".into(),
                        js_file.path().to_string_lossy().into_owned(),
                    ],
                    env: Vec::new(),
                    timeout,
                })
                .await
                .map_err(|e| ConnectionError::Validation(e.to_string()))?;
            drop(js_file);
            if out.success {
                Ok("MongoDB connection succeeded".to_string())
            } else {
                Err(ConnectionError::Validation(friendly_conn_error(
                    &out.stderr_tail,
                )))
            }
        }
        DbKind::Mysql => {
            let bin = tools.mysql.clone().ok_or_else(|| {
                ConnectionError::Validation("mysql client not found in PATH".into())
            })?;
            let (args, env) = crate::backup::engine::build_mysql_conn_args(url.expose())
                .map_err(|e| ConnectionError::Validation(e.to_string()))?;
            let mut full_args = args;
            full_args.push("-e".into());
            full_args.push("SELECT 1;".into());
            let out = runner
                .run(crate::backup::CommandSpec {
                    program: bin,
                    args: full_args,
                    env,
                    timeout,
                })
                .await
                .map_err(|e| ConnectionError::Validation(e.to_string()))?;
            if out.success {
                Ok("MySQL connection succeeded".to_string())
            } else {
                Err(ConnectionError::Validation(friendly_conn_error(
                    &out.stderr_tail,
                )))
            }
        }
        DbKind::Sqlite => {
            let path = crate::backup::engine::sqlite_path_from_url(url.expose())
                .map_err(|e| ConnectionError::Validation(e.to_string()))?;
            if path.exists() {
                Ok(format!("SQLite file reachable: {}", path.display()))
            } else {
                Err(ConnectionError::Validation(format!(
                    "SQLite database file not found: {}",
                    path.display()
                )))
            }
        }
        DbKind::Redis => {
            let bin = tools
                .redis_cli
                .clone()
                .ok_or_else(|| ConnectionError::Validation("redis-cli not found in PATH".into()))?;
            let out = runner
                .run(crate::backup::CommandSpec {
                    program: bin,
                    args: vec!["-u".into(), url.expose().to_string(), "PING".into()],
                    env: Vec::new(),
                    timeout,
                })
                .await
                .map_err(|e| ConnectionError::Validation(e.to_string()))?;
            if out.success {
                Ok("Redis PING succeeded".to_string())
            } else {
                Err(ConnectionError::Validation(friendly_conn_error(
                    &out.stderr_tail,
                )))
            }
        }
    }
}

fn friendly_conn_error(stderr: &str) -> String {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("password authentication failed") || lower.contains("authentication failed") {
        format!("Authentication failed — verify username & password ({stderr})")
    } else if lower.contains("ssl") || lower.contains("pg_hba.conf") {
        format!("TLS/SSL required — try appending ?sslmode=require ({stderr})")
    } else if lower.contains("connection refused") || lower.contains("timed out") {
        format!("Host unreachable or port blocked — check firewall/host/port ({stderr})")
    } else if lower.contains("could not translate host name") || lower.contains("enotfound") {
        format!("DNS lookup failed — verify hostname ({stderr})")
    } else if stderr.trim().is_empty() {
        "Connection check failed".to_string()
    } else {
        stderr.trim().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::Secret;
    use crate::store::JsonStore;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("chronobase_conn_{label}_{nanos}"));
        fs::create_dir_all(&dir).expect("create temp");
        dir
    }

    #[test]
    fn crud_and_validation_work() {
        let dir = temp_dir("crud");
        let store = Arc::new(JsonStore::open(dir.clone()).expect("open"));
        let repo = Arc::new(crate::connection::StoreConnectionRepository::new(
            Arc::clone(&store),
        ));
        let svc = DefaultConnectionService::new(repo);

        // Invalid scheme rejected
        let bad = svc.create(CreateConnectionInput {
            name: "Bad".into(),
            group_name: "".into(),
            db_type: DbKind::Postgres,
            url: Secret::new("mongodb://localhost:27017/db"),
            notes: "".into(),
            retention: None,
            backup_timeout_secs: None,
            pg_format: Default::default(),
            pg_jobs: None,
            include_globals: false,
        });
        assert!(matches!(bad, Err(ConnectionError::Validation(_))));

        let created = svc
            .create(CreateConnectionInput {
                name: "Prod".into(),
                group_name: "".into(),
                db_type: DbKind::Postgres,
                url: Secret::new("postgresql://user:pass@localhost:5432/db"),
                notes: "main".into(),
                retention: None,
                backup_timeout_secs: None,
                pg_format: Default::default(),
                pg_jobs: None,
                include_globals: false,
            })
            .expect("create");
        assert_eq!(created.group_name, "Default");
        assert_eq!(svc.list_filtered(None, None).expect("list").len(), 1);

        svc.delete(created.id).expect("delete");
        assert!(svc.list_filtered(None, None).expect("list").is_empty());

        drop(store);
        let _ = fs::remove_dir_all(&dir);
    }
}
