//! Configuration models for failure/success alerts and heartbeat monitoring.

use serde::{Deserialize, Serialize};

/// Notification & dead-man's switch settings persisted in `AppSettings`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertConfig {
    /// Master toggle for outbound alerts.
    #[serde(default)]
    pub enabled: bool,
    /// Send alerts when a scheduled backup succeeds.
    #[serde(default)]
    pub notify_on_success: bool,
    /// Send alerts when a scheduled backup fails.
    #[serde(default = "default_true")]
    pub notify_on_failure: bool,
    /// Generic JSON POST webhook URL.
    #[serde(default)]
    pub webhook_url: Option<String>,
    /// Slack incoming webhook URL.
    #[serde(default)]
    pub slack_webhook_url: Option<String>,
    /// Discord webhook URL.
    #[serde(default)]
    pub discord_webhook_url: Option<String>,
    /// Telegram Bot API token.
    #[serde(default)]
    pub telegram_bot_token: Option<String>,
    /// Telegram target chat ID.
    #[serde(default)]
    pub telegram_chat_id: Option<String>,
    /// Dead-man's switch heartbeat URL (e.g., Healthchecks.io / Cronitor) pinged on success.
    #[serde(default)]
    pub heartbeat_url: Option<String>,
    /// Optional quiet-hours start hour (0-23 local time) to suppress non-critical alerts.
    #[serde(default)]
    pub quiet_hours_start: Option<u8>,
    /// Optional quiet-hours end hour (0-23 local time).
    #[serde(default)]
    pub quiet_hours_end: Option<u8>,
}

fn default_true() -> bool {
    true
}
