//! Business logic for backup execution, restore, database wipe, and snapshot deletion.

use std::collections::HashMap;
use std::fs;
use std::future::Future;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use chrono::Local;
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use tokio::sync::Mutex;

use crate::backup::anomaly::detect_size_anomaly;
use crate::backup::engine::{
    CommandRunner, CommandSpec, TempSecretFile, build_mongodump_spec, build_mongorestore_spec,
    build_mysql_conn_args, build_mysqldump_spec, build_pg_dump_spec_formatted,
    build_pg_dumpall_globals_spec, build_pg_restore_partial_spec, build_pg_restore_spec,
    build_pg_restore_verify_spec, build_psql_restore_spec, build_psql_wipe_spec,
    build_redis_rdb_spec, build_sqlite_backup_spec, is_config_flag_unsupported,
    sqlite_path_from_url,
};
use crate::backup::manifest::{
    BackupManifest, compute_path_sha256, manifest_path_for, verify_manifest_if_present,
    write_manifest,
};
use crate::backup::{
    BackupEntry, BackupError, BackupRepository, BackupRunResult, BackupSourceKind, BackupStatus,
    RecordBackupInput, RestoreTarget,
};
use crate::connection::{
    Connection, ConnectionRepository, DbKind, PgBackupFormat, SshTunnelGuard,
    rewrite_url_for_local_tunnel,
};
use crate::constant::{BACKUP_TIMEOUT, WIPE_TIMEOUT};
use crate::offsite;
use crate::ops::{OpHandle, OpKind, OperationHub};
use crate::platform;
use crate::security::{
    decrypt_cbenc_to_file, default_secret_vault, encrypt_file_to_cbenc, get_or_init_master_key,
    pack_dir_to_cbenc, unpack_cbenc_to_dir,
};
use crate::slug::slugify;
use crate::store::{AppSettings, JsonStore};
use crate::tools::ToolDiscovery;

/// Service interface for backups, restores, wipes, and history queries.
pub trait BackupService: Send + Sync {
    /// Lists backup history filtered by optional group, type, and status.
    fn list_filtered(
        &self,
        group: Option<&str>,
        db_type: Option<DbKind>,
        status: Option<BackupStatus>,
    ) -> Result<Vec<BackupEntry>, BackupError>;

    /// Runs a backup for a single connection ID, always recording success or failure.
    fn backup_connection(
        &self,
        connection_id: u64,
    ) -> Pin<Box<dyn Future<Output = Result<BackupRunResult, BackupError>> + Send + '_>>;

