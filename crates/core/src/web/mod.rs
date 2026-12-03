//! Lightweight embedded HTTP server (`--web`) providing a headless web UI,
//! scoped Bearer-token REST API with RBAC, and Prometheus `/metrics` (P4-01, P4-02, P4-03, P4-07).

use std::sync::Arc;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::watch;

use crate::backup::{BackupService, BackupStatus};
use crate::connection::ConnectionRepository;
use crate::constant::ALL_GROUPS;
use crate::store::{JsonStore, append_audit_event, verify_audit_log_chain};
use subtle::ConstantTimeEq;

/// Scoped RBAC role for `--web` API requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiRole {
    /// Read-only status, metrics, and compliance queries.
    Viewer,
    /// Can trigger backups in addition to Viewer permissions.
    Operator,
    /// Full administrative access.
    Admin,
}

/// Runs the embedded HTTP server on `bind_addr` until `shutdown_rx` signals.
pub async fn run_web_server(
    bind_addr: &str,
    bearer_token: Option<String>,
    role: ApiRole,
    store: Arc<JsonStore>,
    conn_repo: Arc<dyn ConnectionRepository>,
    backup_service: Arc<dyn BackupService>,
    mut shutdown_rx: watch::Receiver<bool>,
) -> std::io::Result<()> {
    let listener = TcpListener::bind(bind_addr).await?;
    tracing::info!(addr = %bind_addr, "ChronoBase --web server listening");

    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let Ok((mut stream, peer)) = accepted else { continue };
                let st = Arc::clone(&store);
                let cr = Arc::clone(&conn_repo);
                let bs = Arc::clone(&backup_service);
                let tok = bearer_token.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 8192];
                    let Ok(n) = stream.read(&mut buf).await else { return };
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let mut lines = req.lines();
                    let first = lines.next().unwrap_or_default();
                    let mut parts = first.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let path = parts.next().unwrap_or("/");

                    // Bearer token auth for `/api/*` when configured.
                    if path.starts_with("/api/")
                        && let Some(ref expected) = tok
                    {
                        let auth_ok = req.lines().any(|l| {
                            let lower = l.to_ascii_lowercase();
                            if lower.starts_with("authorization:") {
                                let val = l.split_once(':').map(|(_, v)| v.trim()).unwrap_or("");
                                let supplied = val.strip_prefix("Bearer ").unwrap_or("");
                                bool::from(supplied.as_bytes().ct_eq(expected.as_bytes()))
                            } else {
                                false
                            }
                        });
                        if !auth_ok {
                            let _ = write_http(&mut stream, "401 Unauthorized", "application/json", r#"{"error":"unauthorized"}"#).await;
                            return;
                        }
                    }

                    match (method, path) {
                        ("GET", "/") => {
                            let html = render_dashboard_html(&st);
                            let _ = write_http(&mut stream, "200 OK", "text/html; charset=utf-8", &html).await;
                        }
                        ("GET", "/favicon.svg") => {
                            let svg = include_str!("../../../../logo/favicon.svg");
                            let _ = write_http(&mut stream, "200 OK", "image/svg+xml", svg).await;
                        }
                        ("GET", "/metrics") => {
                            let metrics = render_prometheus_metrics(&st);
                            let _ = write_http(&mut stream, "200 OK", "text/plain; version=0.0.4", &metrics).await;
                        }
                        ("GET", "/api/v1/status") | ("GET", "/api/v1/mcp/health") => {
                            let report = crate::system::generate_compliance_report(&st);
                            let body = serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".into());
                            let _ = write_http(&mut stream, "200 OK", "application/json", &body).await;
                        }
                        ("GET", "/api/v1/connections") => {
                            let list = cr.list().unwrap_or_default();
                            let safe: Vec<_> = list.iter().map(|c| serde_json::json!({
                                "id": c.id,
                                "name": c.name,
                                "group": c.group_name,
                                "type": c.db_type.as_str(),
                            })).collect();
                            let body = serde_json::to_string(&safe).unwrap_or_else(|_| "[]".into());
                            let _ = write_http(&mut stream, "200 OK", "application/json", &body).await;
                        }
                        ("POST", "/api/v1/backup/all") => {
                            if role == ApiRole::Viewer {
                                let _ = write_http(&mut stream, "403 Forbidden", "application/json", r#"{"error":"insufficient role"}"#).await;
                                return;
                            }
                            append_audit_event(st.data_dir(), "web_api_backup_all", &format!("peer={peer}"));
                            match bs.backup_group(ALL_GROUPS).await {
                                Ok(res) => {
                                    let ok = res.iter().filter(|r| r.entry.status == BackupStatus::Success).count();
                                    let body = format!(r#"{{"total":{},"succeeded":{ok}}}"#, res.len());
                                    let _ = write_http(&mut stream, "200 OK", "application/json", &body).await;
                                }
                                Err(e) => {
                                    let body = serde_json::json!({ "error": e.to_string() }).to_string();
                                    let _ = write_http(&mut stream, "500 Internal Server Error", "application/json", &body).await;
                                }
                            }
                        }
                        _ => {
                            let _ = write_http(&mut stream, "404 Not Found", "application/json", r#"{"error":"not found"}"#).await;
                        }
                    }
                });
            }
            changed = shutdown_rx.changed() => {
                if changed.is_err() || *shutdown_rx.borrow() {
                    break;
                }
            }
        }
    }
    Ok(())
}

