//! System-level dashboard statistics, settings, and Danger Zone operations.

pub mod config_io;
pub mod danger;
pub mod doctor;
pub mod error;
pub mod settings;
pub mod stats;

pub use config_io::{
    DiscoveredEnvDb, ExportedConfig, export_sanitized_config, parse_env_database_urls,
};
pub use danger::{DangerService, DefaultDangerService};
pub use doctor::{DoctorCheck, DoctorReport, run_doctor};
pub use error::SystemError;
pub use settings::{DefaultSettingsService, SettingsService};
pub use stats::{DashboardStats, GroupBreakdown, NextScheduleInfo};