    /// Runs backups sequentially for all connections in `group_name` (or `"All"`).
    fn backup_group(
        &self,
        group_name: &str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<BackupRunResult>, BackupError>> + Send + '_>>;

    /// Restores a snapshot to the same database or a different target URL.
    fn restore(
        &self,
        backup_id: u64,
        target: RestoreTarget,
    ) -> Pin<Box<dyn Future<Output = Result<(), BackupError>> + Send + '_>>;

    /// Wipes all tables/collections inside the target connection's database.
    fn wipe_database(
        &self,
        connection_id: u64,
    ) -> Pin<Box<dyn Future<Output = Result<(), BackupError>> + Send + '_>>;

    /// Deletes a backup record and its artifact on disk (after path-containment check).
    fn delete_backup(&self, backup_id: u64) -> Result<(), BackupError>;

    /// Sets or clears the legal-hold `pinned` flag on a snapshot.
    fn set_pinned(&self, backup_id: u64, pinned: bool) -> Result<BackupEntry, BackupError>;

    /// Forensic freeze ("I'm hacked"): blocks all deletes/retention, snapshots all connections,
    /// and marks the resulting snapshots as pinned forensic evidence.
    fn forensic_freeze(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<BackupRunResult>, BackupError>> + Send + '_>>;

    /// Opens the OS file manager highlighting the snapshot artifact on disk
    /// (enforces canonical `backups/` path containment).
    fn reveal_backup(&self, backup_id: u64) -> Result<(), BackupError>;
}

/// Default [`BackupService`] wiring repositories, [`ToolDiscovery`], and [`CommandRunner`].
#[derive(Clone)]
pub struct DefaultBackupService {
    store: Arc<JsonStore>,
    conn_repo: Arc<dyn ConnectionRepository>,
    backup_repo: Arc<dyn BackupRepository>,
    tools: Arc<dyn ToolDiscovery>,
    runner: Arc<dyn CommandRunner>,
    snapshot_op_lock: Arc<Mutex<()>>,
    conn_locks: Arc<std::sync::Mutex<HashMap<u64, Arc<Mutex<()>>>>>,
    ops: Arc<OperationHub>,
}

impl DefaultBackupService {
    /// Creates a new [`DefaultBackupService`].
    pub fn new(
        store: Arc<JsonStore>,
        conn_repo: Arc<dyn ConnectionRepository>,
        backup_repo: Arc<dyn BackupRepository>,
        tools: Arc<dyn ToolDiscovery>,
        runner: Arc<dyn CommandRunner>,
    ) -> Self {
        Self {
            store,
            conn_repo,
            backup_repo,
            tools,
            runner,
            snapshot_op_lock: Arc::new(Mutex::new(())),
            conn_locks: Arc::new(std::sync::Mutex::new(HashMap::new())),
            ops: OperationHub::new(),
        }
    }

    fn conn_lock(&self, connection_id: u64) -> Arc<Mutex<()>> {
        let mut guard = match self.conn_locks.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        Arc::clone(
            guard
                .entry(connection_id)
                .or_insert_with(|| Arc::new(Mutex::new(()))),
        )
    }

    /// Shares an external [`Mutex`] to serialize snapshot restore/migration with retention cleanup.
    pub fn with_snapshot_lock(mut self, snapshot_op_lock: Arc<Mutex<()>>) -> Self {
        self.snapshot_op_lock = snapshot_op_lock;
        self
    }

    /// Shares the app's single [`OperationHub`] so backup/restore progress reaches the UI.
    pub fn with_ops(mut self, ops: Arc<OperationHub>) -> Self {
        self.ops = ops;
        self
    }

    async fn run_backup_for_conn(
        &self,
        conn: &Connection,
        op: Option<&OpHandle>,
    ) -> BackupRunResult {
        // B-07: serialize concurrent backup attempts for the same connection ID.
        let conn_mutex = self.conn_lock(conn.id);
        let _conn_guard = conn_mutex.lock().await;
        // Hold an OS sleep-inhibitor for the duration of the backup.
        let _sleep_guard = platform::SleepInhibitorGuard::acquire();
        if let Some(op) = op {
            op.stage("Checking disk space");
        }

        let settings = self.store.read_with(|d| d.settings.clone());
        let mut run_log = Vec::new();
        run_log.push(format!(
            "[{}] Starting backup for '{}' ({})",
            crate::store::local_timestamp(),
            conn.name,
            conn.db_type.as_str()
        ));

        // Disk-space preflight check before invoking dump tools.
        if settings.min_free_disk_mb > 0 {
            let min_bytes = settings.min_free_disk_mb.saturating_mul(1024 * 1024);
            if let Some(avail) = platform::available_disk_bytes(self.store.backups_dir())
                && avail < min_bytes
            {
                let msg = format!(
                    "Insufficient free disk space: {} MB available, {} MB required",
                    avail / (1024 * 1024),
                    settings.min_free_disk_mb
                );
                run_log.push(format!("ERROR: {msg}"));
                let log_file = write_run_log(self.store.data_dir(), conn.id, &run_log);
                let entry = self
                    .backup_repo
                    .record(RecordBackupInput {
                        connection_id: conn.id,
                        connection_name: conn.name.clone(),
                        group_name: conn.group_name.clone(),
                        db_type: conn.db_type,
                        source_kind: BackupSourceKind::Direct,
                        file_path: String::new(),
                        file_size: 0,
                        status: BackupStatus::Failed,
                        error_msg: Some(msg),
                        encrypted: false,
                        compressed: false,
                        verified: false,
                        log_file,
                    })
                    .unwrap_or_else(|e| failed_placeholder(conn, e.to_string()));
                let _ = self.store.flush_now();
                return BackupRunResult {
                    connection_id: conn.id,
                    connection_name: conn.name.clone(),
                    entry,
                };
            }
        }

        match self.execute_backup(conn, &settings, &mut run_log, op).await {
            Ok(outcome) => {
                run_log.push(format!(
                    "SUCCESS: {} ({} bytes, encrypted={}, compressed={}, verified={})",
                    outcome.rel_path,
                    outcome.size,
                    outcome.encrypted,
                    outcome.compressed,
                    outcome.verified
                ));
                let log_file = write_run_log(self.store.data_dir(), conn.id, &run_log);
                let prior_history = self.backup_repo.list().unwrap_or_default();
                let anomaly = detect_size_anomaly(
                    conn.id,
                    BackupSourceKind::Direct,
                    outcome.size,
                    &prior_history,
                    settings.anomaly_drop_pct,
                );
                let entry = self
                    .backup_repo
                    .record(RecordBackupInput {
                        connection_id: conn.id,
                        connection_name: conn.name.clone(),
                        group_name: conn.group_name.clone(),
                        db_type: conn.db_type,
                        source_kind: BackupSourceKind::Direct,
                        file_path: outcome.rel_path,
                        file_size: outcome.size,
                        status: BackupStatus::Success,
                        error_msg: None,
                        encrypted: outcome.encrypted,
                        compressed: outcome.compressed,
                        verified: outcome.verified,
                        log_file,
                    })
                    .unwrap_or_else(|e| failed_placeholder(conn, e.to_string()));
                if let Some(ref warn) = anomaly {
                    tracing::warn!(connection_id = conn.id, warning = %warn.message, "backup size anomaly detected");
                    let _ = self
                        .backup_repo
                        .set_anomaly_warning(entry.id, Some(warn.message.clone()));
                    self.store.mutate_with(|d| {
                        d.settings.retention_paused_by_anomaly = true;
                    });
                }
                if let Err(err) = self.store.flush_now() {
                    tracing::warn!(error = %err, "immediate store flush after backup failed");
                }
                tracing::info!(
                    connection_id = conn.id,
                    backup_id = entry.id,
                    size = entry.file_size,
                    encrypted = entry.encrypted,
                    verified = entry.verified,
                    "backup completed"
                );
                BackupRunResult {
                    connection_id: conn.id,
                    connection_name: conn.name.clone(),
                    entry,
                }
            }
            Err(err) => {
                let msg = err.to_string();
                run_log.push(format!("ERROR: {msg}"));
                let log_file = write_run_log(self.store.data_dir(), conn.id, &run_log);
                tracing::error!(connection_id = conn.id, error = %msg, "backup failed");
                let entry = self
                    .backup_repo
                    .record(RecordBackupInput {
                        connection_id: conn.id,
                        connection_name: conn.name.clone(),
                        group_name: conn.group_name.clone(),
                        db_type: conn.db_type,
                        source_kind: BackupSourceKind::Direct,
                        file_path: String::new(),
                        file_size: 0,
                        status: BackupStatus::Failed,
                        error_msg: Some(msg),
                        encrypted: false,
                        compressed: false,
                        verified: false,
                        log_file,
                    })
                    .unwrap_or_else(|e| failed_placeholder(conn, e.to_string()));
                if let Err(err) = self.store.flush_now() {
                    tracing::warn!(error = %err, "immediate store flush after failed backup failed");
                }
                BackupRunResult {
                    connection_id: conn.id,
                    connection_name: conn.name.clone(),
                    entry,
                }
            }
        }
    }

    async fn execute_backup(
        &self,
        conn: &Connection,
        settings: &AppSettings,
        run_log: &mut Vec<String>,
        op: Option<&OpHandle>,
    ) -> Result<BackupOutcome, BackupError> {
        let group_slug = slugify(&conn.group_name);
        let name_slug = slugify(&conn.name);
        let now = Local::now();
        let date_folder = now.format("%Y-%m-%d").to_string();
        let stamp = now.format("%Y%m%d_%H%M%S").to_string();
        let base_name = format!("{name_slug}_{stamp}");
        let timeout = conn
            .backup_timeout_secs
            .filter(|&s| s > 0)
            .map(Duration::from_secs)
            .unwrap_or(BACKUP_TIMEOUT);

        let target_dir = self
            .store
            .backups_dir()
            .join(&group_slug)
            .join(&date_folder);
        fs::create_dir_all(&target_dir)?;

        let tool_status = self.tools.status().await;

        // Read-replica routing (P2-15) + optional SSH bastion tunnel (P2-13).
        let base_url = if let Some(ref replica) = conn.read_replica_url
            && !replica.is_blank()
        {
            run_log.push("Routing dump to configured read-replica".into());
            replica.expose().to_string()
        } else {
            conn.url.expose().to_string()
        };
        let mut _ssh_guard: Option<SshTunnelGuard> = None;
        let effective_url = if let Some(ref ssh) = conn.ssh_tunnel
            && ssh.enabled
        {
            let guard = SshTunnelGuard::open(ssh)
                .await
                .map_err(|e| BackupError::Validation(e.to_string()))?;
            let rewritten = rewrite_url_for_local_tunnel(&base_url, guard.local_port);
            run_log.push(format!(
                "Opened SSH bastion tunnel via {}@{}:{} -> 127.0.0.1:{}",
                ssh.user, ssh.host, ssh.port, guard.local_port
            ));
            _ssh_guard = Some(guard);
            rewritten
        } else {
            base_url
        };

        if let Some(op) = op {
            op.stage("Dumping");
        }
        let (raw_path, raw_name, is_dir, verified, globals_file) = match conn.db_type {
            DbKind::Postgres => {
                let bin = tool_status
                    .pg_dump
                    .ok_or(BackupError::ToolMissing { tool: "pg_dump" })?;
                let (artifact_name, is_dir) = match conn.pg_format {
                    PgBackupFormat::PlainSql => (format!("{base_name}.sql"), false),
                    PgBackupFormat::Custom => (format!("{base_name}.dump"), false),
                    PgBackupFormat::Directory => (base_name.clone(), true),
                };
                let part_path = target_dir.join(format!("{artifact_name}.part"));
                let mut spec = build_pg_dump_spec_formatted(
                    bin.clone(),
                    &effective_url,
                    &part_path,
                    conn.pg_format,
                    conn.pg_jobs,
                    timeout,
                )?;
                if let Some(ref ca_path) = conn.tls_ca_cert
                    && !ca_path.trim().is_empty()
                {
                    spec.env
                        .push(("PGSSLROOTCERT".to_string(), ca_path.trim().to_string()));
                    spec.env
                        .push(("PGSSLMODE".to_string(), "verify-full".to_string()));
                }
                run_log.push(format!("Running pg_dump (format={:?})", conn.pg_format));
                let out = run_with_part_ticker(op, &part_path, self.runner.run(spec)).await?;
                if !out.stderr_tail.trim().is_empty() {
                    run_log.push(format!("pg_dump stderr: {}", out.stderr_tail.trim()));
                }
                if !out.success {
                    cleanup_path(&part_path);
                    return Err(BackupError::ProcessFailed(non_empty_err(
                        out.stderr_tail,
                        "pg_dump failed",
                    )));
                }
                let size = path_size(&part_path);
                if size == 0 {
                    cleanup_path(&part_path);
                    return Err(BackupError::ProcessFailed(
                        "pg_dump exited 0 but produced an empty 0-byte artifact".to_string(),
                    ));
                }

                // Optional globals-only dump (`pg_dumpall --globals-only`).
                let mut globals_file_name = None;
                if conn.include_globals {
                    if let Some(globals_bin) = sibling_pg_tool(&bin, "pg_dumpall") {
                        let g_name = format!("{base_name}.globals.sql");
                        let globals_part = target_dir.join(format!("{g_name}.part"));
                        let globals_full = target_dir.join(&g_name);
                        let g_spec = build_pg_dumpall_globals_spec(
                            globals_bin,
                            &effective_url,
                            &globals_part,
                            timeout,
                        )?;
                        let g_out = self.runner.run(g_spec).await?;
                        if !g_out.stderr_tail.trim().is_empty() {
                            run_log
                                .push(format!("pg_dumpall stderr: {}", g_out.stderr_tail.trim()));
                        }
                        if !g_out.success {
                            cleanup_path(&globals_part);
                            cleanup_path(&part_path);
                            return Err(BackupError::ProcessFailed(non_empty_err(
                                g_out.stderr_tail,
                                "pg_dumpall --globals-only failed",
                            )));
                        }
                        fs::rename(&globals_part, &globals_full)?;
                        run_log.push(format!("Saved cluster globals: {g_name}"));
                        globals_file_name = Some(g_name);
                    } else {
                        run_log.push(
                            "WARN: pg_dumpall not found next to pg_dump; skipping globals dump"
                                .into(),
                        );
                    }
                }

                // Structural post-backup verification.
                let verified = match conn.pg_format {
                    PgBackupFormat::Custom | PgBackupFormat::Directory => {
                        if let Some(pg_restore_bin) = sibling_pg_tool(&bin, "pg_restore") {
                            let v_spec =
                                build_pg_restore_verify_spec(pg_restore_bin, &part_path, timeout);
                            let v_out = self.runner.run(v_spec).await?;
                            if !v_out.success {
                                cleanup_path(&part_path);
                                return Err(BackupError::ProcessFailed(non_empty_err(
                                    v_out.stderr_tail,
                                    "Post-backup pg_restore --list verification failed",
                                )));
                            }
                            run_log
                                .push("Verified archive structure with pg_restore --list".into());
                            true
                        } else {
                            false
                        }
                    }
                    PgBackupFormat::PlainSql => size > 0,
                };

                (
                    part_path,
                    artifact_name,
                    is_dir,
                    verified,
                    globals_file_name,
                )
            }
            DbKind::Mongodb => {
                let bin = tool_status
                    .mongodump
                    .ok_or(BackupError::ToolMissing { tool: "mongodump" })?;
                let part_dir = target_dir.join(format!("{base_name}.part"));
                let yaml_cfg = format!("uri: \"{}\"\n", escape_yaml(&effective_url));
                let cfg_file = TempSecretFile::create(
                    self.store.data_dir(),
                    "mongodump_cfg",
                    "yaml",
                    &yaml_cfg,
                )?;

                let mut spec = build_mongodump_spec(
                    bin.clone(),
                    Some(cfg_file.path()),
                    &effective_url,
                    &part_dir,
                    timeout,
                );
                if conn.mongo_oplog {
                    spec.args.push("--oplog".to_string());
                }
                run_log.push("Running mongodump".into());
                let mut out = run_with_part_ticker(op, &part_dir, self.runner.run(spec)).await?;
                if !out.success && is_config_flag_unsupported(&out.stderr_tail) {
                    tracing::warn!("mongodump rejected --config; retrying with --uri fallback");
                    let mut fallback =
                        build_mongodump_spec(bin, None, &effective_url, &part_dir, timeout);
                    if conn.mongo_oplog {
                        fallback.args.push("--oplog".to_string());
                    }
                    out = run_with_part_ticker(op, &part_dir, self.runner.run(fallback)).await?;
                }
                drop(cfg_file);
                if !out.stderr_tail.trim().is_empty() {
                    run_log.push(format!("mongodump stderr: {}", out.stderr_tail.trim()));
                }

                if !out.success {
                    cleanup_path(&part_dir);
                    return Err(BackupError::ProcessFailed(non_empty_err(
                        out.stderr_tail,
                        "mongodump failed",
                    )));
                }
                let size = path_size(&part_dir);
                if size == 0 {
                    cleanup_path(&part_dir);
                    return Err(BackupError::ProcessFailed(
                        "mongodump exited 0 but produced an empty dump directory".to_string(),
                    ));
                }
                (part_dir, base_name.clone(), true, true, None)
            }
            DbKind::Mysql => {
                let bin = tool_status
                    .mysqldump
                    .ok_or(BackupError::ToolMissing { tool: "mysqldump" })?;
                let file_name = format!("{base_name}.sql");
                let part_path = target_dir.join(format!("{file_name}.part"));
                let spec = build_mysqldump_spec(bin, &effective_url, &part_path, timeout)?;
                run_log.push("Running mysqldump".into());
                let out = run_with_part_ticker(op, &part_path, self.runner.run(spec)).await?;
                if !out.stderr_tail.trim().is_empty() {
                    run_log.push(format!("mysqldump stderr: {}", out.stderr_tail.trim()));
                }
                if !out.success {
                    cleanup_path(&part_path);
                    return Err(BackupError::ProcessFailed(non_empty_err(
                        out.stderr_tail,
                        "mysqldump failed",
                    )));
                }
                let size = path_size(&part_path);
                if size == 0 {
                    cleanup_path(&part_path);
                    return Err(BackupError::ProcessFailed(
                        "mysqldump exited 0 but produced an empty file".to_string(),
                    ));
                }
                (part_path, file_name, false, true, None)
            }
            DbKind::Sqlite => {
                let file_name = format!("{base_name}.sqlite");
                let part_path = target_dir.join(format!("{file_name}.part"));
                if let Some(bin) = tool_status.sqlite3 {
                    let spec = build_sqlite_backup_spec(bin, &effective_url, &part_path, timeout)?;
                    run_log.push("Running sqlite3 .backup".into());
                    let out = run_with_part_ticker(op, &part_path, self.runner.run(spec)).await?;
                    if !out.success {
                        cleanup_path(&part_path);
                        return Err(BackupError::ProcessFailed(non_empty_err(
                            out.stderr_tail,
                            "sqlite3 .backup failed",
                        )));
                    }
                } else {
                    let src = sqlite_path_from_url(&effective_url)?;
                    run_log.push("Copying SQLite database file directly".into());
                    fs::copy(&src, &part_path)?;
                }
                let size = path_size(&part_path);
                if size == 0 {
                    cleanup_path(&part_path);
                    return Err(BackupError::ProcessFailed(
                        "SQLite backup produced an empty 0-byte file".to_string(),
                    ));
                }
                (part_path, file_name, false, true, None)
            }
            DbKind::Redis => {
                let bin = tool_status
                    .redis_cli
                    .ok_or(BackupError::ToolMissing { tool: "redis-cli" })?;
                let file_name = format!("{base_name}.rdb");
                let part_path = target_dir.join(format!("{file_name}.part"));
                let spec = build_redis_rdb_spec(bin, &effective_url, &part_path, timeout);
                run_log.push("Running redis-cli --rdb".into());
                let out = run_with_part_ticker(op, &part_path, self.runner.run(spec)).await?;
                if !out.success {
                    cleanup_path(&part_path);
                    return Err(BackupError::ProcessFailed(non_empty_err(
                        out.stderr_tail,
                        "redis-cli --rdb failed",
                    )));
                }
                let size = path_size(&part_path);
                if size == 0 {
                    cleanup_path(&part_path);
                    return Err(BackupError::ProcessFailed(
                        "redis-cli --rdb produced an empty file".to_string(),
                    ));
                }
                (part_path, file_name, false, true, None)
            }
        };

        if let Some(op) = op {
            op.stage("Checking the dump");
        }

        // Optional encryption-at-rest (CBENC1) and/or gzip compression.
        let (final_full_path, final_name, encrypted, compressed) = if settings.encrypt_at_rest {
            if let Some(op) = op {
                op.stage("Encrypting");
            }
            let vault = default_secret_vault(self.store.data_dir());
            let (master_key, _recovery) = get_or_init_master_key(vault.as_ref())
                .map_err(|e| BackupError::Validation(format!("Key vault error: {e}")))?;
            let enc_name = format!("{raw_name}.cbenc");
            let enc_part = target_dir.join(format!("{enc_name}.part"));
            let enc_full = target_dir.join(&enc_name);
            let res = if is_dir {
                pack_dir_to_cbenc(&raw_path, &enc_part, &master_key, settings.compress_backups)
            } else {
                encrypt_file_to_cbenc(&raw_path, &enc_part, &master_key, settings.compress_backups)
            };
            cleanup_path(&raw_path);
            res.map_err(|e| {
                cleanup_path(&enc_part);
                BackupError::Validation(format!("Encryption failed: {e}"))
            })?;
            if let Ok(f) = fs::File::open(&enc_part) {
                let _ = f.sync_all();
            }
            fs::rename(&enc_part, &enc_full)?;
            run_log.push(format!("Encrypted snapshot -> {enc_name}"));
            (enc_full, enc_name, true, settings.compress_backups)
        } else if settings.compress_backups
            && !is_dir
            && conn.db_type == DbKind::Postgres
            && conn.pg_format == PgBackupFormat::PlainSql
        {
            if let Some(op) = op {
                op.stage("Compressing");
            }
            let gz_name = format!("{raw_name}.gz");
            let gz_part = target_dir.join(format!("{gz_name}.part"));
            let gz_full = target_dir.join(&gz_name);
            gzip_file(&raw_path, &gz_part).map_err(|e| {
                cleanup_path(&raw_path);
                cleanup_path(&gz_part);
                BackupError::Io(e)
            })?;
            cleanup_path(&raw_path);
            if let Ok(f) = fs::File::open(&gz_part) {
                let _ = f.sync_all();
            }
            fs::rename(&gz_part, &gz_full)?;
            run_log.push(format!("Compressed snapshot -> {gz_name}"));
            (gz_full, gz_name, false, true)
        } else {
            let full_path = target_dir.join(&raw_name);
            if !is_dir && let Ok(f) = fs::File::open(&raw_path) {
                let _ = f.sync_all();
            }
            fs::rename(&raw_path, &full_path)?;
            (full_path, raw_name, false, false)
        };

        if let Some(op) = op {
            op.stage("Saving");
        }
        let size = path_size(&final_full_path);
        let rel_path = format!("{group_slug}/{date_folder}/{final_name}");

        // Write SHA-256 integrity manifest sidecar.
        let sha256 = compute_path_sha256(&final_full_path)?;
        let format_label = match conn.db_type {
            DbKind::Postgres => match conn.pg_format {
                PgBackupFormat::PlainSql => "plain_sql",
                PgBackupFormat::Custom => "custom",
                PgBackupFormat::Directory => "directory",
            },
            DbKind::Mongodb => "bson",
            DbKind::Mysql => "mysql_sql",
            DbKind::Sqlite => "sqlite",
            DbKind::Redis => "redis_rdb",
        };
        let manifest = BackupManifest {
            version: 1,
            db_type: conn.db_type,
            format: format_label.to_string(),
            sha256,
            size_bytes: size,
            encrypted,
            compressed,
            tool_version: match conn.db_type {
                DbKind::Postgres => tool_status.versions.pg_dump.clone(),
                DbKind::Mongodb => tool_status.versions.mongodump.clone(),
                DbKind::Mysql | DbKind::Sqlite | DbKind::Redis => None,
            },
            globals_file,
            created_at: crate::store::local_timestamp(),
            verified,
        };
        if let Err(err) = write_manifest(&final_full_path, &manifest) {
            return Err(BackupError::Validation(format!(
                "Failed to write integrity manifest: {err}"
            )));
        }

        // Optional offsite S3 upload.
        if settings.s3.enabled && final_full_path.is_file() {
            let vault = default_secret_vault(self.store.data_dir());
            let secret_key = vault
                .get_secret("s3_secret_key")
                .map_err(|e| BackupError::Validation(format!("Vault error reading S3 key: {e}")))?
                .unwrap_or_default();
            run_log.push(format!("Uploading to S3 bucket '{}'", settings.s3.bucket));
            offsite::upload_file_to_s3(&settings.s3, &secret_key, &final_full_path, &rel_path)
                .await
                .map_err(|e| BackupError::Validation(format!("Offsite S3 upload failed: {e}")))?;
            let manifest_file = manifest_path_for(&final_full_path);
            if manifest_file.is_file() {
                let manifest_rel = format!("{rel_path}.manifest.json");
                let _ = offsite::upload_file_to_s3(
                    &settings.s3,
                    &secret_key,
                    &manifest_file,
                    &manifest_rel,
                )
                .await;
            }
            run_log.push("Offsite S3 upload completed".into());
        }

        Ok(BackupOutcome {
            rel_path,
            size,
            encrypted,
            compressed,
            verified,
        })
    }
}

struct BackupOutcome {
    rel_path: String,
    size: u64,
    encrypted: bool,
    compressed: bool,
    verified: bool,
}

impl BackupService for DefaultBackupService {
    fn list_filtered(
        &self,
        group: Option<&str>,
        db_type: Option<DbKind>,
        status: Option<BackupStatus>,
    ) -> Result<Vec<BackupEntry>, BackupError> {
        let mut entries = self.backup_repo.list()?;
        for entry in &mut entries {
            if entry.status == BackupStatus::Success {
                let exists = self
                    .store
                    .resolve_backup_path(&entry.file_path)
                    .map(|p| p.exists())
                    .unwrap_or(false);
                entry.missing_on_disk = !exists;
            }
        }
        Ok(entries
            .into_iter()
            .filter(|b| {
                group.is_none_or(|g| g.is_empty() || b.group_name == g)
                    && db_type.is_none_or(|t| b.db_type == t)
                    && status.is_none_or(|s| b.status == s)
            })
            .collect())
    }

    fn backup_connection(
        &self,
        connection_id: u64,
    ) -> Pin<Box<dyn Future<Output = Result<BackupRunResult, BackupError>> + Send + '_>> {
        Box::pin(async move {
            let conn = self
                .conn_repo
                .find_by_id(connection_id)
                .map_err(|e| BackupError::Validation(e.to_string()))?
                .ok_or(BackupError::ConnectionNotFound(connection_id))?;
            let op = self.ops.begin(
                &format!("backup:direct:{connection_id}"),
                OpKind::Backup,
                &conn.name,
            );
            let result = self.run_backup_for_conn(&conn, Some(&op)).await;
            match result.entry.status {
                BackupStatus::Success => op.succeed(),
                BackupStatus::Failed => {
                    op.fail(result.entry.error_msg.as_deref().unwrap_or("Backup failed"))
                }
            }
            Ok(result)
        })
    }

    fn backup_group(
        &self,
        group_name: &str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<BackupRunResult>, BackupError>> + Send + '_>> {
        let group = group_name.to_string();
        Box::pin(async move {
            let conns = self
                .conn_repo
                .list_by_group(&group)
                .map_err(|e| BackupError::Validation(e.to_string()))?;
            let total = conns.len() as u64;
            let op = self.ops.begin(
                &format!("backup:group:{group}"),
                OpKind::Backup,
                &format!("Backing up {group}"),
            );
            let max_conc = self
                .store
                .read_with(|d| d.settings.max_concurrent_backups)
                .clamp(1, 16) as usize;
            let sem = Arc::new(tokio::sync::Semaphore::new(max_conc));
            let mut join_set = tokio::task::JoinSet::new();
            for conn in conns {
                let svc = self.clone();
                let permit_sem = Arc::clone(&sem);
                join_set.spawn(async move {
                    let _permit = permit_sem.acquire_owned().await;
                    svc.run_backup_for_conn(&conn, None).await
                });
            }
            let mut results = Vec::new();
            let mut failed = 0u64;
            while let Some(res) = join_set.join_next().await {
                if let Ok(r) = res {
                    if r.entry.status != BackupStatus::Success {
                        failed += 1;
                    }
                    results.push(r);
                    op.progress(results.len() as u64, total.max(1));
                }
            }
            if failed == 0 {
                op.succeed();
            } else {
                op.fail(&format!("{failed} of {total} backups failed"));
            }
            Ok(results)
        })
    }

    fn restore(
        &self,
        backup_id: u64,
        target: RestoreTarget,
    ) -> Pin<Box<dyn Future<Output = Result<(), BackupError>> + Send + '_>> {
        Box::pin(async move {
            let op = self.ops.begin(
                &format!("restore:{backup_id}"),
                OpKind::Restore,
                &format!("Restoring backup #{backup_id}"),
            );
            let result = self.restore_inner(backup_id, target, &op).await;
            match &result {
                Ok(()) => op.succeed(),
                Err(e) => op.fail(&e.to_string()),
            }
            result
        })
    }

