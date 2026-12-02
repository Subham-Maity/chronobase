//! System-level dashboard statistics, settings, and Danger Zone operations.

pub mod bench;
pub mod compliance;
pub mod config_io;
pub mod danger;
pub mod diag_bundle;
pub mod doctor;
pub mod error;
pub mod settings;
pub mod stats;

pub use bench::{BenchReport, run_local_bench};
pub use compliance::{ComplianceReport, compliance_report_to_csv, generate_compliance_report};
pub use config_io::{
    DiscoveredEnvDb, ExportedConfig, export_sanitized_config, parse_env_database_urls,
};
pub use danger::{DangerService, DefaultDangerService};
pub use diag_bundle::{DiagnosticBundle, build_diagnostic_bundle};
pub use doctor::{DoctorCheck, DoctorReport, run_doctor};
pub use error::SystemError;
pub use settings::{DefaultSettingsService, SettingsService};
pub use stats::{DashboardStats, GroupBreakdown, NextScheduleInfo};