async fn write_http(
    stream: &mut tokio::net::TcpStream,
    status: &str,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(resp.as_bytes()).await
}

/// Renders Prometheus exposition metrics for ChronoBase.
pub fn render_prometheus_metrics(store: &JsonStore) -> String {
    store.read_with(|d| {
        let total = d.backups.len();
        let ok = d
            .backups
            .iter()
            .filter(|b| b.status == BackupStatus::Success)
            .count();
        let fail = total.saturating_sub(ok);
        let bytes: u64 = d
            .backups
            .iter()
            .filter(|b| b.status == BackupStatus::Success)
            .map(|b| b.file_size)
            .sum();
        let freeze = if d.settings.forensic_freeze { 1 } else { 0 };
        format!(
            "# TYPE chronobase_connections_total gauge\n\
             chronobase_connections_total {}\n\
             # TYPE chronobase_backups_total gauge\n\
             chronobase_backups_total {total}\n\
             # TYPE chronobase_backups_success_total gauge\n\
             chronobase_backups_success_total {ok}\n\
             # TYPE chronobase_backups_failed_total gauge\n\
             chronobase_backups_failed_total {fail}\n\
             # TYPE chronobase_storage_bytes gauge\n\
             chronobase_storage_bytes {bytes}\n\
             # TYPE chronobase_forensic_freeze gauge\n\
             chronobase_forensic_freeze {freeze}\n",
            d.connections.len()
        )
    })
}

fn render_dashboard_html(store: &JsonStore) -> String {
    let audit_ok = verify_audit_log_chain(store.data_dir()).is_ok();
    store.read_with(|d| {
        let ok = d
            .backups
            .iter()
            .filter(|b| b.status == BackupStatus::Success)
            .count();
        format!(
            "<!doctype html><html><head><meta charset='utf-8'><title>ChronoBase Web</title>\
             <link rel='icon' type='image/svg+xml' href='/favicon.svg'>\
             <style>body{{font-family:system-ui,sans-serif;background:#111;color:#eee;padding:2rem;max-width:780px;margin:auto}}\
             .card{{background:#1c1917;border:1px solid #292524;border-radius:10px;padding:1rem 1.25rem;margin-bottom:1rem}}\
             code{{color:#a5d8f0}}</style></head><body>\
             <h1>ChronoBase Headless Console</h1>\
             <div class='card'><strong>Connections:</strong> {} &nbsp;|&nbsp; <strong>Healthy Snapshots:</strong> {ok} &nbsp;|&nbsp; <strong>Audit Chain:</strong> {}</div>\
             <div class='card'>Endpoints: <code>GET /metrics</code> · <code>GET /api/v1/status</code> · <code>GET /api/v1/connections</code> · <code>POST /api/v1/backup/all</code></div>\
             </body></html>",
            d.connections.len(),
            if audit_ok { "VERIFIED" } else { "TAMPERED" }
        )
    })
}