    fn wipe_database(
        &self,
        connection_id: u64,
    ) -> Pin<Box<dyn Future<Output = Result<(), BackupError>> + Send + '_>> {
        Box::pin(async move {
            let op = self.ops.begin(
                &format!("wipe:{connection_id}"),
                OpKind::Wipe,
                "Wiping database",
            );
            let result = self.wipe_database_inner(connection_id).await;
            match &result {
                Ok(()) => op.succeed(),
                Err(e) => op.fail(&e.to_string()),
            }
            result
        })
    }

    fn delete_backup(&self, backup_id: u64) -> Result<(), BackupError> {
        if self.store.read_with(|d| d.settings.forensic_freeze) {
            return Err(BackupError::Validation(
                "Deletion blocked: Forensic Freeze mode is active".into(),
            ));
        }
        let entry = self
            .backup_repo
            .find_by_id(backup_id)?
            .ok_or(BackupError::NotFound(backup_id))?;
        if entry.pinned || entry.forensic_evidence {
            return Err(BackupError::Validation(
                "Snapshot is pinned (legal hold) — unpin it before deleting".into(),
            ));
        }

        if !entry.file_path.trim().is_empty() {
            let safe_path = self
                .store
                .resolve_backup_path_for_delete(&entry.file_path)?;
            if safe_path.exists() {
                if safe_path.is_dir() {
                    fs::remove_dir_all(&safe_path)?;
                } else {
                    fs::remove_file(&safe_path)?;
                }
            }
            let manifest = manifest_path_for(&safe_path);
            if manifest.exists() {
                let _ = fs::remove_file(&manifest);
            }
        }

        self.backup_repo.delete(backup_id)?;
        tracing::info!(backup_id, "backup deleted");
        Ok(())
    }

    fn set_pinned(&self, backup_id: u64, pinned: bool) -> Result<BackupEntry, BackupError> {
        let entry = self.backup_repo.set_pinned(backup_id, pinned)?;
        let _ = self.store.flush_now();
        Ok(entry)
    }

    fn forensic_freeze(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<BackupRunResult>, BackupError>> + Send + '_>> {
        Box::pin(async move {
            self.store.mutate_with(|d| {
                d.settings.forensic_freeze = true;
            });
            let results = self.backup_group(crate::constant::ALL_GROUPS).await?;
            for r in &results {
                if r.entry.status == BackupStatus::Success {
                    let _ = self.backup_repo.mark_forensic_evidence(r.entry.id);
                }
            }
            let _ = self.store.flush_now();
            tracing::warn!(
                snapshots = results.len(),
                "FORENSIC FREEZE activated: deletions locked and evidence snapshots pinned"
            );
            Ok(results)
        })
    }

    fn reveal_backup(&self, backup_id: u64) -> Result<(), BackupError> {
        let entry = self
            .backup_repo
            .find_by_id(backup_id)?
            .ok_or(BackupError::NotFound(backup_id))?;

        if entry.file_path.trim().is_empty() {
            return Err(BackupError::Store(
                crate::store::StoreError::InvalidBackupPath,
            ));
        }

        // Security: enforce canonicalized backups/ containment before invoking OS file manager.
        let safe_path = self.store.resolve_backup_path_checked(&entry.file_path)?;
        if !safe_path.exists() {
            return Err(BackupError::FileMissingOnDisk);
        }

        platform::reveal_in_file_manager(&safe_path)?;
        Ok(())
    }
}

