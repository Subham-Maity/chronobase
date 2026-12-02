//! Offline redacted diagnostic bundle generator (zero telemetry, local only) (P5-13).

use serde::Serialize;

use crate::store::JsonStore;
use crate::system::{
    ComplianceReport, DoctorReport, ExportedConfig, export_sanitized_config,
    generate_compliance_report, run_doctor,
};
use crate::tools::ToolStatus;

/// Redacted local diagnostic bundle safe to share in bug reports (contains zero credentials).
#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticBundle {
    /// ChronoBase version.
    pub app_version: String,
    /// Host OS and architecture.
    pub os_arch: String,
    /// Doctor health checks.
    pub doctor: DoctorReport,
    /// Compliance summary.
    pub compliance: ComplianceReport,
    /// Secret-free exported config JSON.
    pub sanitized_config_json: String,
}

/// Builds a redacted [`DiagnosticBundle`] in memory or writes it to disk.
pub fn build_diagnostic_bundle(
    store: &JsonStore,
    tools: &ToolStatus,
    app_version: &str,
) -> DiagnosticBundle {
    DiagnosticBundle {
        app_version: app_version.to_string(),
        os_arch: format!("{}/{}", std::env::consts::OS, std::env::consts::ARCH),
        doctor: run_doctor(store, tools),
        compliance: generate_compliance_report(store),
        sanitized_config_json: export_sanitized_config(store).unwrap_or_else(|_| {
            serde_json::to_string(&ExportedConfig {
                connections: Vec::new(),
                schedules: Vec::new(),
                retention: Default::default(),
            })
            .unwrap_or_else(|_| "{}".into())
        }),
    }
}
