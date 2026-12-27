//! ChronoBase — Native desktop database backup manager (Slint) + headless/CLI runner.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod bootstrap;
mod ui;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use tracing_subscriber::EnvFilter;

use chronobase_core::backup::{BackupRunResult, BackupStatus};
use chronobase_core::bridge::{
    DEFAULT_AGENT_BIND, agent::save_agent_allowed_urls, init_agent_config, load_agent_config,
    run_agent_server,
};
use chronobase_core::constant::ALL_GROUPS;
use chronobase_core::platform;
use chronobase_core::store::JsonStore;

use crate::bootstrap::AppState;

enum CliAction {
    Gui {
        start_in_tray: bool,
    },
    Headless,
    Agent {
        bind: Option<String>,
        allow_ips: Vec<String>,
        allow_urls: Vec<String>,
        allow_any_url: bool,
    },
    AgentInit {
        bind: Option<String>,
        allow_urls: Vec<String>,
    },
    PullVps {
        target: String,
    },
    #[cfg(feature = "ui-snapshots")]
    UiSnapshots {
        out_dir: PathBuf,
    },
    BackupAll,
    BackupGroup(String),
    BackupConn(u64),
    Cleanup {
        dry_run: bool,
    },
    Scrub,
    Doctor {
        json: bool,
    },
    AuditVerify {
        json: bool,
    },
    Compliance {
        csv: bool,
    },
    Bench {
        json: bool,
    },
    DiagBundle {
        out_path: Option<PathBuf>,
    },
    Decrypt {
        input: PathBuf,
        output: PathBuf,
        recovery_key: Option<String>,
    },
    Web {
        bind: Option<String>,
        token: Option<String>,
    },
    ConfigExport,
    ConfigImportEnv {
        path: PathBuf,
    },
    Pin {
        backup_id: u64,
        pinned: bool,
    },
    Freeze,
    Drill {
        backup_id: u64,
        scratch_url: String,
    },
    Service {
        subcommand: String,
    },
    List {
        json: bool,
    },
    Help,
    Version,
}

