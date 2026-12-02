//! Setup tool status view-model mapping.

use slint::Weak;

use chronobase_core::platform;
use chronobase_core::store::AppSettings;
use chronobase_core::tools::ToolStatus;

use crate::ui::MainWindow;

/// Pushes discovered CLI tool status to both sidebar pills and the Setup page.
pub fn push_tools(weak: &Weak<MainWindow>, status: ToolStatus) {
    let weak = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        let Some(win) = weak.upgrade() else {
            return;
        };
        let pg_ready = status.has_pg();
        let mongo_ready = status.has_mongo();

        win.set_pg_ready(pg_ready);
        let pg_ver = status
            .versions
            .pg_dump
            .as_deref()
            .map(|v| format!(" (v{v})"))
            .unwrap_or_default();
        win.set_pg_path_text(
            status
                .pg_dump
                .as_ref()
                .map(|p| format!("Found{pg_ver}: {}", p.display()))
                .unwrap_or_else(|| "Not found — follow the steps below".to_string())
                .into(),
        );

        win.set_mongo_ready(mongo_ready);
        let mg_ver = status
            .versions
            .mongodump
            .as_deref()
            .map(|v| format!(" (v{v})"))
            .unwrap_or_default();
        win.set_mongo_path_text(
            status
                .mongodump
                .as_ref()
                .map(|p| format!("Found{mg_ver}: {}", p.display()))
                .unwrap_or_else(|| "Not found — follow the steps below".to_string())
                .into(),
        );
        win.set_recheck_busy(false);
    });
}

/// Pushes security, offsite S3, alerts, and native service status to the Setup page.
pub fn push_settings_and_service(weak: &Weak<MainWindow>, settings: &AppSettings) {
    let weak = weak.clone();
    let settings = settings.clone();
    let installed = platform::headless_service_status().starts_with("Installed");
    let _ = slint::invoke_from_event_loop(move || {
        let Some(win) = weak.upgrade() else {
            return;
        };
        win.set_sec_encrypt(settings.encrypt_at_rest);
        win.set_sec_compress(settings.compress_backups);
        win.set_sec_min_disk_mb(settings.min_free_disk_mb.to_string().into());
        win.set_s3_enabled(settings.s3.enabled);
        win.set_s3_endpoint(settings.s3.endpoint.into());
        win.set_s3_bucket(settings.s3.bucket.into());
        win.set_s3_region(settings.s3.region.into());
        win.set_s3_prefix(settings.s3.prefix.into());
        win.set_s3_access_key(settings.s3.access_key.into());
        win.set_s3_secret_key("".into());
        win.set_alert_webhook_url(settings.alerts.webhook_url.unwrap_or_default().into());
        win.set_alert_slack_url(settings.alerts.slack_webhook_url.unwrap_or_default().into());
        win.set_alert_discord_url(
            settings
                .alerts
                .discord_webhook_url
                .unwrap_or_default()
                .into(),
        );
        win.set_alert_telegram_token(
            settings
                .alerts
                .telegram_bot_token
                .unwrap_or_default()
                .into(),
        );
        win.set_alert_telegram_chat_id(settings.alerts.telegram_chat_id.unwrap_or_default().into());
        win.set_alert_heartbeat_url(settings.alerts.heartbeat_url.unwrap_or_default().into());
        win.set_service_installed(installed);
    });
}
