//! Desktop background tray & OS login startup settings service.

use std::sync::Arc;

use tokio::sync::Notify;

use crate::alerts::AlertConfig;
use crate::offsite::S3Config;
use crate::platform;
use crate::retention::{CleanupFrequency, RetentionPolicy};
use crate::schedule::parse_cron_expr;
use crate::security::{default_secret_vault, get_or_init_master_key};
use crate::store::{AppSettings, JsonStore};
use crate::system::SystemError;

/// Service interface for reading and updating desktop background, startup, retention,
/// encryption, offsite S3, and alert preferences.
pub trait SettingsService: Send + Sync {
    /// Returns the current [`AppSettings`], reconciling OS startup state.
    fn get(&self) -> AppSettings;

    /// Enables or disables hiding to the system tray on window close.
    fn set_run_in_background(&self, enabled: bool) -> Result<AppSettings, SystemError>;

    /// Registers or removes ChronoBase from OS login startup (`--tray`).
    fn set_run_on_startup(&self, enabled: bool) -> Result<AppSettings, SystemError>;

    /// Updates global backup retention policy & cleanup frequency, waking [`crate::schedule::ScheduleRunner`].
    fn update_retention(
        &self,
        retention: RetentionPolicy,
        cleanup_frequency: CleanupFrequency,
    ) -> Result<AppSettings, SystemError>;

    /// Updates encryption at rest, compression, disk-space preflight, and S3 offsite config.
    fn update_security_and_offsite(
        &self,
        encrypt_at_rest: bool,
        compress_backups: bool,
        min_free_disk_mb: u64,
        s3: S3Config,
    ) -> Result<(AppSettings, Option<String>), SystemError>;

    /// Updates outbound failure/success alerts and dead-man's switch heartbeat URL.
    fn update_alerts(&self, alerts: AlertConfig) -> Result<AppSettings, SystemError>;
}

/// Default [`SettingsService`] backed by [`JsonStore`] and OS startup helpers.
pub struct DefaultSettingsService {
    store: Arc<JsonStore>,
    schedule_reload: Option<Arc<Notify>>,
}

impl DefaultSettingsService {
    /// Creates a new [`DefaultSettingsService`].
    pub fn new(store: Arc<JsonStore>) -> Self {
        Self {
            store,
            schedule_reload: None,
        }
    }

    /// Attaches a [`Notify`] handle to wake [`crate::schedule::ScheduleRunner`] when retention frequency changes.
    pub fn with_schedule_reload(mut self, reload_notify: Arc<Notify>) -> Self {
        self.schedule_reload = Some(reload_notify);
        self
    }
}

impl SettingsService for DefaultSettingsService {
    fn get(&self) -> AppSettings {
        let mut settings = self.store.read_with(|d| d.settings.clone());
        settings.run_on_startup = platform::is_autostart_enabled();
        settings
    }

    fn set_run_in_background(&self, enabled: bool) -> Result<AppSettings, SystemError> {
        let updated = self.store.mutate_with(|d| {
            d.settings.run_in_background = enabled;
            d.settings.clone()
        });
        Ok(updated)
    }

    fn set_run_on_startup(&self, enabled: bool) -> Result<AppSettings, SystemError> {
        platform::set_autostart(enabled)?;
        let updated = self.store.mutate_with(|d| {
            d.settings.run_on_startup = enabled;
            d.settings.clone()
        });
        Ok(updated)
    }

    fn update_retention(
        &self,
        retention: RetentionPolicy,
        cleanup_frequency: CleanupFrequency,
    ) -> Result<AppSettings, SystemError> {
        if let CleanupFrequency::Custom(ref expr) = cleanup_frequency {
            parse_cron_expr(expr).map_err(|e| SystemError::Validation(e.to_string()))?;
        }
        let updated = self.store.mutate_with(|d| {
            d.settings.retention = retention;
            d.settings.cleanup_frequency = cleanup_frequency;
            d.settings.clone()
        });
        if let Some(ref notify) = self.schedule_reload {
            notify.notify_one();
        }
        Ok(updated)
    }

    fn update_security_and_offsite(
        &self,
        encrypt_at_rest: bool,
        compress_backups: bool,
        min_free_disk_mb: u64,
        s3: S3Config,
    ) -> Result<(AppSettings, Option<String>), SystemError> {
        let mut recovery_key = None;
        if encrypt_at_rest {
            let vault = default_secret_vault(self.store.data_dir());
            let (_kek, generated) = get_or_init_master_key(vault.as_ref())
                .map_err(|e| SystemError::Validation(e.to_string()))?;
            recovery_key = generated;
        }
        let updated = self.store.mutate_with(|d| {
            d.settings.encrypt_at_rest = encrypt_at_rest;
            d.settings.compress_backups = compress_backups;
            d.settings.min_free_disk_mb = min_free_disk_mb;
            d.settings.s3 = s3;
            d.settings.clone()
        });
        Ok((updated, recovery_key))
    }

    fn update_alerts(&self, alerts: AlertConfig) -> Result<AppSettings, SystemError> {
        let updated = self.store.mutate_with(|d| {
            d.settings.alerts = alerts;
            d.settings.clone()
        });
        Ok(updated)
    }
}