impl DefaultBackupService {
    async fn restore_inner(
        &self,
        backup_id: u64,
        target: RestoreTarget,
        op: &OpHandle,
    ) -> Result<(), BackupError> {
        let _op_guard = self.snapshot_op_lock.lock().await;
        let entry = self
            .backup_repo
            .find_by_id(backup_id)?
            .ok_or(BackupError::NotFound(backup_id))?;

        let disk_path = self.store.resolve_backup_path(&entry.file_path)?;
        if !disk_path.exists() {
            return Err(BackupError::FileMissingOnDisk);
        }

        let (target_url, is_same_db, partial_objects) = match target {
            RestoreTarget::SameDatabase => {
                let conn = self
                    .conn_repo
                    .find_by_id(entry.connection_id)
                    .map_err(|e| BackupError::Validation(e.to_string()))?
                    .ok_or_else(|| {
                        BackupError::Validation(
                            "Original connection not found — use Different Database instead"
                                .to_string(),
                        )
                    })?;
                // B-09: always take a pre-restore safety snapshot before overwriting live data.
                op.stage("Safety backup");
                let safety = self.run_backup_for_conn(&conn, None).await;
                if safety.entry.status != BackupStatus::Success {
                    return Err(BackupError::Validation(format!(
                        "Pre-restore safety snapshot failed (restore aborted): {}",
                        safety
                            .entry
                            .error_msg
                            .unwrap_or_else(|| "unknown error".to_string())
                    )));
                }
                (conn.url, true, Vec::new())
            }
            RestoreTarget::DifferentDatabase(url) => {
                if url.is_blank() {
                    return Err(BackupError::Validation(
                        "Target database URL is required".to_string(),
                    ));
                }
                (url, false, Vec::new())
            }
            RestoreTarget::PartialDifferentDatabase { url, objects } => {
                if url.is_blank() {
                    return Err(BackupError::Validation(
                        "Target database URL is required".to_string(),
                    ));
                }
                if objects.is_empty() {
                    return Err(BackupError::Validation(
                        "At least one table or collection name is required for partial restore"
                            .to_string(),
                    ));
                }
                (url, false, objects)
            }
            RestoreTarget::MigrateDatabase(url) => {
                if url.is_blank() {
                    return Err(BackupError::Validation(
                        "Target database URL is required".to_string(),
                    ));
                }
                (url, true, Vec::new())
            }
        };

        // Verify integrity manifest sidecar if present before restoring.
        op.stage("Checking file");
        verify_manifest_if_present(&disk_path)
            .map_err(|e| BackupError::Validation(format!("Manifest verification failed: {e}")))?;

        // Decrypt/decompress into a temporary staging path if needed (cleaned up on drop).
        op.stage("Decrypting");
        let _temp_restore_guard = TempRestoreCleanup::new(self.store.data_dir().join(format!(
            "tmp_restore_{backup_id}_{}",
            Local::now().timestamp_millis()
        )));
        let restore_path =
            if entry.encrypted || disk_path.extension().and_then(|e| e.to_str()) == Some("cbenc") {
                let vault = default_secret_vault(self.store.data_dir());
                let (master_key, _recovery) = get_or_init_master_key(vault.as_ref())
                    .map_err(|e| BackupError::Validation(format!("Key vault error: {e}")))?;
                fs::create_dir_all(&_temp_restore_guard.dir)?;
                let is_dir_dump = entry.db_type == DbKind::Mongodb
                    || (!entry.file_path.contains(".sql") && !entry.file_path.contains(".dump"));
                if is_dir_dump {
                    let out_dir = _temp_restore_guard.dir.join("dump");
                    unpack_cbenc_to_dir(&disk_path, &out_dir, &master_key)
                        .map_err(|e| BackupError::Validation(format!("Decryption failed: {e}")))?;
                    out_dir
                } else {
                    let ext = if entry.file_path.contains(".dump") {
                        "dump"
                    } else {
                        "sql"
                    };
                    let out_file = _temp_restore_guard.dir.join(format!("restore.{ext}"));
                    decrypt_cbenc_to_file(&disk_path, &out_file, &master_key)
                        .map_err(|e| BackupError::Validation(format!("Decryption failed: {e}")))?;
                    out_file
                }
            } else if disk_path.extension().and_then(|e| e.to_str()) == Some("gz") {
                fs::create_dir_all(&_temp_restore_guard.dir)?;
                let out_file = _temp_restore_guard.dir.join("restore.sql");
                gunzip_file(&disk_path, &out_file)?;
                out_file
            } else {
                disk_path.clone()
            };

        op.stage("Restoring");
        let tool_status = self.tools.status().await;

        match entry.db_type {
            DbKind::Postgres => {
                let is_archive = restore_path.is_dir()
                    || restore_path.extension().and_then(|e| e.to_str()) == Some("dump");
                if is_archive {
                    let pg_dump_bin = tool_status
                        .pg_dump
                        .or(tool_status.psql)
                        .ok_or(BackupError::ToolMissing { tool: "pg_restore" })?;
                    let bin = sibling_pg_tool(&pg_dump_bin, "pg_restore")
                        .ok_or(BackupError::ToolMissing { tool: "pg_restore" })?;
                    let spec = if partial_objects.is_empty() {
                        build_pg_restore_spec(
                            bin,
                            target_url.expose(),
                            &restore_path,
                            None,
                            BACKUP_TIMEOUT,
                        )?
                    } else {
                        build_pg_restore_partial_spec(
                            bin,
                            target_url.expose(),
                            &restore_path,
                            &partial_objects,
                            BACKUP_TIMEOUT,
                        )?
                    };
                    let out = self.runner.run(spec).await?;
                    if !out.success {
                        return Err(BackupError::ProcessFailed(non_empty_err(
                            out.stderr_tail,
                            "pg_restore failed",
                        )));
                    }
                } else {
                    let bin = tool_status
                        .psql
                        .ok_or(BackupError::ToolMissing { tool: "psql" })?;
                    let spec = build_psql_restore_spec(
                        bin,
                        target_url.expose(),
                        &restore_path,
                        BACKUP_TIMEOUT,
                    )?;
                    let out = self.runner.run(spec).await?;
                    if !out.success {
                        return Err(BackupError::ProcessFailed(non_empty_err(
                            out.stderr_tail,
                            "psql restore failed",
                        )));
                    }
                }
            }
            DbKind::Mongodb => {
                let bin = tool_status.mongorestore.ok_or(BackupError::ToolMissing {
                    tool: "mongorestore",
                })?;
                let yaml_cfg = format!("uri: \"{}\"\n", escape_yaml(target_url.expose()));
                let cfg_file = TempSecretFile::create(
                    self.store.data_dir(),
                    "mongorestore_cfg",
                    "yaml",
                    &yaml_cfg,
                )?;

                let mut spec = build_mongorestore_spec(
                    bin.clone(),
                    Some(cfg_file.path()),
                    target_url.expose(),
                    &restore_path,
                    is_same_db,
                    BACKUP_TIMEOUT,
                );
                for ns in &partial_objects {
                    spec.args.push(format!("--nsInclude={ns}"));
                }
                let mut out = self.runner.run(spec).await?;
                if !out.success && is_config_flag_unsupported(&out.stderr_tail) {
                    let fallback = build_mongorestore_spec(
                        bin,
                        None,
                        target_url.expose(),
                        &restore_path,
                        is_same_db,
                        BACKUP_TIMEOUT,
                    );
                    out = self.runner.run(fallback).await?;
                }
                drop(cfg_file);

                if !out.success {
                    return Err(BackupError::ProcessFailed(non_empty_err(
                        out.stderr_tail,
                        "mongorestore failed",
                    )));
                }
            }
            DbKind::Mysql => {
                let bin = tool_status
                    .mysql
                    .ok_or(BackupError::ToolMissing { tool: "mysql" })?;
                let (mut args, env) = build_mysql_conn_args(target_url.expose())?;
                let escaped = restore_path.to_string_lossy().replace('\'', "''");
                args.push("-e".to_string());
                args.push(format!("source {escaped}"));
                let out = self
                    .runner
                    .run(CommandSpec {
                        program: bin,
                        args,
                        env,
                        timeout: BACKUP_TIMEOUT,
                    })
                    .await?;
                if !out.success {
                    return Err(BackupError::ProcessFailed(non_empty_err(
                        out.stderr_tail,
                        "mysql restore failed",
                    )));
                }
            }
            DbKind::Sqlite => {
                let dest = sqlite_path_from_url(target_url.expose())?;
                fs::copy(&restore_path, &dest)?;
            }
            DbKind::Redis => {
                return Err(BackupError::Validation(
                        "Redis RDB restore requires placing the .rdb file on the Redis server data directory"
                            .to_string(),
                    ));
            }
        }

        tracing::info!(backup_id, is_same_db, "restore completed");
        Ok(())
    }

