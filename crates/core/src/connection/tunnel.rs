//! SSH bastion tunnel helper using the OS `ssh` client (P2-13).

use std::net::TcpListener;
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::process::{Child, Command};

use crate::connection::ConnectionError;

/// Optional SSH bastion / tunnel configuration for private databases.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshTunnelConfig {
    /// Enable SSH port forwarding before connecting.
    #[serde(default)]
    pub enabled: bool,
    /// Bastion SSH host.
    #[serde(default)]
    pub host: String,
    /// Bastion SSH port (default `22`).
    #[serde(default = "default_ssh_port")]
    pub port: u16,
    /// Bastion SSH username.
    #[serde(default)]
    pub user: String,
    /// Optional path to private key (`~/.ssh/id_ed25519`).
    #[serde(default)]
    pub key_path: Option<String>,
    /// Target database host as reachable from the bastion (e.g., `10.0.1.5` or RDS endpoint).
    #[serde(default)]
    pub remote_host: String,
    /// Target database port on the remote host (e.g., `5432` or `27017`).
    #[serde(default = "default_pg_port")]
    pub remote_port: u16,
}

fn default_ssh_port() -> u16 {
    22
}

fn default_pg_port() -> u16 {
    5432
}

/// Active SSH port-forward process; kills the tunnel child process on drop.
pub struct SshTunnelGuard {
    child: Child,
    /// Local bound port (`127.0.0.1:<local_port>`).
    pub local_port: u16,
}

impl SshTunnelGuard {
    /// Opens an `ssh -N -L` local port forward and waits briefly for the socket to bind.
    pub async fn open(cfg: &SshTunnelConfig) -> Result<Self, ConnectionError> {
        if cfg.host.trim().is_empty()
            || cfg.user.trim().is_empty()
            || cfg.remote_host.trim().is_empty()
        {
            return Err(ConnectionError::Validation(
                "SSH tunnel requires bastion host, user, and remote_host".into(),
            ));
        }

        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| {
            ConnectionError::Validation(format!("Failed to bind local tunnel port: {e}"))
        })?;
        let local_port = listener
            .local_addr()
            .map_err(|e| ConnectionError::Validation(e.to_string()))?
            .port();
        drop(listener);

        let forward = format!(
            "127.0.0.1:{local_port}:{}:{}",
            cfg.remote_host.trim(),
            cfg.remote_port
        );
        let mut cmd = Command::new("ssh");
        crate::platform::configure_background_command(&mut cmd);
        cmd.kill_on_drop(true)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .args([
                "-N",
                "-L",
                &forward,
                "-p",
                &cfg.port.to_string(),
                "-o",
                "ExitOnForwardFailure=yes",
                "-o",
                "BatchMode=yes",
                "-o",
                "StrictHostKeyChecking=accept-new",
            ]);
        if let Some(ref key) = cfg.key_path
            && !key.trim().is_empty()
        {
            cmd.arg("-i").arg(key.trim());
        }
        cmd.arg(format!("{}@{}", cfg.user.trim(), cfg.host.trim()));

        let child = cmd
            .spawn()
            .map_err(|e| ConnectionError::Validation(format!("Failed to spawn ssh tunnel: {e}")))?;

        // Poll up to 4s for the forwarded local port to accept TCP connections.
        for _ in 0..40 {
            if tokio::net::TcpStream::connect(("127.0.0.1", local_port))
                .await
                .is_ok()
            {
                return Ok(Self { child, local_port });
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        Err(ConnectionError::Validation(
            "SSH tunnel failed to establish within 4 seconds".into(),
        ))
    }
}

impl Drop for SshTunnelGuard {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

/// Rewrites `host[:port]` in a `scheme://[userinfo@]host[:port]/...` URI to `127.0.0.1:<local_port>`.
pub fn rewrite_url_for_local_tunnel(raw_url: &str, local_port: u16) -> String {
    let Some(scheme_end) = raw_url.find("://") else {
        return raw_url.to_string();
    };
    let prefix = &raw_url[..scheme_end + 3];
    let rest = &raw_url[scheme_end + 3..];
    let (auth, after_auth) = match rest.find('@') {
        Some(at) => (&rest[..=at], &rest[at + 1..]),
        None => ("", rest),
    };
    let suffix = match after_auth.find(['/', '?']) {
        Some(idx) => &after_auth[idx..],
        None => "",
    };
    format!("{prefix}{auth}127.0.0.1:{local_port}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_postgres_url_preserving_credentials_and_db() {
        let url = "postgresql://alice:s3cr3t@prod-rds.internal:5432/ledger?sslmode=require";
        let rewritten = rewrite_url_for_local_tunnel(url, 55123);
        assert_eq!(
            rewritten,
            "postgresql://alice:s3cr3t@127.0.0.1:55123/ledger?sslmode=require"
        );
    }
}