struct CliArgs {
    data_dir: Option<PathBuf>,
    action: CliAction,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut args = std::env::args().skip(1).peekable();
    let mut data_dir: Option<PathBuf> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut headless = false;
    let mut start_in_tray = false;
    let mut agent = false;
    let mut web = false;
    let mut bind: Option<String> = None;
    let mut token: Option<String> = None;
    let mut recovery_key: Option<String> = None;
    let mut format_csv = false;
    let mut allow_ips: Vec<String> = Vec::new();
    let mut allow_urls: Vec<String> = Vec::new();
    let mut allow_any_url = false;
    let mut backup_all = false;
    let mut backup_group: Option<String> = None;
    let mut backup_conn: Option<u64> = None;
    let mut dry_run = false;
    let mut json_out = false;
    #[cfg(feature = "ui-snapshots")]
    let mut ui_snapshots_dir: Option<PathBuf> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                return Ok(CliArgs {
                    data_dir,
                    action: CliAction::Help,
                });
            }
            "-V" | "--version" => {
                return Ok(CliArgs {
                    data_dir,
                    action: CliAction::Version,
                });
            }
            "--headless" => headless = true,
            "--tray" | "--minimized" => start_in_tray = true,
            "--dry-run" => dry_run = true,
            "--json" => json_out = true,
            "--conn" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--conn requires a connection ID".to_string())?;
                let id: u64 = val
                    .parse()
                    .map_err(|_| "--conn requires a numeric connection ID".to_string())?;
                backup_conn = Some(id);
            }
            "--agent" => agent = true,
            "--web" => web = true,
            "--token" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--token requires a Bearer token string".to_string())?;
                token = Some(val);
            }
            "--recovery-key" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--recovery-key requires a CBREC-... key".to_string())?;
                recovery_key = Some(val);
            }
            "--format" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--format requires json or csv".to_string())?;
                format_csv = val.eq_ignore_ascii_case("csv");
            }
            "--bind" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--bind requires a host:port argument".to_string())?;
                bind = Some(val);
            }
            "--allow-ip" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--allow-ip requires an IP address".to_string())?;
                allow_ips.push(val);
            }
            "--allow-url" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--allow-url requires a database URL".to_string())?;
                allow_urls.push(val);
            }
            "--allow-any-url" => allow_any_url = true,
            "--data-dir" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--data-dir requires a path argument".to_string())?;
                data_dir = Some(PathBuf::from(val));
            }
            #[cfg(feature = "ui-snapshots")]
            "--ui-snapshots" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--ui-snapshots requires an output directory".to_string())?;
                ui_snapshots_dir = Some(PathBuf::from(val));
            }
            "--all" => backup_all = true,
            "--group" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--group requires a group name".to_string())?;
                backup_group = Some(val);
            }
            other if other.starts_with('-') => {
                return Err(format!("Unknown option: {other}"));
            }
            other => positional.push(other.to_string()),
        }
    }

    #[cfg(feature = "ui-snapshots")]
    if let Some(out_dir) = ui_snapshots_dir {
        return Ok(CliArgs {
            data_dir,
            action: CliAction::UiSnapshots { out_dir },
        });
    }

    let action = if web {
        CliAction::Web { bind, token }
    } else if agent {
        CliAction::Agent {
            bind,
            allow_ips,
            allow_urls,
            allow_any_url,
        }
    } else if headless {
        CliAction::Headless
    } else if let Some(cmd) = positional.first() {
        match cmd.as_str() {
            "list" => CliAction::List { json: json_out },
            "doctor" => CliAction::Doctor { json: json_out },
            "audit-verify" => CliAction::AuditVerify { json: json_out },
            "compliance" => CliAction::Compliance { csv: format_csv },
            "bench" => CliAction::Bench { json: json_out },
            "diag-bundle" => CliAction::DiagBundle {
                out_path: positional.get(1).map(PathBuf::from),
            },
            "decrypt" => {
                let input = positional
                    .get(1)
                    .map(PathBuf::from)
                    .ok_or_else(|| "Usage: chronobase decrypt <input.cbenc> <output> [--recovery-key CBREC-...]".to_string())?;
                let output = positional
                    .get(2)
                    .map(PathBuf::from)
                    .ok_or_else(|| "Usage: chronobase decrypt <input.cbenc> <output> [--recovery-key CBREC-...]".to_string())?;
                CliAction::Decrypt {
                    input,
                    output,
                    recovery_key,
                }
            }
            "config" => {
                let sub = positional.get(1).map(String::as_str).ok_or_else(|| {
                    "Usage: chronobase config <export | import-env <path>>".to_string()
                })?;
                match sub {
                    "export" => CliAction::ConfigExport,
                    "import-env" => {
                        let p = positional.get(2).ok_or_else(|| {
                            "Usage: chronobase config import-env <path>".to_string()
                        })?;
                        CliAction::ConfigImportEnv {
                            path: PathBuf::from(p),
                        }
                    }
                    _ => return Err(format!("Unknown config subcommand: {sub}")),
                }
            }
            "agent-init" => CliAction::AgentInit { bind, allow_urls },
            "pull" => {
                let target = positional
                    .get(1)
                    .cloned()
                    .ok_or_else(|| "Usage: chronobase pull <vps-name-or-id>".to_string())?;
                CliAction::PullVps { target }
            }
            "backup" => {
                if backup_all {
                    CliAction::BackupAll
                } else if let Some(group) = backup_group {
                    CliAction::BackupGroup(group)
                } else if let Some(cid) = backup_conn {
                    CliAction::BackupConn(cid)
                } else {
                    return Err(
                        "Usage: chronobase backup --all | --group <name> | --conn <id>".to_string(),
                    );
                }
            }
            "cleanup" => CliAction::Cleanup { dry_run },
            "scrub" => CliAction::Scrub,
            "pin" => {
                let id: u64 = positional
                    .get(1)
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(|| "Usage: chronobase pin <backup-id>".to_string())?;
                CliAction::Pin {
                    backup_id: id,
                    pinned: true,
                }
            }
            "unpin" => {
                let id: u64 = positional
                    .get(1)
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(|| "Usage: chronobase unpin <backup-id>".to_string())?;
                CliAction::Pin {
                    backup_id: id,
                    pinned: false,
                }
            }
            "freeze" => CliAction::Freeze,
            "drill" => {
                let id: u64 = positional
                    .get(1)
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(|| {
                        "Usage: chronobase drill <backup-id> <scratch-db-url>".to_string()
                    })?;
                let url = positional.get(2).cloned().ok_or_else(|| {
                    "Usage: chronobase drill <backup-id> <scratch-db-url>".to_string()
                })?;
                CliAction::Drill {
                    backup_id: id,
                    scratch_url: url,
                }
            }
            "service" => {
                let sub = positional.get(1).cloned().ok_or_else(|| {
                    "Usage: chronobase service <install|uninstall|status>".to_string()
                })?;
                CliAction::Service { subcommand: sub }
            }
            other => return Err(format!("Unknown command: {other}")),
        }
    } else {
        CliAction::Gui { start_in_tray }
    };

    Ok(CliArgs { data_dir, action })
}

