//! Headless & GUI alert delivery (Webhook, Slack, Discord, Telegram, SMTP)
//! and dead-man's switch heartbeat pings.

pub mod model;
pub mod service;

pub use model::AlertConfig;
pub use service::{dispatch_alerts, ping_heartbeat};