    async fn wipe_database_inner(&self, connection_id: u64) -> Result<(), BackupError> {
        let conn = self
            .conn_repo
            .find_by_id(connection_id)
            .map_err(|e| BackupError::Validation(e.to_string()))?
            .ok_or(BackupError::ConnectionNotFound(connection_id))?;

        let tool_status = self.tools.status().await;

        match conn.db_type {
            DbKind::Postgres => {
                let bin = tool_status
                    .psql
                    .ok_or(BackupError::ToolMissing { tool: "psql" })?;
                let spec = build_psql_wipe_spec(bin, conn.url.expose(), WIPE_TIMEOUT)?;
                let out = self.runner.run(spec).await?;
                if !out.success {
                    return Err(BackupError::ProcessFailed(non_empty_err(
                        out.stderr_tail,
                        "psql wipe failed",
                    )));
                }
            }
            DbKind::Mongodb => {
                let bin = tool_status
                    .mongosh
                    .ok_or(BackupError::ToolMissing { tool: "mongosh" })?;
                // Security: write a 0600 temporary JS script so the MongoDB URI
                // is never exposed in argv.
                let script = format!(
                    "const db = connect({}); db.getCollectionNames().forEach(c => db.getCollection(c).drop());\n",
                    serde_json::to_string(conn.url.expose()).unwrap_or_default()
                );
                let js_file =
                    TempSecretFile::create(self.store.data_dir(), "mongosh_wipe", "js", &script)?;
                let spec = CommandSpec {
                    program: bin,
                    args: vec![
                        "--nodb".to_string(),
                        "--quiet".to_string(),
                        "--file".to_string(),
                        js_file.path().to_string_lossy().into_owned(),
                    ],
                    env: Vec::new(),
                    timeout: WIPE_TIMEOUT,
                };
                let out = self.runner.run(spec).await?;
                drop(js_file);
                if !out.success {
                    return Err(BackupError::ProcessFailed(non_empty_err(
                        out.stderr_tail,
                        "mongosh wipe failed",
                    )));
                }
            }
            DbKind::Mysql | DbKind::Sqlite | DbKind::Redis => {
                return Err(BackupError::Validation(format!(
                    "Database wipe is not supported for {} connections",
                    conn.db_type.display_name()
                )));
            }
        }

        tracing::info!(connection_id, "database wiped");
        Ok(())
    }
}