/// On Windows, the release binary uses `windows_subsystem = "windows"`, which
/// detaches from the parent console. Re-attach for CLI/headless output.
fn attach_parent_console_if_needed(is_gui: bool) {
    #[cfg(windows)]
    if !is_gui {
        unsafe {
            use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
            // Intentionally ignore: fails if launched without a parent console (e.g. Task Scheduler).
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = is_gui;
    }
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    // Intentionally ignore: subscriber may already be initialized in tests.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}

fn print_help() {
    println!(
        "ChronoBase {} — Local-first PostgreSQL & MongoDB backup manager\n\n\
         USAGE:\n  \
           chronobase [OPTIONS] [COMMAND]\n\n\
         COMMANDS:\n  \
           backup --all             Run backups for all connections\n  \
           backup --group <name>    Run backups for a specific group\n  \
           backup --conn <id>       Run backup for a single connection ID\n  \
           cleanup [--dry-run]      Run backup retention cleanup (or preview with --dry-run)\n  \
           doctor [--json]          Check DB tools, disk space, permissions, and key vault\n  \
           audit-verify [--json]    Verify tamper-evident hash chain in logs/audit.jsonl\n  \
           compliance [--format csv] Export SOC 2 / ISO compliance report (json or csv)\n  \
           bench [--json]           Benchmark local gzip & XChaCha20-Poly1305 throughput\n  \
           diag-bundle [out.json]   Generate redacted local-only diagnostic bundle\n  \
           decrypt <in> <out>       Decrypt a .cbenc backup standalone (with vault or --recovery-key)\n  \
           config export            Export secret-free connections, schedules, and retention JSON\n  \
           config import-env <file> Import database URLs from a .env file\n  \
           scrub                    Verify SHA-256 manifests across all stored snapshots\n  \
           pin / unpin <id>         Set or clear legal-hold pin on a snapshot\n  \
           freeze                   Activate Forensic Freeze mode and pin evidence snapshots\n  \
           drill <id> <url>         Restore snapshot into a scratch DB and measure RTO\n  \
           service <action>         Manage native headless OS service (install|uninstall|status)\n  \
           list [--json]            List connections, schedules, and recent backups\n  \
           agent-init               Generate VPS pairing key and chronobase-agent.json (0600)\n  \
           pull <vps-name-or-id>    Pull a verified encrypted backup from a configured VPS peer\n\n\
         OPTIONS:\n  \
           --headless               Run background scheduler without GUI\n  \
           --web                    Run embedded headless web UI, REST API, and Prometheus /metrics\n  \
           --token <secret>         Require Bearer token for --web /api/* endpoints\n  \
           --tray                   Start GUI minimized to system tray\n  \
           --agent                  Run the secure VPS Pull Agent TCP server\n  \
           --bind <host:port>       Override VPS agent listen address (default: {DEFAULT_AGENT_BIND})\n  \
           --allow-ip <ip>          Allowlist client IP for --agent (repeatable)\n  \
           --allow-url <url>        Pin allowed DB URL for agent-init / --agent (repeatable)\n  \
           --allow-any-url          Allow client-supplied DB URLs on --agent (unsafe)\n  \
           --data-dir <path>        Override data directory (or set CHRONOBASE_HOME)\n  \
           -h, --help               Print this help message\n  \
           -V, --version            Print version",
        env!("CARGO_PKG_VERSION")
    );
}

fn run_cli_list(state: &AppState, json_out: bool) -> ExitCode {
    let conns = match state.connection_service.list_filtered(None, None) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Error reading connections: {e}");
            return ExitCode::FAILURE;
        }
    };
    let scheds = match state.schedule_service.list() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Error reading schedules: {e}");
            return ExitCode::FAILURE;
        }
    };
    let backups = match state.backup_service.list_filtered(None, None, None) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Error reading backups: {e}");
            return ExitCode::FAILURE;
        }
    };

    if json_out {
        let payload = serde_json::json!({
            "connections": conns.iter().map(|c| serde_json::json!({
                "id": c.id,
                "name": c.name,
                "group": c.group_name,
                "type": c.db_type.as_str(),
                "url": c.url.masked(),
            })).collect::<Vec<_>>(),
            "schedules": scheds,
            "backups": backups,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
        );
        return ExitCode::SUCCESS;
    }

    println!("Connections ({}):", conns.len());
    for c in &conns {
        println!(
            "  [{}] {} | group={} | type={} | url={}",
            c.id,
            c.name,
            c.group_name,
            c.db_type.as_str(),
            c.url.masked()
        );
    }

    println!("\nSchedules ({}):", scheds.len());
    for s in &scheds {
        println!(
            "  [{}] {} | group={} | cron=\"{}\" | enabled={} | last_run={}",
            s.id,
            s.name,
            s.group_name,
            s.cron_expr,
            s.enabled,
            s.last_run.as_deref().unwrap_or("never")
        );
    }

    println!("\nRecent Backups (showing up to 10 of {}):", backups.len());
    for b in backups.iter().take(10) {
        println!(
            "  [{}] {} | {} | {} | {} bytes | {}",
            b.id,
            b.connection_name,
            b.status.as_str(),
            b.created_at,
            b.file_size,
            b.file_path
        );
    }

    ExitCode::SUCCESS
}

