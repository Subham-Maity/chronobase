//! System diagnostics (`chronobase doctor`) checking tools, disk, permissions, and vault (P3-15).

use serde::Serialize;

use crate::platform;
use crate::security::default_secret_vault;
use crate::store::JsonStore;
use crate::tools::ToolStatus;

/// Individual diagnostic check result.
#[derive(Debug, Clone, Serialize)]
pub struct DoctorCheck {
    /// Check name.
    pub name: String,
    /// Pass/fail status.
    pub ok: bool,
    /// Human-readable detail.
    pub detail: String,
}

/// Complete diagnostic report returned by [`run_doctor`].
#[derive(Debug, Clone, Serialize)]
pub struct DoctorReport {
    /// Overall health (`true` if all critical checks passed).
    pub healthy: bool,
    /// Individual checks.
    pub checks: Vec<DoctorCheck>,
}

/// Runs diagnostic checks across data directory, disk space, keyring/vault, and DB tools.
pub fn run_doctor(store: &JsonStore, tools: &ToolStatus) -> DoctorReport {
    let mut checks = Vec::new();

    // 1. Data directory & backups directory writeability
    let test_file = store.backups_dir().join(".doctor_write_test");
    let dir_ok = std::fs::write(&test_file, b"ok").is_ok();
    if dir_ok {
        let _ = std::fs::remove_file(&test_file);
    }
    checks.push(DoctorCheck {
        name: "data_dir_writable".into(),
        ok: dir_ok,
        detail: store.data_dir().display().to_string(),
    });

    // 2. Available disk space
    let free_mb = platform::available_disk_bytes(store.backups_dir()).map(|b| b / (1024 * 1024));
    checks.push(DoctorCheck {
        name: "disk_space".into(),
        ok: free_mb.is_none_or(|m| m >= 256),
        detail: free_mb
            .map(|m| format!("{m} MB free"))
            .unwrap_or_else(|| "unknown".into()),
    });

    // 3. Key vault accessibility
    let vault = default_secret_vault(store.data_dir());
    let vault_ok = vault.get_secret("doctor_probe").is_ok();
    checks.push(DoctorCheck {
        name: "secret_vault".into(),
        ok: vault_ok,
        detail: if vault_ok {
            "accessible".into()
        } else {
            "vault read failed".into()
        },
    });

    // 4. Database CLI tools
    checks.push(DoctorCheck {
        name: "postgres_tools".into(),
        ok: tools.has_pg(),
        detail: tools
            .pg_dump
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "pg_dump not found".into()),
    });
    checks.push(DoctorCheck {
        name: "mongodb_tools".into(),
        ok: tools.has_mongo(),
        detail: tools
            .mongodump
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "mongodump not found".into()),
    });
    checks.push(DoctorCheck {
        name: "mysql_tools".into(),
        ok: tools.mysqldump.is_some(),
        detail: tools
            .mysqldump
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "mysqldump not found (optional)".into()),
    });
    checks.push(DoctorCheck {
        name: "sqlite_tools".into(),
        ok: true,
        detail: tools
            .sqlite3
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "builtin file copy fallback".into()),
    });
    checks.push(DoctorCheck {
        name: "redis_tools".into(),
        ok: tools.redis_cli.is_some(),
        detail: tools
            .redis_cli
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "redis-cli not found (optional)".into()),
    });

    let healthy = dir_ok && vault_ok && free_mb.is_none_or(|m| m >= 256);
    DoctorReport { healthy, checks }
}