fn failed_placeholder(conn: &Connection, msg: String) -> BackupEntry {
    BackupEntry {
        id: 0,
        connection_id: conn.id,
        connection_name: conn.name.clone(),
        group_name: conn.group_name.clone(),
        db_type: conn.db_type,
        source_kind: BackupSourceKind::Direct,
        file_path: String::new(),
        file_size: 0,
        status: BackupStatus::Failed,
        error_msg: Some(msg),
        created_at: crate::store::local_timestamp(),
        encrypted: false,
        compressed: false,
        verified: false,
        log_file: None,
        pinned: false,
        forensic_evidence: false,
        anomaly_warning: None,
        missing_on_disk: false,
    }
}

struct TempRestoreCleanup {
    dir: PathBuf,
}

impl TempRestoreCleanup {
    fn new(dir: PathBuf) -> Self {
        Self { dir }
    }
}

impl Drop for TempRestoreCleanup {
    fn drop(&mut self) {
        if self.dir.exists() {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}

fn cleanup_path(path: &Path) {
    if path.is_dir() {
        let _ = fs::remove_dir_all(path);
    } else if path.exists() {
        let _ = fs::remove_file(path);
    }
}

fn gzip_file(src: &Path, dst: &Path) -> Result<(), std::io::Error> {
    let mut input = fs::File::open(src)?;
    let out_file = fs::File::create(dst)?;
    let mut encoder = GzEncoder::new(out_file, Compression::default());
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        encoder.write_all(&buf[..n])?;
    }
    encoder.finish()?;
    Ok(())
}

fn gunzip_file(src: &Path, dst: &Path) -> Result<(), std::io::Error> {
    let input = fs::File::open(src)?;
    let mut decoder = GzDecoder::new(input);
    let mut out_file = fs::File::create(dst)?;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = decoder.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out_file.write_all(&buf[..n])?;
    }
    out_file.flush()?;
    Ok(())
}