fn run_cli_backup(state: Arc<AppState>, group: &str) -> ExitCode {
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("Failed to initialize runtime: {e}");
            return ExitCode::FAILURE;
        }
    };

    let results: Result<Vec<BackupRunResult>, _> =
        rt.block_on(state.bridge_service.backup_all_in_group(group));
    if let Err(e) = state.store.flush_now() {
        eprintln!("Warning: failed to flush store: {e}");
    }

    match results {
        Ok(list) if list.is_empty() => {
            println!("No connections matched group '{group}'.");
            ExitCode::SUCCESS
        }
        Ok(list) => {
            let mut any_failed = false;
            for r in &list {
                match r.entry.status {
                    BackupStatus::Success => {
                        println!(
                            "OK     {} ({} bytes) -> {}",
                            r.connection_name, r.entry.file_size, r.entry.file_path
                        );
                    }
                    BackupStatus::Failed => {
                        any_failed = true;
                        eprintln!(
                            "FAILED {} -> {}",
                            r.connection_name,
                            r.entry.error_msg.as_deref().unwrap_or("unknown error")
                        );
                    }
                }
            }
            if !any_failed {
                let mut seen = std::collections::HashSet::new();
                for r in list
                    .iter()
                    .filter(|r| r.entry.status == BackupStatus::Success)
                {
                    if seen.insert(r.connection_id)
                        && let Err(e) = rt.block_on(
                            state
                                .retention_service
                                .run_for_endpoint(r.entry.source_kind, r.connection_id),
                        )
                    {
                        eprintln!("Warning: post-backup retention failed: {e}");
                    }
                }
                let _ = state.store.flush_now();
            }
            if any_failed {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(e) => {
            eprintln!("Backup failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run_headless(state: Arc<AppState>) -> ExitCode {
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("Failed to initialize runtime: {e}");
            return ExitCode::FAILURE;
        }
    };

    rt.block_on(async move {
        let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
        let flush_handle =
            JsonStore::spawn_flush_loop(Arc::clone(&state.store), shutdown_rx.clone());
        let sched_handle = Arc::clone(&state.schedule_runner).spawn(shutdown_rx);

        tracing::info!(
            data_dir = %state.store.data_dir().display(),
            "ChronoBase headless scheduler started"
        );

        if state.settings_service.get().retention.enabled {
            match state.retention_service.run().await {
                Ok(report) => tracing::info!(
                    deleted = report.deleted_count,
                    bytes_freed = report.bytes_freed,
                    errors = report.errors.len(),
                    "startup retention cleanup finished"
                ),
                Err(err) => tracing::error!(error = %err, "startup retention cleanup failed"),
            }
        }

        wait_for_shutdown_signal().await;
        tracing::info!("shutdown signal received, flushing store");

        let _ = shutdown_tx.send(true);
        let _ = sched_handle.await;
        let _ = flush_handle.await;
        if let Err(e) = state.store.flush_now() {
            tracing::error!(error = %e, "final store flush failed");
            return ExitCode::FAILURE;
        }
        ExitCode::SUCCESS
    })
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut sigterm = signal(SignalKind::terminate()).ok();
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = async {
                if let Some(ref mut s) = sigterm {
                    s.recv().await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {}
        }
    }
    #[cfg(not(unix))]
    {
        // Intentionally ignore: ctrl_c future only errors on platform signal failure.
        let _ = tokio::signal::ctrl_c().await;
    }
}

fn run_cli_agent_init(
    data_dir: &std::path::Path,
    bind: Option<&str>,
    allow_urls: Vec<String>,
) -> ExitCode {
    match init_agent_config(data_dir, bind) {
        Ok((path, key, fingerprint)) => {
            if !allow_urls.is_empty()
                && let Err(e) = save_agent_allowed_urls(data_dir, &allow_urls)
            {
                eprintln!("Warning: failed to save allowed_urls: {e}");
            }
            let bind_str = bind.unwrap_or(DEFAULT_AGENT_BIND);
            println!("ChronoBase VPS Agent initialized: {}", path.display());
            println!("Bind address:        {bind_str}");
            println!("SHA-256 fingerprint: {fingerprint}");
            println!("Pairing key (copy into ChronoBase -> VPS & Migrate -> Add VPS):");
            println!("  {}", key.expose());
            println!();
            println!("Start the VPS agent with:");
            println!(
                "  chronobase --agent --bind {bind_str} --data-dir {}",
                data_dir.display()
            );
            println!(
                "Note: Pin allowed DB URLs via --allow-url <url> or `allowed_urls` in chronobase-agent.json."
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Failed to initialize VPS agent config: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run_cli_agent(
    data_dir: PathBuf,
    bind: Option<String>,
    allow_ips: Vec<String>,
    allow_urls: Vec<String>,
    allow_any_url: bool,
) -> ExitCode {
    let mut config = match load_agent_config(&data_dir, bind.as_deref(), allow_ips) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    if !allow_urls.is_empty() {
        config.allowed_urls = allow_urls;
    }
    if allow_any_url {
        config.allow_client_urls = true;
    }

    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("Failed to initialize runtime: {e}");
            return ExitCode::FAILURE;
        }
    };

    rt.block_on(async move {
        let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
        println!(
            "ChronoBase VPS Pull Agent listening on {} (data_dir: {})",
            config.bind_addr,
            data_dir.display()
        );
        tokio::select! {
            res = run_agent_server(data_dir, config, shutdown_rx) => {
                if let Err(err) = res {
                    eprintln!("VPS agent exited with error: {err}");
                    return ExitCode::FAILURE;
                }
                ExitCode::SUCCESS
            }
            () = wait_for_shutdown_signal() => {
                tracing::info!("shutdown signal received, stopping VPS agent");
                let _ = shutdown_tx.send(true);
                ExitCode::SUCCESS
            }
        }
    })
}

fn run_cli_pull(state: Arc<AppState>, target: &str) -> ExitCode {
    let peers = match state.bridge_service.list_peers() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Failed to read VPS peers: {e}");
            return ExitCode::FAILURE;
        }
    };

    let peer_id = if let Ok(id) = target.parse::<u64>() {
        peers.iter().find(|p| p.id == id).map(|p| p.id)
    } else {
        peers
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(target))
            .map(|p| p.id)
    };

    let Some(peer_id) = peer_id else {
        eprintln!("No VPS peer found matching '{target}'.");
        return ExitCode::FAILURE;
    };

    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("Failed to initialize runtime: {e}");
            return ExitCode::FAILURE;
        }
    };

    rt.block_on(async move {
        let exit = match state.bridge_service.pull_from_vps(peer_id).await {
            Ok(res) => {
                println!(
                    "OK {} -> {} ({} bytes, remote staging deleted: {}, migrated to local DB: {})",
                    res.peer_name,
                    res.entry.file_path,
                    res.entry.file_size,
                    res.remote_deleted,
                    res.restored_to_local_db
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("VPS pull failed: {e}");
                ExitCode::FAILURE
            }
        };
        if let Err(e) = state.store.flush_now() {
            eprintln!("Warning: failed to flush store: {e}");
        }
        exit
    })
}

