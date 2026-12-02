//! Execution engine for automated restore drills and post-restore assertions.

use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use tokio::process::Command;

use crate::backup::{BackupError, BackupService, CommandSpec, RestoreTarget};
use crate::connection::DbKind;
use crate::drill::model::{DrillAssertion, DrillAssertionOutcome, DrillResult};
use crate::platform;
use crate::secret::{Secret, split_postgres_url};
use crate::tools::ToolDiscovery;

async fn run_query_stdout(spec: &CommandSpec) -> Result<(bool, String, String), BackupError> {
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for (k, v) in &spec.env {
        cmd.env(k, v);
    }
    platform::configure_background_command(&mut cmd);
    let out = tokio::time::timeout(spec.timeout, cmd.output())
        .await
        .map_err(|_| BackupError::TimedOut(spec.timeout.as_secs()))?
        .map_err(BackupError::Io)?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    ))
}

/// Restores `backup_id` into `scratch_url`, runs all `assertions`, and returns RTO + results.
pub async fn run_restore_drill(
    backup_service: &dyn BackupService,
    tools: &dyn ToolDiscovery,
    data_dir: &Path,
    backup_id: u64,
    db_type: DbKind,
    scratch_url: &Secret,
    assertions: &[DrillAssertion],
) -> Result<DrillResult, BackupError> {
    let start = Instant::now();
    if let Err(err) = backup_service
        .restore(
            backup_id,
            RestoreTarget::DifferentDatabase(scratch_url.clone()),
        )
        .await
    {
        return Ok(DrillResult {
            backup_id,
            passed: false,
            duration_ms: start.elapsed().as_millis() as u64,
            assertions: Vec::new(),
            error: Some(err.to_string()),
        });
    }

    let tool_status = tools.status().await;
    let mut outcomes = Vec::with_capacity(assertions.len());
    let mut all_ok = true;

    for a in assertions {
        let actual = match db_type {
            DbKind::Postgres => {
                let Some(psql) = tool_status.psql.clone() else {
                    all_ok = false;
                    outcomes.push(DrillAssertionOutcome {
                        name: a.name.clone(),
                        passed: false,
                        actual: "psql missing".into(),
                        expected: a.expected.clone(),
                    });
                    continue;
                };
                let (clean_url, pw) = split_postgres_url(scratch_url.expose())
                    .map_err(|e| BackupError::Validation(e.to_string()))?;
                let mut env = Vec::new();
                if let Some(p) = pw {
                    env.push(("PGPASSWORD".to_string(), p));
                }
                let out = run_query_stdout(&CommandSpec {
                    program: psql,
                    args: vec![
                        clean_url,
                        "-t".into(),
                        "-A".into(),
                        "-c".into(),
                        a.query.clone(),
                    ],
                    env,
                    timeout: Duration::from_secs(30),
                })
                .await;
                match out {
                    Ok((true, stdout, _)) => stdout.trim().to_string(),
                    Ok((false, _, stderr)) => format!("ERR: {}", stderr.trim()),
                    Err(e) => format!("ERR: {e}"),
                }
            }
            DbKind::Mongodb => {
                let Some(mongosh) = tool_status.mongosh.clone() else {
                    all_ok = false;
                    outcomes.push(DrillAssertionOutcome {
                        name: a.name.clone(),
                        passed: false,
                        actual: "mongosh missing".into(),
                        expected: a.expected.clone(),
                    });
                    continue;
                };
                let script = format!(
                    "const db = connect({}); print({});\n",
                    serde_json::to_string(scratch_url.expose()).unwrap_or_default(),
                    a.query
                );
                let tmp = crate::backup::engine::TempSecretFile::create(
                    data_dir,
                    "drill_assert",
                    "js",
                    &script,
                )?;
                let out = run_query_stdout(&CommandSpec {
                    program: mongosh,
                    args: vec![
                        "--nodb".into(),
                        "--quiet".into(),
                        "--file".into(),
                        tmp.path().to_string_lossy().into_owned(),
                    ],
                    env: Vec::new(),
                    timeout: Duration::from_secs(30),
                })
                .await;
                match out {
                    Ok((true, stdout, _)) => stdout.trim().to_string(),
                    Ok((false, _, stderr)) => format!("ERR: {}", stderr.trim()),
                    Err(e) => format!("ERR: {e}"),
                }
            }
            DbKind::Mysql => {
                let Some(mysql) = tool_status.mysql.clone() else {
                    all_ok = false;
                    outcomes.push(DrillAssertionOutcome {
                        name: a.name.clone(),
                        passed: false,
                        actual: "mysql missing".into(),
                        expected: a.expected.clone(),
                    });
                    continue;
                };
                let (mut args, env) =
                    crate::backup::engine::build_mysql_conn_args(scratch_url.expose())?;
                args.extend(["-N".into(), "-B".into(), "-e".into(), a.query.clone()]);
                let out = run_query_stdout(&CommandSpec {
                    program: mysql,
                    args,
                    env,
                    timeout: Duration::from_secs(30),
                })
                .await;
                match out {
                    Ok((true, stdout, _)) => stdout.trim().to_string(),
                    Ok((false, _, stderr)) => format!("ERR: {}", stderr.trim()),
                    Err(e) => format!("ERR: {e}"),
                }
            }
            DbKind::Sqlite => {
                let Some(sqlite3) = tool_status.sqlite3.clone() else {
                    all_ok = false;
                    outcomes.push(DrillAssertionOutcome {
                        name: a.name.clone(),
                        passed: false,
                        actual: "sqlite3 missing".into(),
                        expected: a.expected.clone(),
                    });
                    continue;
                };
                let db_path = crate::backup::engine::sqlite_path_from_url(scratch_url.expose())?;
                let out = run_query_stdout(&CommandSpec {
                    program: sqlite3,
                    args: vec![db_path.to_string_lossy().into_owned(), a.query.clone()],
                    env: Vec::new(),
                    timeout: Duration::from_secs(30),
                })
                .await;
                match out {
                    Ok((true, stdout, _)) => stdout.trim().to_string(),
                    Ok((false, _, stderr)) => format!("ERR: {}", stderr.trim()),
                    Err(e) => format!("ERR: {e}"),
                }
            }
            DbKind::Redis => {
                let Some(redis_cli) = tool_status.redis_cli.clone() else {
                    all_ok = false;
                    outcomes.push(DrillAssertionOutcome {
                        name: a.name.clone(),
                        passed: false,
                        actual: "redis-cli missing".into(),
                        expected: a.expected.clone(),
                    });
                    continue;
                };
                let out = run_query_stdout(&CommandSpec {
                    program: redis_cli,
                    args: vec![
                        "-u".into(),
                        scratch_url.expose().to_string(),
                        a.query.clone(),
                    ],
                    env: Vec::new(),
                    timeout: Duration::from_secs(30),
                })
                .await;
                match out {
                    Ok((true, stdout, _)) => stdout.trim().to_string(),
                    Ok((false, _, stderr)) => format!("ERR: {}", stderr.trim()),
                    Err(e) => format!("ERR: {e}"),
                }
            }
        };
        let passed = actual == a.expected.trim();
        if !passed {
            all_ok = false;
        }
        outcomes.push(DrillAssertionOutcome {
            name: a.name.clone(),
            passed,
            actual,
            expected: a.expected.clone(),
        });
    }

    Ok(DrillResult {
        backup_id,
        passed: all_ok,
        duration_ms: start.elapsed().as_millis() as u64,
        assertions: outcomes,
        error: None,
    })
}