fn sibling_pg_tool(pg_bin: &Path, tool_name: &str) -> Option<PathBuf> {
    let ext = if cfg!(windows) { ".exe" } else { "" };
    let candidate_name = format!("{tool_name}{ext}");
    if let Some(parent) = pg_bin.parent() {
        let p = parent.join(&candidate_name);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn write_run_log(data_dir: &Path, conn_id: u64, lines: &[String]) -> Option<String> {
    let logs_dir = data_dir.join("logs");
    if fs::create_dir_all(&logs_dir).is_err() {
        return None;
    }
    let name = format!("run_{conn_id}_{}.log", Local::now().format("%Y%m%d_%H%M%S"));
    let full = logs_dir.join(&name);
    let body = lines.join("\n") + "\n";
    if fs::write(&full, body).is_ok() {
        Some(name)
    } else {
        None
    }
}

fn non_empty_err(stderr: String, fallback: &str) -> String {
    if stderr.trim().is_empty() {
        fallback.to_string()
    } else {
        stderr
    }
}

fn escape_yaml(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn path_size(path: &Path) -> u64 {
    let Ok(meta) = fs::metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries.flatten().map(|e| path_size(&e.path())).sum()
}

/// Formats a byte count into human-readable units for a stage message (`"0 B"`, `"148 MB"`).
fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.1} {}", UNITS[idx])
    }
}