fn run_cli_cleanup(state: Arc<AppState>, dry_run: bool) -> ExitCode {
    if dry_run {
        return match state.retention_service.preview() {
            Ok(plan) => {
                for cand in &plan.candidates {
                    println!(
                        "DRY-RUN DELETE #{} [{}] {} ({} bytes)",
                        cand.entry.id,
                        cand.reason.as_str(),
                        cand.entry.file_path,
                        cand.entry.file_size
                    );
                }
                println!(
                    "Preview: {} snapshot(s), {} would be freed.",
                    plan.to_delete.len(),
                    ui::fmt_size(plan.bytes_freed)
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("Retention preview failed: {e}");
                ExitCode::FAILURE
            }
        };
    }

    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("Failed to initialize runtime: {e}");
            return ExitCode::FAILURE;
        }
    };

    let res = rt.block_on(state.retention_service.run());
    if let Err(e) = state.store.flush_now() {
        eprintln!("Warning: failed to flush store: {e}");
    }

    match res {
        Ok(report) => {
            println!(
                "Deleted {} snapshot(s), freed {}.",
                report.deleted_count,
                ui::fmt_size(report.bytes_freed)
            );
            if !report.errors.is_empty() {
                for err in &report.errors {
                    eprintln!("Error: {err}");
                }
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Retention cleanup failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let parsed = match parse_args() {
        Ok(a) => a,
        Err(msg) => {
            attach_parent_console_if_needed(false);
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };

    let is_gui = matches!(parsed.action, CliAction::Gui { .. });
    attach_parent_console_if_needed(is_gui);
    init_tracing();

    match parsed.action {
        CliAction::Help => {
            print_help();
            return ExitCode::SUCCESS;
        }
        CliAction::Version => {
            println!("chronobase {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        #[cfg(feature = "ui-snapshots")]
        CliAction::UiSnapshots { out_dir } => {
            return ui::snapshots::run_ui_snapshots(&out_dir);
        }
        _ => {}
    }

    let data_dir = match platform::resolve_data_dir(parsed.data_dir.as_deref()) {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!("Failed to resolve data directory: {e}");
            return ExitCode::FAILURE;
        }
    };

    match parsed.action {
        CliAction::AgentInit { bind, allow_urls } => {
            return run_cli_agent_init(&data_dir, bind.as_deref(), allow_urls);
        }
        CliAction::Agent {
            bind,
            allow_ips,
            allow_urls,
            allow_any_url,
        } => {
            return run_cli_agent(data_dir, bind, allow_ips, allow_urls, allow_any_url);
        }
        CliAction::Service { subcommand } => {
            return run_cli_service(&data_dir, &subcommand);
        }
        _ => {}
    }

    let state = match AppState::build(&data_dir) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("Failed to initialize ChronoBase store: {e}");
            return ExitCode::FAILURE;
        }
    };

    match parsed.action {
        CliAction::List { json } => run_cli_list(&state, json),
        CliAction::PullVps { target } => run_cli_pull(state, &target),
        CliAction::BackupAll => run_cli_backup(state, ALL_GROUPS),
        CliAction::BackupGroup(group) => run_cli_backup(state, &group),
        CliAction::BackupConn(cid) => run_cli_backup_conn(state, cid),
        CliAction::Cleanup { dry_run } => run_cli_cleanup(state, dry_run),
        CliAction::Scrub => run_cli_scrub(&state),
        CliAction::Doctor { json } => run_cli_doctor(state, json),
        CliAction::AuditVerify { json } => run_cli_audit_verify(&state, json),
        CliAction::Compliance { csv } => run_cli_compliance(&state, csv),
        CliAction::Bench { json } => run_cli_bench(json),
        CliAction::DiagBundle { out_path } => run_cli_diag_bundle(state, out_path.as_deref()),
        CliAction::Decrypt {
            input,
            output,
            recovery_key,
        } => run_cli_decrypt(&data_dir, &input, &output, recovery_key.as_deref()),
        CliAction::Web { bind, token } => run_cli_web(state, bind, token),
        CliAction::ConfigExport => run_cli_config_export(&state),
        CliAction::ConfigImportEnv { path } => run_cli_config_import_env(&state, &path),
        CliAction::Pin { backup_id, pinned } => run_cli_pin(&state, backup_id, pinned),
        CliAction::Freeze => run_cli_freeze(state),
        CliAction::Drill {
            backup_id,
            scratch_url,
        } => run_cli_drill(state, backup_id, &scratch_url),
        CliAction::Headless => run_headless(state),
        CliAction::Gui { start_in_tray } => ui::run_gui(state, start_in_tray),
        // Always intercepted above, before AppState::build; kept here only for exhaustiveness.
        #[cfg(feature = "ui-snapshots")]
        CliAction::UiSnapshots { out_dir } => ui::snapshots::run_ui_snapshots(&out_dir),
        CliAction::Help
        | CliAction::Version
        | CliAction::AgentInit { .. }
        | CliAction::Agent { .. }
        | CliAction::Service { .. } => ExitCode::SUCCESS,
    }
}

fn run_cli_scrub(state: &AppState) -> ExitCode {
    let repo = chronobase_core::backup::StoreBackupRepository::new(Arc::clone(&state.store));
    let report = chronobase_core::backup::scrub_all_backups(&state.store, &repo);
    println!(
        "Scrub complete: checked={}, ok={}, no_manifest={}, missing={}, corrupted={}",
        report.checked,
        report.verified_ok,
        report.no_manifest,
        report.missing,
        report.corrupted.len()
    );
    for fail in &report.corrupted {
        eprintln!(
            "CORRUPT #{} ({}): {}",
            fail.backup_id, fail.file_path, fail.reason
        );
    }
    if report.corrupted.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn run_cli_backup_conn(state: Arc<AppState>, conn_id: u64) -> ExitCode {
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Runtime error: {e}");
            return ExitCode::FAILURE;
        }
    };
    match rt.block_on(state.backup_service.backup_connection(conn_id)) {
        Ok(r) if r.entry.status == BackupStatus::Success => {
            println!(
                "Backup succeeded: {} -> {} ({})",
                r.connection_name,
                r.entry.file_path,
                ui::fmt_size(r.entry.file_size)
            );
            ExitCode::SUCCESS
        }
        Ok(r) => {
            eprintln!(
                "Backup failed for {}: {}",
                r.connection_name,
                r.entry.error_msg.unwrap_or_else(|| "unknown error".into())
            );
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("Backup error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run_cli_doctor(state: Arc<AppState>, json_out: bool) -> ExitCode {
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Runtime error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let tools = rt.block_on(state.tool_discovery.status());
    let report = chronobase_core::system::run_doctor(&state.store, &tools);
    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        println!(
            "ChronoBase Doctor ({}):",
            if report.healthy {
                "HEALTHY"
            } else {
                "ISSUES FOUND"
            }
        );
        for c in &report.checks {
            println!(
                "  [{}] {}: {}",
                if c.ok { "OK" } else { "FAIL" },
                c.name,
                c.detail
            );
        }
    }
    if report.healthy {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn run_cli_config_export(state: &AppState) -> ExitCode {
    match chronobase_core::system::export_sanitized_config(&state.store) {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Config export failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run_cli_config_import_env(state: &AppState, path: &std::path::Path) -> ExitCode {
    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to read {}: {e}", path.display());
            return ExitCode::FAILURE;
        }
    };
    let found = chronobase_core::system::parse_env_database_urls(&raw);
    if found.is_empty() {
        println!("No database URLs found in {}", path.display());
        return ExitCode::SUCCESS;
    }
    let mut imported = 0usize;
    for db in found {
        let res =
            state
                .connection_service
                .create(chronobase_core::connection::CreateConnectionInput {
                    name: db.var_name.clone(),
                    group_name: "Imported".into(),
                    db_type: db.db_type,
                    url: chronobase_core::secret::Secret::new(db.url),
                    notes: format!("Imported from {}", path.display()),
                    retention: None,
                    backup_timeout_secs: None,
                    pg_format: Default::default(),
                    pg_jobs: None,
                    include_globals: false,
                });
        match res {
            Ok(c) => {
                println!(
                    "Imported [{}] {} ({})",
                    c.id,
                    c.name,
                    c.db_type.display_name()
                );
                imported += 1;
            }
            Err(e) => eprintln!("Skipped {}: {e}", db.var_name),
        }
    }
    println!("Imported {imported} connection(s).");
    ExitCode::SUCCESS
}

fn run_cli_audit_verify(state: &AppState, json_out: bool) -> ExitCode {
    match chronobase_core::store::verify_audit_log_chain(state.store.data_dir()) {
        Ok(count) => {
            if json_out {
                println!(r#"{{"valid":true,"entries_verified":{count}}}"#);
            } else {
                println!("Audit hash chain VERIFIED ({count} entries).");
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            if json_out {
                let body = serde_json::json!({ "valid": false, "error": err }).to_string();
                println!("{body}");
            } else {
                eprintln!("AUDIT CHAIN TAMPERED: {err}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run_cli_compliance(state: &AppState, csv: bool) -> ExitCode {
    let report = chronobase_core::system::generate_compliance_report(&state.store);
    if csv {
        print!(
            "{}",
            chronobase_core::system::compliance_report_to_csv(&report)
        );
    } else {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string())
        );
    }
    ExitCode::SUCCESS
}

fn run_cli_web(state: Arc<AppState>, bind: Option<String>, token: Option<String>) -> ExitCode {
    let addr = bind.unwrap_or_else(|| "127.0.0.1:8080".to_string());
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Runtime error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let conn_repo = Arc::new(chronobase_core::connection::StoreConnectionRepository::new(
        Arc::clone(&state.store),
    ));
    let (_tx, rx) = tokio::sync::watch::channel(false);
    let res = rt.block_on(chronobase_core::web::run_web_server(
        &addr,
        token,
        chronobase_core::web::ApiRole::Admin,
        Arc::clone(&state.store),
        conn_repo,
        Arc::clone(&state.backup_service),
        rx,
    ));
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Web server failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run_cli_bench(json_out: bool) -> ExitCode {
    let report = chronobase_core::system::run_local_bench();
    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        println!(
            "ChronoBase Bench (4 MiB): gzip={} MB/s (ratio={}) | XChaCha20-Poly1305={} MB/s",
            report.gzip_mb_per_sec, report.gzip_ratio, report.xchacha20_mb_per_sec
        );
    }
    ExitCode::SUCCESS
}

fn run_cli_diag_bundle(state: Arc<AppState>, out_path: Option<&std::path::Path>) -> ExitCode {
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Runtime error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let tools = rt.block_on(state.tool_discovery.status());
    let bundle = chronobase_core::system::build_diagnostic_bundle(
        &state.store,
        &tools,
        env!("CARGO_PKG_VERSION"),
    );
    let json = serde_json::to_string_pretty(&bundle).unwrap_or_else(|_| "{}".to_string());
    if let Some(path) = out_path {
        if let Err(e) = std::fs::write(path, json.as_bytes()) {
            eprintln!("Failed to write diagnostic bundle: {e}");
            return ExitCode::FAILURE;
        }
        println!("Wrote redacted diagnostic bundle to {}", path.display());
    } else {
        println!("{json}");
    }
    ExitCode::SUCCESS
}

fn run_cli_decrypt(
    data_dir: &std::path::Path,
    input: &std::path::Path,
    output: &std::path::Path,
    recovery_key: Option<&str>,
) -> ExitCode {
    use chronobase_core::security::{
        decrypt_cbenc_to_file, default_secret_vault, get_or_init_master_key, parse_recovery_key,
        unwrap_master_key_with_recovery,
    };
    let vault = default_secret_vault(data_dir);
    let master_key = if let Some(rk_str) = recovery_key {
        let rk = match parse_recovery_key(rk_str) {
            Ok(k) => k,
            Err(e) => {
                eprintln!("Invalid recovery key: {e}");
                return ExitCode::FAILURE;
            }
        };
        let wrapped_json = match vault.get_secret("master_kek_recovery_wrapped") {
            Ok(Some(j)) => j,
            _ => {
                eprintln!("No wrapped recovery payload found in vault for {data_dir:?}");
                return ExitCode::FAILURE;
            }
        };
        let wrapped: chronobase_core::security::WrappedDek =
            match serde_json::from_str(&wrapped_json) {
                Ok(w) => w,
                Err(e) => {
                    eprintln!("Corrupt wrapped recovery payload: {e}");
                    return ExitCode::FAILURE;
                }
            };
        match unwrap_master_key_with_recovery(&wrapped, &rk) {
            Ok(k) => k,
            Err(e) => {
                eprintln!("Failed to unwrap master key: {e}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        match get_or_init_master_key(vault.as_ref()) {
            Ok((k, _)) => k,
            Err(e) => {
                eprintln!("Failed to load master key from vault: {e}");
                return ExitCode::FAILURE;
            }
        }
    };

    match decrypt_cbenc_to_file(input, output, &master_key) {
        Ok(()) => {
            println!(
                "Decrypted {} -> {} (SHA-256 verified)",
                input.display(),
                output.display()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Decryption failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run_cli_pin(state: &AppState, backup_id: u64, pinned: bool) -> ExitCode {
    match state.backup_service.set_pinned(backup_id, pinned) {
        Ok(entry) => {
            println!(
                "Snapshot #{} ({}) is now {}",
                entry.id,
                entry.connection_name,
                if entry.pinned {
                    "PINNED (legal hold)"
                } else {
                    "unpinned"
                }
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Failed to update pin: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run_cli_freeze(state: Arc<AppState>) -> ExitCode {
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Runtime error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let res = rt.block_on(state.backup_service.forensic_freeze());
    match res {
        Ok(results) => {
            println!(
                "FORENSIC FREEZE ACTIVE: {} evidence snapshots captured & pinned.",
                results.len()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Forensic freeze failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run_cli_drill(state: Arc<AppState>, backup_id: u64, scratch_url: &str) -> ExitCode {
    let entry = match state
        .backup_service
        .list_filtered(None, None, None)
        .ok()
        .and_then(|l| l.into_iter().find(|b| b.id == backup_id))
    {
        Some(e) => e,
        None => {
            eprintln!("Backup #{backup_id} not found");
            return ExitCode::FAILURE;
        }
    };
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Runtime error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let secret_url = chronobase_core::secret::Secret::new(scratch_url.to_string());
    let res = rt.block_on(chronobase_core::drill::run_restore_drill(
        state.backup_service.as_ref(),
        state.tool_discovery.as_ref(),
        state.store.data_dir(),
        backup_id,
        entry.db_type,
        &secret_url,
        &[],
    ));
    match res {
        Ok(r) => {
            println!(
                "Restore drill #{}: passed={} duration={}ms",
                r.backup_id, r.passed, r.duration_ms
            );
            if let Some(err) = r.error {
                eprintln!("Error: {err}");
                return ExitCode::FAILURE;
            }
            if r.passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(e) => {
            eprintln!("Restore drill failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run_cli_service(data_dir: &std::path::Path, subcommand: &str) -> ExitCode {
    match subcommand {
        "install" => match platform::install_headless_service(data_dir) {
            Ok(msg) => {
                println!("{msg}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("Failed to install background service: {e}");
                ExitCode::FAILURE
            }
        },
        "uninstall" => match platform::uninstall_headless_service() {
            Ok(msg) => {
                println!("{msg}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("Failed to uninstall background service: {e}");
                ExitCode::FAILURE
            }
        },
        "status" => {
            let status = platform::headless_service_status();
            println!("ChronoBase headless service: {status}");
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("Unknown service subcommand '{other}'. Use: install | uninstall | status");
            ExitCode::from(2)
        }
    }
}
