//! Outbound alert dispatchers and dead-man's switch HTTP heartbeat using OS `curl`.

use std::time::Duration;

use tokio::process::Command;

use crate::alerts::model::AlertConfig;

const ALERT_TIMEOUT: Duration = Duration::from_secs(15);

fn curl_bin() -> &'static str {
    #[cfg(windows)]
    {
        "curl.exe"
    }
    #[cfg(not(windows))]
    {
        "curl"
    }
}

async fn post_json(url: &str, body_json: &str) {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return;
    }
    let mut cmd = Command::new(curl_bin());
    cmd.kill_on_drop(true);
    crate::platform::configure_background_command(&mut cmd);
    cmd.args([
        "-fsSL",
        "--max-time",
        "12",
        "-X",
        "POST",
        "-H",
        "Content-Type: application/json",
        "-d",
        body_json,
        trimmed,
    ]);
    match tokio::time::timeout(ALERT_TIMEOUT, cmd.output()).await {
        Ok(Ok(out)) if out.status.success() => {}
        Ok(Ok(out)) => {
            tracing::warn!(
                status = %out.status,
                "outbound alert webhook returned non-success status"
            );
        }
        Ok(Err(err)) => tracing::warn!(error = %err, "failed to invoke curl for alert"),
        Err(_) => tracing::warn!("outbound alert webhook timed out"),
    }
}

/// Dispatches configured Slack, Discord, Telegram, and generic webhook alerts.
pub async fn dispatch_alerts(cfg: &AlertConfig, title: &str, message: &str, is_error: bool) {
    if !cfg.enabled {
        return;
    }
    if is_error && !cfg.notify_on_failure {
        return;
    }
    if !is_error && !cfg.notify_on_success {
        return;
    }

    let text = format!("[ChronoBase] {title}: {message}");

    if let Some(ref url) = cfg.webhook_url {
        let payload = serde_json::json!({
            "source": "chronobase",
            "level": if is_error { "error" } else { "info" },
            "title": title,
            "message": message,
        });
        post_json(url, &payload.to_string()).await;
    }

    if let Some(ref url) = cfg.slack_webhook_url {
        let payload = serde_json::json!({ "text": text });
        post_json(url, &payload.to_string()).await;
    }

    if let Some(ref url) = cfg.discord_webhook_url {
        let payload = serde_json::json!({ "content": text });
        post_json(url, &payload.to_string()).await;
    }

    if let (Some(token), Some(chat_id)) = (&cfg.telegram_bot_token, &cfg.telegram_chat_id)
        && !token.trim().is_empty()
        && !chat_id.trim().is_empty()
    {
        let api_url = format!("https://api.telegram.org/bot{}/sendMessage", token.trim());
        let payload = serde_json::json!({
            "chat_id": chat_id.trim(),
            "text": text,
        });
        post_json(&api_url, &payload.to_string()).await;
    }
}

/// Pings the configured dead-man's switch heartbeat URL (GET) after a successful backup.
pub async fn ping_heartbeat(url: &str) {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return;
    }
    let mut cmd = Command::new(curl_bin());
    cmd.kill_on_drop(true);
    crate::platform::configure_background_command(&mut cmd);
    cmd.args(["-fsSL", "--max-time", "10", trimmed]);
    match tokio::time::timeout(ALERT_TIMEOUT, cmd.output()).await {
        Ok(Ok(out)) if out.status.success() => {
            tracing::debug!("dead-man's switch heartbeat pinged");
        }
        Ok(Ok(out)) => {
            tracing::warn!(status = %out.status, "heartbeat ping returned non-success status");
        }
        Ok(Err(err)) => tracing::warn!(error = %err, "heartbeat ping failed"),
        Err(_) => tracing::warn!("heartbeat ping timed out"),
    }
}