/// Runs `fut` while, once a second, polling `part_path`'s size and reporting it on `op` as
/// `"Dumping · <size>"`. Stops the ticker before returning. A no-op pass-through when `op` is
/// `None`.
async fn run_with_part_ticker<F, T>(op: Option<&OpHandle>, part_path: &Path, fut: F) -> T
where
    F: Future<Output = T>,
{
    let Some(op) = op else {
        return fut.await;
    };
    let stage_handle = op.stage_handle();
    let part_path = part_path.to_path_buf();
    let ticker = tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            let size = path_size(&part_path);
            stage_handle.stage(&format!("Dumping · {}", format_bytes(size)));
        }
    });
    let result = fut.await;
    ticker.abort();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::CommandOutput;
    use crate::backup::StoreBackupRepository;
    use crate::backup::engine::MockCommandRunner;
    use crate::connection::{CreateConnectionInput, StoreConnectionRepository};
    use crate::secret::Secret;
    use crate::tools::ToolStatus;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct StubTools(ToolStatus);
    impl ToolDiscovery for StubTools {
        fn status(&self) -> Pin<Box<dyn Future<Output = ToolStatus> + Send + '_>> {
            let s = self.0.clone();
            Box::pin(async move { s })
        }
        fn refresh(&self) -> Pin<Box<dyn Future<Output = ToolStatus> + Send + '_>> {
            self.status()
        }
    }

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("chronobase_bk_svc_{label}_{nanos}"));
        fs::create_dir_all(&dir).expect("create temp");
        dir
    }

    #[tokio::test]
    async fn failed_backup_records_error_msg() {
        let dir = temp_dir("fail_msg");
        let store = Arc::new(JsonStore::open(dir.clone()).expect("open"));
        let conn_repo = Arc::new(StoreConnectionRepository::new(Arc::clone(&store)));
        let bk_repo = Arc::new(StoreBackupRepository::new(Arc::clone(&store)));
        let conn = conn_repo
            .create(CreateConnectionInput {
                name: "Prod".into(),
                group_name: "MySaas".into(),
                db_type: DbKind::Postgres,
                url: Secret::new("postgresql://u:secretpw@localhost:5432/db"),
                notes: "".into(),
                retention: None,
                backup_timeout_secs: None,
                pg_format: Default::default(),
                pg_jobs: None,
                include_globals: false,
            })
            .expect("conn");

        let mut mock = MockCommandRunner::new();
        mock.expect_run().returning(|spec| {
            assert!(
                spec.args.iter().all(|a| !a.contains("secretpw")),
                "password must not be in argv"
            );
            Box::pin(async {
                Ok(CommandOutput {
                    success: false,
                    exit_code: Some(1),
                    stderr_tail: "connection refused".into(),
                })
            })
        });

        let tools = Arc::new(StubTools(ToolStatus {
            pg_dump: Some(PathBuf::from("pg_dump")),
            ..Default::default()
        }));

        let svc = DefaultBackupService::new(
            Arc::clone(&store),
            conn_repo,
            bk_repo,
            tools,
            Arc::new(mock),
        );

        let res = svc.backup_connection(conn.id).await.expect("run");
        assert_eq!(res.entry.status, BackupStatus::Failed);
        assert_eq!(res.entry.error_msg.as_deref(), Some("connection refused"));

        drop(svc);
        drop(store);
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn mock_runner_proves_backup_stage_order() {
        use crate::ops::OpState;

        let dir = temp_dir("stage_order");
        let store = Arc::new(JsonStore::open(dir.clone()).expect("open"));
        let conn_repo = Arc::new(StoreConnectionRepository::new(Arc::clone(&store)));
        let bk_repo = Arc::new(StoreBackupRepository::new(Arc::clone(&store)));
        let conn = conn_repo
            .create(CreateConnectionInput {
                name: "Prod".into(),
                group_name: "".into(),
                db_type: DbKind::Postgres,
                url: Secret::new("postgresql://u:pw@localhost:5432/db"),
                notes: "".into(),
                retention: None,
                backup_timeout_secs: None,
                pg_format: Default::default(),
                pg_jobs: None,
                include_globals: false,
            })
            .expect("conn");

        let mut mock = MockCommandRunner::new();
        mock.expect_run().returning(|spec| {
            if let Some(idx) = spec.args.iter().position(|a| a == "-f")
                && let Some(path) = spec.args.get(idx + 1)
            {
                let _ = fs::write(path, b"-- dummy dump --");
            }
            Box::pin(async {
                Ok(CommandOutput {
                    success: true,
                    exit_code: Some(0),
                    stderr_tail: String::new(),
                })
            })
        });

        let tools = Arc::new(StubTools(ToolStatus {
            pg_dump: Some(PathBuf::from("pg_dump")),
            ..Default::default()
        }));

        let hub = OperationHub::new();
        let svc = DefaultBackupService::new(
            Arc::clone(&store),
            conn_repo,
            bk_repo,
            tools,
            Arc::new(mock),
        )
        .with_ops(Arc::clone(&hub));

        let mut rx = hub.subscribe();
        let res = svc.backup_connection(conn.id).await.expect("run");
        assert_eq!(res.entry.status, BackupStatus::Success);

        let mut stages: Vec<String> = Vec::new();
        while let Ok(snap) = rx.try_recv() {
            if snap.state != OpState::Running || snap.stage.is_empty() {
                continue;
            }
            let normalized = if snap.stage.starts_with("Dumping") {
                "Dumping".to_string()
            } else {
                snap.stage.clone()
            };
            if stages.last() != Some(&normalized) {
                stages.push(normalized);
            }
        }
        assert_eq!(
            stages,
            vec![
                "Checking disk space",
                "Dumping",
                "Checking the dump",
                "Saving"
            ]
        );

        drop(svc);
        drop(store);
        let _ = fs::remove_dir_all(&dir);
    }
}
