//! Slint UI composition, callback wiring, and background command dispatch.

pub mod backups;
pub mod bridge;
pub mod busy;
pub mod connections;
pub mod danger;
pub mod dashboard;
pub mod releases;
pub mod schedules;
pub mod setup;
#[cfg(feature = "ui-snapshots")]
pub mod snapshots;
pub mod toast;

use std::cell::RefCell;
use std::collections::HashMap;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use chrono::{Local, NaiveDateTime, TimeZone};
use slint::{CloseRequestResponse, ComponentHandle, Weak};

use chronobase_core::alerts::AlertConfig;
use chronobase_core::backup::{BackupSourceKind, BackupStatus, RestoreTarget};
use chronobase_core::bridge::{
    CreateVpsPeerInput, MigrateEndpoint, PullTargetMode, UpdateVpsPeerInput, generate_pairing_key,
    key_fingerprint,
};
use chronobase_core::connection::{
    Connection, CreateConnectionInput, DbKind, PgBackupFormat, UpdateConnectionInput,
    generate_least_privilege_script,
};
use chronobase_core::constant::ALL_GROUPS;
use chronobase_core::offsite::S3Config;
use chronobase_core::retention::{CleanupFrequency, RetentionPolicy};
use chronobase_core::schedule::CreateScheduleInput;
use chronobase_core::secret::Secret;
use chronobase_core::security::{default_secret_vault, get_or_init_master_key};
use chronobase_core::system::DashboardStats;

use crate::bootstrap::{AppCommand, AppState, BackgroundRuntime};
use crate::ui::toast::{ToastKind, dismiss_toast, show_toast};

slint::include_modules!();

#[derive(Debug, Clone)]
struct FilterState {
    conn_group: Option<String>,
    conn_type: Option<DbKind>,
    bk_group: Option<String>,
    bk_type: Option<DbKind>,
    bk_status: Option<BackupStatus>,
    bk_grouped_by_date: bool,
}

impl Default for FilterState {
    fn default() -> Self {
        Self {
            conn_group: None,
            conn_type: None,
            bk_group: None,
            bk_type: None,
            bk_status: None,
            bk_grouped_by_date: true,
        }
    }
}

#[derive(Debug, Clone)]
enum PendingConfirm {
    WipeConnection(u64),
    DeleteConnection(u64),
    DeleteBackup(u64),
    DeleteSchedule(u64),
    DeleteVpsPeer(u64),
    RunRetention,
}

/// Formats a byte count into human-readable units (`0 B`, `1.4 KB`, `3.2 MB`, `1.1 GB`).
pub fn fmt_size(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".to_string();
    }
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    format!("{val:.1} {}", UNITS[idx])
}

/// Formats a `YYYY-MM-DD HH:MM:SS` local timestamp as relative time (`just now`, `5m ago`, `2h ago`, `3d ago`).
pub fn fmt_relative(raw: &str) -> String {
    let Ok(naive) = NaiveDateTime::parse_from_str(raw.trim(), "%Y-%m-%d %H:%M:%S") else {
        return raw.to_string();
    };
    let Some(dt) = Local.from_local_datetime(&naive).single() else {
        return raw.to_string();
    };
    let mins = (Local::now() - dt).num_minutes();
    if mins < 1 {
        "just now".to_string()
    } else if mins < 60 {
        format!("{mins}m ago")
    } else {
        let hours = mins / 60;
        if hours < 24 {
            format!("{hours}h ago")
        } else {
            format!("{}d ago", hours / 24)
        }
    }
}

/// Launches the Slint GUI (or starts minimized to the system tray) and spawns the background runtime.
pub fn run_gui(state: Arc<AppState>, start_in_tray: bool) -> ExitCode {
    let window = match MainWindow::new() {
        Ok(w) => w,
        Err(err) => {
            eprintln!("Failed to initialize GUI window: {err}");
            return ExitCode::FAILURE;
        }
    };

    let settings = state.settings_service.get();
    window.set_current_version(env!("CARGO_PKG_VERSION").into());
    window.set_bg_run_enabled(settings.run_in_background);
    window.set_startup_enabled(settings.run_on_startup);

    let tray = match AppTray::new() {
        Ok(t) => Some(t),
        Err(err) => {
            tracing::warn!(error = %err, "System tray is unavailable in this desktop session");
            None
        }
    };

    let weak = window.as_weak();
    let filters = Arc::new(Mutex::new(FilterState::default()));
    let filters_bg = Arc::clone(&filters);
    let busy = busy::BusyMap::new();
    busy::install(&window, &busy);

    let rt = match BackgroundRuntime::start(
        Arc::clone(&state),
        move |st, cmd| {
            let weak = weak.clone();
            let filters = Arc::clone(&filters_bg);
            Box::pin(async move {
                handle_command(st, cmd, &weak, &filters).await;
            })
        },
        {
            let busy = Arc::clone(&busy);
            let weak = window.as_weak();
            move |snapshot| {
                let busy = Arc::clone(&busy);
                let weak = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    busy::apply_snapshot(&busy, &weak, &snapshot);
                });
            }
        },
    ) {
        Ok(rt) => Rc::new(rt),
        Err(err) => {
            eprintln!("Failed to start background runtime: {err}");
            return ExitCode::FAILURE;
        }
    };

    if let Some(ref tray_inst) = tray {
        if settings.run_in_background || start_in_tray {
            let _ = tray_inst.show();
        }
        let weak_open = window.as_weak();
        tray_inst.on_open_window(move || {
            if let Some(w) = weak_open.upgrade() {
                let _ = w.show();
            }
        });
        let rt_bk = Rc::clone(&rt);
        let weak_bk = window.as_weak();
        tray_inst.on_backup_all_now(move || {
            if let Some(w) = weak_bk.upgrade() {
                w.set_backup_all_busy(true);
            }
            rt_bk.send(AppCommand::BackupGroup {
                group_name: ALL_GROUPS.to_string(),
            });
        });
        tray_inst.on_quit_app(move || {
            let _ = slint::quit_event_loop();
        });
    }

    {
        let st = Arc::clone(&state);
        let weak_close = window.as_weak();
        window.window().on_close_requested(move || {
            let bg_enabled = st.settings_service.get().run_in_background;
            if bg_enabled {
                if let Some(w) = weak_close.upgrade() {
                    let _ = w.hide();
                }
                CloseRequestResponse::HideWindow
            } else {
                let _ = slint::quit_event_loop();
                CloseRequestResponse::KeepWindowShown
            }
        });
    }

    let tray_weak = tray.as_ref().map(|t| t.as_weak());
    wire_callbacks(&window, &state, &rt, &filters, tray_weak);
    rt.send(AppCommand::RefreshAll);
    rt.send(AppCommand::CheckReleases { silent: true });
    if settings.retention.enabled
        && state
            .retention_service
            .preview()
            .is_ok_and(|p| !p.to_delete.is_empty())
    {
        rt.send(AppCommand::RunRetentionNow);
    }

    if !start_in_tray && let Err(err) = window.show() {
        tracing::error!(error = %err, "Failed to show main window");
        if let Ok(rt_owned) = Rc::try_unwrap(rt) {
            rt_owned.shutdown();
        }
        return ExitCode::FAILURE;
    }

    if let Err(err) = slint::run_event_loop() {
        tracing::error!(error = %err, "Slint event loop exited with error");
        if let Ok(rt_owned) = Rc::try_unwrap(rt) {
            rt_owned.shutdown();
        }
        return ExitCode::FAILURE;
    }

    if let Ok(rt_owned) = Rc::try_unwrap(rt) {
        rt_owned.shutdown();
    }
    ExitCode::SUCCESS
}

fn wire_callbacks(
    window: &MainWindow,
    state: &Arc<AppState>,
    rt: &Rc<BackgroundRuntime>,
    filters: &Arc<Mutex<FilterState>>,
    tray_weak: Option<Weak<AppTray>>,
) {
    let pending_confirm: Rc<RefCell<Option<PendingConfirm>>> = Rc::new(RefCell::new(None));

    // Sidebar Background Engine & OS Startup toggles
    {
        let rt = Rc::clone(rt);
        let tray_w = tray_weak.clone();
        window.on_toggle_run_in_background(move |enabled| {
            if let Some(ref tw) = tray_w
                && let Some(t) = tw.upgrade()
            {
                if enabled {
                    let _ = t.show();
                } else {
                    let _ = t.hide();
                }
            }
            rt.send(AppCommand::SetRunInBackground { enabled });
        });
    }
    {
        let rt = Rc::clone(rt);
        window.on_toggle_run_on_startup(move |enabled| {
            rt.send(AppCommand::SetRunOnStartup { enabled });
        });
    }

    // Navigation
    {
        let rt = Rc::clone(rt);
        let weak = window.as_weak();
        window.on_navigate(move |page| {
            if page == "releases" {
                if let Some(w) = weak.upgrade() {
                    w.set_rel_check_busy(true);
                }
                rt.send(AppCommand::CheckReleases { silent: false });
            } else {
                rt.send(AppCommand::RefreshAll);
            }
        });
    }

    // Dashboard Backup All & Group Backup
    {
        let rt = Rc::clone(rt);
        let weak = window.as_weak();
        window.on_backup_all(move || {
            if let Some(w) = weak.upgrade() {
                w.set_backup_all_busy(true);
            }
            rt.send(AppCommand::BackupGroup {
                group_name: ALL_GROUPS.to_string(),
            });
        });
    }
    {
        let rt = Rc::clone(rt);
        let weak = window.as_weak();
        window.on_backup_group_named(move |group_name| {
            if let Some(w) = weak.upgrade() {
                w.set_backup_group_busy(true);
            }
            rt.send(AppCommand::BackupGroup {
                group_name: group_name.into(),
            });
        });
    }

    // Connections filters & Backup Group
    {
        let rt = Rc::clone(rt);
        let st = Arc::clone(state);
        let filters = Arc::clone(filters);
        let weak = window.as_weak();
        window.on_pick_conn_group_filter(move |idx| {
            let groups = st.connection_service.list_groups().unwrap_or_default();
            let (group, db_type, label) = {
                let mut f = filters.lock().unwrap_or_else(|p| p.into_inner());
                let next = option_at(idx, &groups);
                let label = next.clone().unwrap_or_else(|| "All Groups".to_string());
                f.conn_group = next.clone();
                (next, f.conn_type, label)
            };
            if let Some(w) = weak.upgrade() {
                w.set_conn_group_filter_label(label.into());
            }
            rt.send(AppCommand::FilterConnections { group, db_type });
        });
    }
    {
        let rt = Rc::clone(rt);
        let filters = Arc::clone(filters);
        let weak = window.as_weak();
        window.on_pick_conn_type_filter(move |idx| {
            let (group, db_type, label) = {
                let mut f = filters.lock().unwrap_or_else(|p| p.into_inner());
                let next = db_kind_at(idx);
                f.conn_type = next;
                let label = next.map(|t| t.display_name()).unwrap_or("All Types");
                (f.conn_group.clone(), next, label.to_string())
            };
            if let Some(w) = weak.upgrade() {
                w.set_conn_type_filter_label(label.into());
            }
            rt.send(AppCommand::FilterConnections { group, db_type });
        });
    }
    {
        let rt = Rc::clone(rt);
        let filters = Arc::clone(filters);
        let weak = window.as_weak();
        window.on_backup_group(move || {
            let group_name = {
                let f = filters.lock().unwrap_or_else(|p| p.into_inner());
                f.conn_group
                    .clone()
                    .unwrap_or_else(|| ALL_GROUPS.to_string())
            };
            if let Some(w) = weak.upgrade() {
                w.set_backup_group_busy(true);
            }
            rt.send(AppCommand::BackupGroup { group_name });
        });
    }

    // Connection + VPS unified CRUD & row actions
    {
        let rt = Rc::clone(rt);
        let weak = window.as_weak();
        window.on_backup_one_entry(move |origin, id| {
            if origin == "vps" {
                if let Some(w) = weak.upgrade() {
                    w.set_pull_busy(true);
                }
                rt.send(AppCommand::PullFromVps { peer_id: id as u64 });
            } else {
                rt.send(AppCommand::BackupConnection {
                    connection_id: id as u64,
                });
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_open_add_connection(move || {
            if let Some(w) = weak.upgrade() {
                w.set_conn_edit_id(-1);
                w.set_conn_form_name("".into());
                w.set_conn_form_group("Default".into());
                w.set_conn_form_type("postgres".into());
                w.set_conn_form_url("".into());
                w.set_conn_form_notes("".into());
                w.set_conn_form_ret_custom(false);
                w.set_conn_form_ret_keep_last("".into());
                w.set_conn_form_ret_max_age("".into());
                w.set_conn_form_pg_format("plain_sql".into());
                w.set_conn_form_include_globals(false);
                w.set_conn_test_busy(false);
                w.set_conn_test_result("".into());
                w.set_conn_test_ok(false);
                w.set_conn_modal_open(true);
            }
        });
    }
    {
        let st = Arc::clone(state);
        let weak = window.as_weak();
        window.on_edit_one_entry(move |origin, id| {
            if origin == "vps" {
                open_edit_vps_modal(&st, &weak, id);
            } else if let Ok(conn) = st.connection_service.get(id as u64)
                && let Some(w) = weak.upgrade()
            {
                w.set_conn_edit_id(conn.id as i32);
                w.set_conn_form_name(conn.name.into());
                w.set_conn_form_group(conn.group_name.into());
                w.set_conn_form_type(conn.db_type.as_str().into());
                w.set_conn_form_url(conn.url.expose().into());
                w.set_conn_form_notes(conn.notes.into());
                if let Some(ret) = conn.retention {
                    w.set_conn_form_ret_custom(true);
                    w.set_conn_form_ret_keep_last(
                        ret.keep_last
                            .map(|v| v.to_string())
                            .unwrap_or_default()
                            .into(),
                    );
                    w.set_conn_form_ret_max_age(
                        ret.max_age_days
                            .map(|v| v.to_string())
                            .unwrap_or_default()
                            .into(),
                    );
                } else {
                    w.set_conn_form_ret_custom(false);
                    w.set_conn_form_ret_keep_last("".into());
                    w.set_conn_form_ret_max_age("".into());
                }
                let fmt_str = match conn.pg_format {
                    PgBackupFormat::PlainSql => "plain_sql",
                    PgBackupFormat::Custom => "custom",
                    PgBackupFormat::Directory => "directory",
                };
                w.set_conn_form_pg_format(fmt_str.into());
                w.set_conn_form_include_globals(conn.include_globals);
                w.set_conn_test_busy(false);
                w.set_conn_test_result("".into());
                w.set_conn_test_ok(false);
                w.set_conn_modal_open(true);
            }
        });
    }
    {
        let rt = Rc::clone(rt);
        let st = Arc::clone(state);
        let weak = window.as_weak();
        window.on_save_connection(
            move |edit_id,
                  name,
                  group,
                  db_type,
                  url,
                  notes,
                  ret_custom,
                  ret_keep_last,
                  ret_max_age,
                  pg_format,
                  include_globals| {
                let kind = parse_db_kind(&db_type);
                let parsed_fmt = match pg_format.as_str() {
                    "custom" => PgBackupFormat::Custom,
                    "directory" => PgBackupFormat::Directory,
                    _ => PgBackupFormat::PlainSql,
                };
                let retention = if ret_custom {
                    let keep_last = match parse_opt_u32(&ret_keep_last) {
                        Ok(v) => v,
                        Err(e) => {
                            show_toast(&weak, e, ToastKind::Error);
                            return;
                        }
                    };
                    let max_age_days = match parse_opt_u32(&ret_max_age) {
                        Ok(v) => v,
                        Err(e) => {
                            show_toast(&weak, e, ToastKind::Error);
                            return;
                        }
                    };
                    Some(RetentionPolicy {
                        enabled: true,
                        keep_last,
                        max_age_days,
                        failed_max_age_days: Some(7),
                        gfs: None,
                    })
                } else {
                    None
                };
                if edit_id < 0 {
                    rt.send(AppCommand::CreateConnection {
                        input: CreateConnectionInput {
                            name: name.into(),
                            group_name: group.into(),
                            db_type: kind,
                            url: Secret::new(url.to_string()),
                            notes: notes.into(),
                            retention,
                            backup_timeout_secs: None,
                            pg_format: parsed_fmt,
                            pg_jobs: None,
                            include_globals,
                        },
                    });
                } else {
                    let existing_timeout = state_opt_timeout(&st, edit_id as u64);
                    let existing_pg_jobs = state_opt_pg_jobs(&st, edit_id as u64);
                    rt.send(AppCommand::UpdateConnection {
                        id: edit_id as u64,
                        input: UpdateConnectionInput {
                            name: name.into(),
                            group_name: group.into(),
                            db_type: kind,
                            url: Secret::new(url.to_string()),
                            notes: notes.into(),
                            retention,
                            backup_timeout_secs: existing_timeout,
                            pg_format: parsed_fmt,
                            pg_jobs: existing_pg_jobs,
                            include_globals,
                        },
                    });
                }
            },
        );
    }
    {
        let rt = Rc::clone(rt);
        let weak = window.as_weak();
        window.on_test_connection(move |db_type, url| {
            let kind = parse_db_kind(&db_type);
            if let Some(w) = weak.upgrade() {
                w.set_conn_test_busy(true);
                w.set_conn_test_result("".into());
            }
            rt.send(AppCommand::TestConnection {
                db_type: kind,
                url: Secret::new(url.to_string()),
            });
        });
    }
    {
        let weak = window.as_weak();
        window.on_show_least_privilege(move |db_type, _url| {
            let kind = parse_db_kind(&db_type);
            let script = generate_least_privilege_script(kind, "chronobase_backup", "mydb");
            if let Some(w) = weak.upgrade() {
                w.set_lp_script_text(script.into());
                w.set_lp_modal_open(true);
            }
        });
    }
    {
        let st = Arc::clone(state);
        let weak = window.as_weak();
        let pending = Rc::clone(&pending_confirm);
        window.on_request_wipe_connection(move |id| {
            let name = st
                .connection_service
                .get(id as u64)
                .map(|c| c.name)
                .unwrap_or_else(|_| "this database".to_string());
            *pending.borrow_mut() = Some(PendingConfirm::WipeConnection(id as u64));
            if let Some(w) = weak.upgrade() {
                w.set_confirm_title("Wipe entire database?".into());
                w.set_confirm_body(
                    format!(
                        "This will permanently delete every table, row, and collection inside {name}. Your ChronoBase connection entry is kept."
                    )
                    .into(),
                );
                w.set_confirm_label("Yes, wipe it".into());
                w.set_confirm_destructive(true);
                w.set_confirm_open(true);
            }
        });
    }
    {
        let st = Arc::clone(state);
        let weak = window.as_weak();
        let pending = Rc::clone(&pending_confirm);
        window.on_delete_one_entry(move |origin, id| {
            if origin == "vps" {
                *pending.borrow_mut() = Some(PendingConfirm::DeleteVpsPeer(id as u64));
                if let Some(w) = weak.upgrade() {
                    w.set_confirm_title("Delete this VPS peer?".into());
                    w.set_confirm_body(
                        "Removes this VPS peer configuration locally. Existing snapshots in backups/ are kept."
                            .into(),
                    );
                    w.set_confirm_label("Delete VPS peer".into());
                    w.set_confirm_destructive(true);
                    w.set_confirm_open(true);
                }
            } else {
                let name = st
                    .connection_service
                    .get(id as u64)
                    .map(|c| c.name)
                    .unwrap_or_else(|_| "this connection".to_string());
                *pending.borrow_mut() = Some(PendingConfirm::DeleteConnection(id as u64));
                if let Some(w) = weak.upgrade() {
                    w.set_confirm_title("Remove connection?".into());
                    w.set_confirm_body(
                        format!(
                            "{name} will be removed from ChronoBase. Existing backup files on disk are kept."
                        )
                        .into(),
                    );
                    w.set_confirm_label("Remove".into());
                    w.set_confirm_destructive(false);
                    w.set_confirm_open(true);
                }
            }
        });
    }

    // Backups filters, restore & delete
    {
        let rt = Rc::clone(rt);
        let st = Arc::clone(state);
        let filters = Arc::clone(filters);
        let weak = window.as_weak();
        window.on_pick_bk_group_filter(move |idx| {
            let groups = st.connection_service.list_groups().unwrap_or_default();
            let (group, db_type, status, label) = {
                let mut f = filters.lock().unwrap_or_else(|p| p.into_inner());
                let next = option_at(idx, &groups);
                let label = next.clone().unwrap_or_else(|| "All Groups".to_string());
                f.bk_group = next.clone();
                (next, f.bk_type, f.bk_status, label)
            };
            if let Some(w) = weak.upgrade() {
                w.set_bk_group_filter_label(label.into());
            }
            rt.send(AppCommand::FilterBackups {
                group,
                db_type,
                status,
            });
        });
    }
    {
        let rt = Rc::clone(rt);
        let filters = Arc::clone(filters);
        window.on_toggle_bk_grouped_view(move |grouped| {
            let (group, db_type, status) = {
                let mut f = filters.lock().unwrap_or_else(|p| p.into_inner());
                f.bk_grouped_by_date = grouped;
                (f.bk_group.clone(), f.bk_type, f.bk_status)
            };
            rt.send(AppCommand::FilterBackups {
                group,
                db_type,
                status,
            });
        });
    }
    {
        let rt = Rc::clone(rt);
        window.on_reveal_backup(move |id| {
            rt.send(AppCommand::RevealBackup {
                backup_id: id as u64,
            });
        });
    }
    {
        let rt = Rc::clone(rt);
        let filters = Arc::clone(filters);
        let weak = window.as_weak();
        window.on_pick_bk_type_filter(move |idx| {
            let (group, db_type, status, label) = {
                let mut f = filters.lock().unwrap_or_else(|p| p.into_inner());
                let next = db_kind_at(idx);
                f.bk_type = next;
                let label = next.map(|t| t.display_name()).unwrap_or("All Types");
                (f.bk_group.clone(), next, f.bk_status, label.to_string())
            };
            if let Some(w) = weak.upgrade() {
                w.set_bk_type_filter_label(label.into());
            }
            rt.send(AppCommand::FilterBackups {
                group,
                db_type,
                status,
            });
        });
    }
    {
        let rt = Rc::clone(rt);
        let filters = Arc::clone(filters);
        let weak = window.as_weak();
        window.on_pick_bk_status_filter(move |idx| {
            let (group, db_type, status, label) = {
                let mut f = filters.lock().unwrap_or_else(|p| p.into_inner());
                let next = match idx {
                    1 => Some(BackupStatus::Success),
                    2 => Some(BackupStatus::Failed),
                    _ => None,
                };
                f.bk_status = next;
                let label = match next {
                    None => "All Status",
                    Some(BackupStatus::Success) => "Success",
                    Some(BackupStatus::Failed) => "Failed",
                };
                (f.bk_group.clone(), f.bk_type, next, label.to_string())
            };
            if let Some(w) = weak.upgrade() {
                w.set_bk_status_filter_label(label.into());
            }
            rt.send(AppCommand::FilterBackups {
                group,
                db_type,
                status,
            });
        });
    }
    {
        let st = Arc::clone(state);
        let weak = window.as_weak();
        window.on_open_restore_modal(move |id| {
            let list = st
                .backup_service
                .list_filtered(None, None, None)
                .unwrap_or_default();
            let Some(entry) = list.into_iter().find(|b| b.id == id as u64) else {
                return;
            };
            let orig = st.connection_service.get(entry.connection_id).ok();
            if let Some(w) = weak.upgrade() {
                w.set_restore_backup_id(entry.id as i32);
                w.set_restore_info_db(entry.connection_name.into());
                w.set_restore_info_type(entry.db_type.as_str().into());
                w.set_restore_info_size(fmt_size(entry.file_size).into());
                w.set_restore_info_date(entry.created_at.into());
                w.set_restore_has_original(orig.is_some());
                w.set_restore_same_url_masked(
                    orig.map(|_| "••••••••••••••••••••".to_string())
                        .unwrap_or_else(|| {
                            "(original connection not found — use Different Database)".to_string()
                        })
                        .into(),
                );
                w.set_restore_mode("same".into());
                w.set_restore_other_url("".into());
                w.set_restore_partial_objects("".into());
                w.set_restore_confirm_input("".into());
                w.set_restore_busy(false);
                w.set_restore_modal_open(true);
            }
        });
    }
    {
        let rt = Rc::clone(rt);
        let weak = window.as_weak();
        window.on_submit_restore(move |id, mode, other_url, partial_objects| {
            if let Some(w) = weak.upgrade() {
                w.set_restore_busy(true);
            }
            let target = if mode == "same" {
                RestoreTarget::SameDatabase
            } else {
                let objs: Vec<String> = partial_objects
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if objs.is_empty() {
                    RestoreTarget::DifferentDatabase(Secret::new(other_url.to_string()))
                } else {
                    RestoreTarget::PartialDifferentDatabase {
                        url: Secret::new(other_url.to_string()),
                        objects: objs,
                    }
                }
            };
            rt.send(AppCommand::RestoreBackup {
                backup_id: id as u64,
                target,
            });
        });
    }
    {
        let weak = window.as_weak();
        let pending = Rc::clone(&pending_confirm);
        window.on_request_delete_backup(move |id| {
            *pending.borrow_mut() = Some(PendingConfirm::DeleteBackup(id as u64));
            if let Some(w) = weak.upgrade() {
                w.set_confirm_title("Delete this backup?".into());
                w.set_confirm_body(
                    "This snapshot will be permanently removed from disk. The connection itself is not affected."
                        .into(),
                );
                w.set_confirm_label("Delete Backup".into());
                w.set_confirm_destructive(true);
                w.set_confirm_open(true);
            }
        });
    }

    // Schedules
    {
        let st = Arc::clone(state);
        let weak = window.as_weak();
        window.on_open_add_schedule(move || {
            let groups = st.connection_service.list_groups().unwrap_or_default();
            if let Some(w) = weak.upgrade() {
                w.set_sched_form_name("".into());
                w.set_sched_form_group(ALL_GROUPS.into());
                w.set_sched_form_cron("0 2 * * *".into());
                let mut options = vec!["All Connections".to_string()];
                options.extend(groups);
                w.set_sched_group_options(str_model(options));
                w.set_sched_modal_open(true);
            }
        });
    }
    {
        let st = Arc::clone(state);
        let weak = window.as_weak();
        window.on_pick_sched_group(move |idx| {
            let groups = st.connection_service.list_groups().unwrap_or_default();
            if let Some(w) = weak.upgrade() {
                let next = option_at(idx, &groups).unwrap_or_else(|| ALL_GROUPS.to_string());
                w.set_sched_form_group(next.into());
            }
        });
    }
    {
        let rt = Rc::clone(rt);
        window.on_save_schedule(move |name, group, cron| {
            rt.send(AppCommand::CreateSchedule {
                input: CreateScheduleInput {
                    name: name.into(),
                    group_name: group.into(),
                    cron_expr: cron.into(),
                },
            });
        });
    }
    {
        let rt = Rc::clone(rt);
        window.on_toggle_schedule(move |id| {
            rt.send(AppCommand::ToggleSchedule { id: id as u64 });
        });
    }
    {
        let weak = window.as_weak();
        let pending = Rc::clone(&pending_confirm);
        window.on_request_delete_schedule(move |id| {
            *pending.borrow_mut() = Some(PendingConfirm::DeleteSchedule(id as u64));
            if let Some(w) = weak.upgrade() {
                w.set_confirm_title("Delete this schedule?".into());
                w.set_confirm_body("Automated backups for this schedule will stop.".into());
                w.set_confirm_label("Delete".into());
                w.set_confirm_destructive(true);
                w.set_confirm_open(true);
            }
        });
    }
    {
        let rt = Rc::clone(rt);
        let weak = window.as_weak();
        window.on_save_retention(
            move |enabled, kl, ma, fa, fk, cc| match build_retention_from_ui(
                enabled, &kl, &ma, &fa, &fk, &cc,
            ) {
                Ok((policy, frequency)) => {
                    rt.send(AppCommand::UpdateRetentionPolicy { policy, frequency });
                }
                Err(msg) => show_toast(&weak, msg, ToastKind::Error),
            },
        );
    }
    {
        let rt = Rc::clone(rt);
        let weak = window.as_weak();
        window.on_preview_retention(
            move |enabled, kl, ma, fa, fk, cc| match build_retention_from_ui(
                enabled, &kl, &ma, &fa, &fk, &cc,
            ) {
                Ok((policy, frequency)) => {
                    rt.send(AppCommand::UpdateRetentionPolicy { policy, frequency });
                    rt.send(AppCommand::PreviewRetention);
                }
                Err(msg) => show_toast(&weak, msg, ToastKind::Error),
            },
        );
    }
    {
        let weak = window.as_weak();
        let pending = Rc::clone(&pending_confirm);
        window.on_request_run_retention(move || {
            *pending.borrow_mut() = Some(PendingConfirm::RunRetention);
            if let Some(w) = weak.upgrade() {
                w.set_confirm_title("Run retention cleanup now?".into());
                w.set_confirm_body(
                    "Deletes snapshots exceeding your retention rules (the newest good backup per database is always kept)."
                        .into(),
                );
                w.set_confirm_label("Run cleanup".into());
                w.set_confirm_destructive(true);
                w.set_confirm_open(true);
            }
        });
    }

    // Setup
    {
        let rt = Rc::clone(rt);
        let weak = window.as_weak();
        window.on_recheck_tools(move || {
            if let Some(w) = weak.upgrade() {
                w.set_recheck_busy(true);
            }
            rt.send(AppCommand::RecheckTools);
        });
    }
    {
        let rt = Rc::clone(rt);
        window.on_open_backup_log(move |id| {
            rt.send(AppCommand::ReadBackupLog {
                backup_id: id as u64,
            });
        });
    }
    {
        let rt = Rc::clone(rt);
        let st = Arc::clone(state);
        let weak = window.as_weak();
        window.on_save_security_offsite(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let existing = st.settings_service.get();
            let min_free_disk_mb = w.get_sec_min_disk_mb().trim().parse::<u64>().unwrap_or(256);
            let secret_raw = w.get_s3_secret_key().to_string();
            let s3_secret_key = if secret_raw.trim().is_empty() {
                None
            } else {
                Some(secret_raw)
            };
            rt.send(AppCommand::UpdateSecurityAndOffsite {
                encrypt_at_rest: w.get_sec_encrypt(),
                compress_backups: w.get_sec_compress(),
                min_free_disk_mb,
                s3: merge_s3_config(
                    &existing.s3,
                    w.get_s3_enabled(),
                    w.get_s3_endpoint().to_string(),
                    w.get_s3_bucket().to_string(),
                    w.get_s3_region().to_string(),
                    w.get_s3_prefix().to_string(),
                    w.get_s3_access_key().to_string(),
                ),
                s3_secret_key,
            });
        });
    }
    {
        let rt = Rc::clone(rt);
        let st = Arc::clone(state);
        let weak = window.as_weak();
        window.on_save_alerts(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let existing = st.settings_service.get();
            let opt = |s: slint::SharedString| {
                let t = s.trim().to_string();
                if t.is_empty() { None } else { Some(t) }
            };
            let webhook_url = opt(w.get_alert_webhook_url());
            let slack_webhook_url = opt(w.get_alert_slack_url());
            let discord_webhook_url = opt(w.get_alert_discord_url());
            let telegram_bot_token = opt(w.get_alert_telegram_token());
            let telegram_chat_id = opt(w.get_alert_telegram_chat_id());
            let heartbeat_url = opt(w.get_alert_heartbeat_url());
            let enabled = webhook_url.is_some()
                || slack_webhook_url.is_some()
                || discord_webhook_url.is_some()
                || (telegram_bot_token.is_some() && telegram_chat_id.is_some())
                || heartbeat_url.is_some();
            rt.send(AppCommand::UpdateAlerts {
                alerts: merge_alert_config(
                    &existing.alerts,
                    enabled,
                    AlertUrls {
                        webhook_url,
                        slack_webhook_url,
                        discord_webhook_url,
                        telegram_bot_token,
                        telegram_chat_id,
                        heartbeat_url,
                    },
                ),
            });
        });
    }
    {
        let rt = Rc::clone(rt);
        window.on_install_service(move || {
            rt.send(AppCommand::InstallService);
        });
    }
    {
        let rt = Rc::clone(rt);
        window.on_uninstall_service(move || {
            rt.send(AppCommand::UninstallService);
        });
    }
    {
        let rt = Rc::clone(rt);
        window.on_toggle_pin(move |id, pinned| {
            rt.send(AppCommand::TogglePinBackup {
                backup_id: id as u64,
                pinned,
            });
        });
    }
    {
        let rt = Rc::clone(rt);
        window.on_run_scrub(move || {
            rt.send(AppCommand::RunBitRotScrub);
        });
    }
    {
        let rt = Rc::clone(rt);
        window.on_activate_forensic_freeze(move || {
            rt.send(AppCommand::ForensicFreeze);
        });
    }
    {
        let rt = Rc::clone(rt);
        window.on_clear_forensic_freeze(move || {
            rt.send(AppCommand::ClearForensicFreeze);
        });
    }
    {
        let rt = Rc::clone(rt);
        let weak = window.as_weak();
        window.on_check_releases(move |silent| {
            if let Some(w) = weak.upgrade() {
                w.set_rel_check_busy(true);
            }
            rt.send(AppCommand::CheckReleases { silent });
        });
    }
    {
        let rt = Rc::clone(rt);
        let weak = window.as_weak();
        window.on_install_release(move |tag| {
            if let Some(w) = weak.upgrade() {
                w.set_rel_install_busy(true);
                w.set_rel_installing_tag(tag.clone());
            }
            rt.send(AppCommand::InstallRelease {
                tag_name: tag.into(),
            });
        });
    }

    // Danger Zone
    {
        let rt = Rc::clone(rt);
        window.on_submit_delete_all_backups(move |confirm| {
            rt.send(AppCommand::DeleteAllBackups {
                confirm: confirm.into(),
            });
        });
    }
    {
        let rt = Rc::clone(rt);
        window.on_submit_reset_everything(move |confirm| {
            rt.send(AppCommand::ResetEverything {
                confirm: confirm.into(),
            });
        });
    }

    // Generic confirm resolution
    {
        let rt = Rc::clone(rt);
        let weak = window.as_weak();
        let pending = Rc::clone(&pending_confirm);
        window.on_confirm_accepted(move || {
            if let Some(action) = pending.borrow_mut().take() {
                match action {
                    PendingConfirm::WipeConnection(id) => {
                        rt.send(AppCommand::WipeDatabase { connection_id: id });
                    }
                    PendingConfirm::DeleteConnection(id) => {
                        rt.send(AppCommand::DeleteConnection { id });
                    }
                    PendingConfirm::DeleteBackup(id) => {
                        rt.send(AppCommand::DeleteBackup { backup_id: id });
                    }
                    PendingConfirm::DeleteSchedule(id) => {
                        rt.send(AppCommand::DeleteSchedule { id });
                    }
                    PendingConfirm::DeleteVpsPeer(id) => {
                        rt.send(AppCommand::DeleteVpsPeer { id });
                    }
                    PendingConfirm::RunRetention => {
                        if let Some(w) = weak.upgrade() {
                            w.set_retention_busy(true);
                        }
                        rt.send(AppCommand::RunRetentionNow);
                    }
                }
            }
        });
    }
    {
        let pending = Rc::clone(&pending_confirm);
        window.on_confirm_cancelled(move || {
            pending.borrow_mut().take();
        });
    }
    {
        let weak = window.as_weak();
        window.on_dismiss_toast(move |id| {
            dismiss_toast(&weak, id);
        });
    }

    // Per-tab Page Guide (i) modal
    {
        let weak = window.as_weak();
        window.on_open_page_guide(move |page| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let (title, purpose, s1, s2, s3, s4) = page_guide_content(page.as_str());
            w.set_guide_title(title.into());
            w.set_guide_purpose(purpose.into());
            w.set_guide_step_1(s1.into());
            w.set_guide_step_2(s2.into());
            w.set_guide_step_3(s3.into());
            w.set_guide_step_4(s4.into());
            w.set_guide_open(true);
        });
    }

    // VPS Pull Bridge & One-Click DB-to-DB Migrate
    {
        let st = Arc::clone(state);
        let weak = window.as_weak();
        window.on_open_add_vps(move || {
            let options = vps_target_options(&st);
            if let Some(w) = weak.upgrade() {
                w.set_vps_edit_id(-1);
                w.set_vps_form_name("".into());
                w.set_vps_form_group("Default".into());
                w.set_vps_form_endpoint("".into());
                w.set_vps_form_type("postgres".into());
                w.set_vps_form_remote_url("".into());
                w.set_vps_form_key("".into());
                w.set_vps_form_fingerprint("Generate or paste pairing key (min 16 chars)".into());
                w.set_vps_form_target_id(0);
                w.set_vps_form_target_label("Local backups/ storage ONLY".into());
                w.set_vps_target_options(str_model(
                    options.into_iter().map(|(_, label)| label).collect(),
                ));
                w.set_vps_modal_open(true);
            }
        });
    }
    {
        let st = Arc::clone(state);
        let weak = window.as_weak();
        window.on_open_edit_vps(move |id| {
            open_edit_vps_modal(&st, &weak, id);
        });
    }
    {
        let weak = window.as_weak();
        window.on_generate_vps_key(move || match generate_pairing_key() {
            Ok(key) => {
                let fp = key_fingerprint(&key);
                if let Some(w) = weak.upgrade() {
                    w.set_vps_form_key(key.expose().into());
                    w.set_vps_form_fingerprint(fp.into());
                }
            }
            Err(err) => {
                show_toast(&weak, err.to_string(), ToastKind::Error);
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_preview_vps_fingerprint(move |key| {
            let trimmed = key.trim();
            let fp = if trimmed.len() >= 16 {
                key_fingerprint(&Secret::new(trimmed.to_string()))
            } else {
                "Key must be at least 16 chars".to_string()
            };
            if let Some(w) = weak.upgrade() {
                w.set_vps_form_fingerprint(fp.into());
            }
        });
    }
    {
        let st = Arc::clone(state);
        let weak = window.as_weak();
        window.on_pick_vps_target(move |idx| {
            let options = vps_target_options(&st);
            if let Some(w) = weak.upgrade()
                && let Some((next_id, next_label)) = options.get(idx as usize)
            {
                w.set_vps_form_target_id(*next_id);
                w.set_vps_form_target_label(next_label.as_str().into());
            }
        });
    }
    {
        let rt = Rc::clone(rt);
        window.on_save_vps_peer(
            move |edit_id, name, group_name, endpoint, db_type, remote_url, key, target_id| {
                let target_mode = if target_id <= 0 {
                    PullTargetMode::StorageOnly
                } else {
                    PullTargetMode::LocalConnection(target_id as u64)
                };
                let db_kind = if db_type == "mongodb" {
                    DbKind::Mongodb
                } else {
                    DbKind::Postgres
                };
                if edit_id < 0 {
                    rt.send(AppCommand::CreateVpsPeer {
                        input: CreateVpsPeerInput {
                            name: name.into(),
                            group_name: group_name.into(),
                            endpoint: endpoint.into(),
                            db_type: db_kind,
                            remote_url: Secret::new(remote_url.to_string()),
                            pairing_key: Secret::new(key.to_string()),
                            target_mode,
                        },
                    });
                } else {
                    rt.send(AppCommand::UpdateVpsPeer {
                        id: edit_id as u64,
                        input: UpdateVpsPeerInput {
                            name: name.into(),
                            group_name: group_name.into(),
                            endpoint: endpoint.into(),
                            db_type: db_kind,
                            remote_url: Secret::new(remote_url.to_string()),
                            pairing_key: Secret::new(key.to_string()),
                            target_mode,
                        },
                    });
                }
            },
        );
    }
    {
        let rt = Rc::clone(rt);
        let weak = window.as_weak();
        window.on_pull_vps_peer(move |id| {
            if let Some(w) = weak.upgrade() {
                w.set_pull_busy(true);
            }
            rt.send(AppCommand::PullFromVps { peer_id: id as u64 });
        });
    }
    {
        let weak = window.as_weak();
        let pending = Rc::clone(&pending_confirm);
        window.on_request_delete_vps_peer(move |id| {
            *pending.borrow_mut() = Some(PendingConfirm::DeleteVpsPeer(id as u64));
            if let Some(w) = weak.upgrade() {
                w.set_confirm_title("Delete this VPS peer?".into());
                w.set_confirm_body(
                    "Removes this VPS peer configuration locally. Existing snapshots in backups/ are kept."
                        .into(),
                );
                w.set_confirm_label("Delete VPS peer".into());
                w.set_confirm_destructive(true);
                w.set_confirm_open(true);
            }
        });
    }
    {
        let st = Arc::clone(state);
        let weak = window.as_weak();
        window.on_open_migrate_modal(move || {
            let sources = build_migrate_sources(&st);
            let conns = st
                .connection_service
                .list_filtered(None, None)
                .unwrap_or_default();
            if conns.is_empty() || (sources.len() < 2) {
                show_toast(
                    &weak,
                    "Add a destination connection plus at least one other connection or VPS peer to migrate"
                        .to_string(),
                    ToastKind::Error,
                );
                return;
            }
            // Prefer starting on a VPS peer if available, otherwise first connection
            let (src_kind, src_id, src_type, src_label) = sources
                .iter()
                .find(|(k, _, _, _)| *k == "vps")
                .cloned()
                .unwrap_or_else(|| sources[0].clone());
            let dst = conns
                .iter()
                .find(|c| {
                    !(src_kind == "conn" && c.id == src_id) && c.db_type == src_type
                })
                .or_else(|| {
                    conns
                        .iter()
                        .find(|c| !(src_kind == "conn" && c.id == src_id))
                })
                .unwrap_or(&conns[0]);
            let dst_candidates = migrate_dst_candidates(&st, src_kind, src_id as i32);
            if let Some(w) = weak.upgrade() {
                w.set_migrate_src_kind(src_kind.into());
                w.set_migrate_src_id(src_id as i32);
                w.set_migrate_src_label(src_label.into());
                w.set_migrate_src_options(str_model(
                    sources.iter().map(|(_, _, _, label)| label.clone()).collect(),
                ));
                w.set_migrate_dst_id(dst.id as i32);
                w.set_migrate_dst_label(format!("{} ({})", dst.name, dst.db_type.as_str()).into());
                w.set_migrate_dst_options(str_model(
                    dst_candidates
                        .iter()
                        .map(|c| format!("{} ({})", c.name, c.db_type.as_str()))
                        .collect(),
                ));
                w.set_migrate_busy(false);
                w.set_migrate_modal_open(true);
            }
        });
    }
    {
        let st = Arc::clone(state);
        let weak = window.as_weak();
        window.on_pick_migrate_src(move |idx| {
            let sources = build_migrate_sources(&st);
            let Some((kind, id, _, label)) = sources.get(idx as usize) else {
                return;
            };
            let dst_candidates = migrate_dst_candidates(&st, kind, *id as i32);
            if let Some(w) = weak.upgrade() {
                w.set_migrate_src_kind((*kind).into());
                w.set_migrate_src_id(*id as i32);
                w.set_migrate_src_label(label.as_str().into());
                w.set_migrate_dst_options(str_model(
                    dst_candidates
                        .iter()
                        .map(|c| format!("{} ({})", c.name, c.db_type.as_str()))
                        .collect(),
                ));
                let current_dst = w.get_migrate_dst_id();
                let keep_current = dst_candidates.iter().any(|c| c.id as i32 == current_dst);
                if !keep_current {
                    if let Some(next) = dst_candidates.first() {
                        w.set_migrate_dst_id(next.id as i32);
                        w.set_migrate_dst_label(
                            format!("{} ({})", next.name, next.db_type.as_str()).into(),
                        );
                    } else {
                        w.set_migrate_dst_id(0);
                        w.set_migrate_dst_label("".into());
                    }
                }
            }
        });
    }
    {
        let st = Arc::clone(state);
        let weak = window.as_weak();
        window.on_pick_migrate_dst(move |idx| {
            if let Some(w) = weak.upgrade() {
                let src_kind = w.get_migrate_src_kind();
                let src_id = w.get_migrate_src_id();
                let candidates = migrate_dst_candidates(&st, &src_kind, src_id);
                if let Some(next) = candidates.get(idx as usize) {
                    w.set_migrate_dst_id(next.id as i32);
                    w.set_migrate_dst_label(
                        format!("{} ({})", next.name, next.db_type.as_str()).into(),
                    );
                }
            }
        });
    }
    {
        let rt = Rc::clone(rt);
        let weak = window.as_weak();
        window.on_submit_migrate(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let src_kind = w.get_migrate_src_kind();
            let src_id = w.get_migrate_src_id();
            let dst_id = w.get_migrate_dst_id();
            if src_id <= 0 || dst_id <= 0 || (src_kind == "conn" && src_id == dst_id) {
                show_toast(
                    &weak,
                    "Choose a valid source (VPS or DB) and a distinct destination connection"
                        .to_string(),
                    ToastKind::Error,
                );
                return;
            }
            let source = if src_kind == "vps" {
                MigrateEndpoint::VpsPeer(src_id as u64)
            } else {
                MigrateEndpoint::Connection(src_id as u64)
            };
            w.set_migrate_busy(true);
            rt.send(AppCommand::MigrateEndpoints {
                source,
                dest: MigrateEndpoint::Connection(dst_id as u64),
            });
        });
    }
}

fn open_edit_vps_modal(st: &Arc<AppState>, weak: &Weak<MainWindow>, id: i32) {
    let Ok(peer) = st.bridge_service.get_peer(id as u64) else {
        return;
    };
    let conns = st
        .connection_service
        .list_filtered(None, None)
        .unwrap_or_default();
    let conn_names: HashMap<u64, String> = conns.into_iter().map(|c| (c.id, c.name)).collect();
    let (target_id, target_label) = match peer.target_mode {
        PullTargetMode::StorageOnly => (0, "Local backups/ storage ONLY".to_string()),
        PullTargetMode::LocalConnection(cid) => (
            cid as i32,
            bridge::format_target_label(peer.target_mode, &conn_names),
        ),
    };
    let fp = key_fingerprint(&peer.pairing_key);
    if let Some(w) = weak.upgrade() {
        w.set_vps_edit_id(peer.id as i32);
        w.set_vps_form_name(peer.name.into());
        w.set_vps_form_group(peer.group_name.into());
        w.set_vps_form_endpoint(peer.endpoint.into());
        w.set_vps_form_type(peer.db_type.as_str().into());
        w.set_vps_form_remote_url(peer.remote_url.expose().into());
        w.set_vps_form_key(peer.pairing_key.expose().into());
        w.set_vps_form_fingerprint(fp.into());
        w.set_vps_form_target_id(target_id);
        w.set_vps_form_target_label(target_label.into());
        w.set_vps_target_options(str_model(
            vps_target_options(st)
                .into_iter()
                .map(|(_, label)| label)
                .collect(),
        ));
        w.set_vps_modal_open(true);
    }
}

fn build_migrate_sources(st: &Arc<AppState>) -> Vec<(&'static str, u64, DbKind, String)> {
    let mut out = Vec::new();
    if let Ok(peers) = st.bridge_service.list_peers() {
        for p in peers {
            out.push((
                "vps",
                p.id,
                p.db_type,
                format!("VPS: {} ({})", p.name, p.db_type.as_str()),
            ));
        }
    }
    if let Ok(conns) = st.connection_service.list_filtered(None, None) {
        for c in conns {
            out.push((
                "conn",
                c.id,
                c.db_type,
                format!("{} ({})", c.name, c.db_type.as_str()),
            ));
        }
    }
    out
}

/// Builds the VPS Pull destination picker's options: id `0` is "local storage only",
/// every other entry is a local connection the pull can restore into.
fn vps_target_options(st: &Arc<AppState>) -> Vec<(i32, String)> {
    let conns = st
        .connection_service
        .list_filtered(None, None)
        .unwrap_or_default();
    let mut options: Vec<(i32, String)> = vec![(0, "Local backups/ storage ONLY".to_string())];
    for c in conns {
        options.push((
            c.id as i32,
            format!("Local DB: {} ({})", c.name, c.db_type.as_str()),
        ));
    }
    options
}

/// Builds the Migrate destination candidates for a given source: every connection, minus the
/// source itself when the source is a connection and there is more than one candidate.
fn migrate_dst_candidates(st: &Arc<AppState>, src_kind: &str, src_id: i32) -> Vec<Connection> {
    let conns = st
        .connection_service
        .list_filtered(None, None)
        .unwrap_or_default();
    if conns.len() > 1 {
        conns
            .into_iter()
            .filter(|c| !(src_kind == "conn" && c.id as i32 == src_id))
            .collect()
    } else {
        conns
    }
}

async fn handle_command(
    state: Arc<AppState>,
    cmd: AppCommand,
    weak: &Weak<MainWindow>,
    filters: &Arc<Mutex<FilterState>>,
) {
    match cmd {
        AppCommand::RefreshAll => {
            refresh_all_views(&state, weak, filters).await;
        }
        AppCommand::RecheckTools => {
            let status = state.tool_discovery.refresh().await;
            setup::push_tools(weak, status);
            show_toast(weak, "Tool check complete".to_string(), ToastKind::Info);
        }
        AppCommand::FilterConnections { group, db_type } => {
            let all_conns = state
                .connection_service
                .list_filtered(None, None)
                .unwrap_or_default();
            let peers = state.bridge_service.list_peers().unwrap_or_default();
            let total = all_conns.len() + peers.len();
            if let Ok(list) = state
                .connection_service
                .list_filtered(group.as_deref(), db_type)
            {
                let filtered_peers = peers
                    .into_iter()
                    .filter(|p| {
                        group
                            .as_deref()
                            .is_none_or(|g| p.group_name.eq_ignore_ascii_case(g))
                            && db_type.is_none_or(|t| p.db_type == t)
                    })
                    .collect();
                connections::push_connections(weak, list, filtered_peers, &all_conns, total);
            }
        }
        AppCommand::FilterBackups {
            group,
            db_type,
            status,
        } => {
            let grouped = filters
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .bk_grouped_by_date;
            if let Ok(list) = state
                .backup_service
                .list_filtered(group.as_deref(), db_type, status)
            {
                backups::push_backups(weak, list, grouped);
            }
        }
        AppCommand::BackupGroup { group_name } => {
            match state.bridge_service.backup_all_in_group(&group_name).await {
                Ok(results) => {
                    let ok = results
                        .iter()
                        .filter(|r| r.entry.status == BackupStatus::Success)
                        .count();
                    let fail = results.len().saturating_sub(ok);
                    let mut seen = std::collections::HashSet::new();
                    for r in results
                        .iter()
                        .filter(|r| r.entry.status == BackupStatus::Success)
                    {
                        if seen.insert((r.entry.source_kind, r.connection_id))
                            && let Err(err) = state
                                .retention_service
                                .run_for_endpoint(r.entry.source_kind, r.connection_id)
                                .await
                        {
                            tracing::error!(
                                connection_id = r.connection_id,
                                error = %err,
                                "post-backup retention failed"
                            );
                        }
                    }
                    let msg = format!(
                        "Done: {ok} success{}",
                        if fail > 0 {
                            format!(", {fail} failed")
                        } else {
                            String::new()
                        }
                    );
                    show_toast(
                        weak,
                        msg,
                        if fail > 0 {
                            ToastKind::Error
                        } else {
                            ToastKind::Success
                        },
                    );
                }
                Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
            }
            let weak_c = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(w) = weak_c.upgrade() {
                    w.set_backup_all_busy(false);
                    w.set_backup_group_busy(false);
                }
            });
            refresh_all_views(&state, weak, filters).await;
        }
        AppCommand::BackupConnection { connection_id } => {
            match state.backup_service.backup_connection(connection_id).await {
                Ok(res) if res.entry.status == BackupStatus::Success => {
                    if let Err(err) = state
                        .retention_service
                        .run_for_endpoint(BackupSourceKind::Direct, connection_id)
                        .await
                    {
                        tracing::error!(
                            connection_id,
                            error = %err,
                            "post-backup retention failed"
                        );
                    }
                    show_toast(weak, "Backup saved".to_string(), ToastKind::Success);
                }
                Ok(res) => {
                    show_toast(
                        weak,
                        res.entry
                            .error_msg
                            .unwrap_or_else(|| "Backup failed".to_string()),
                        ToastKind::Error,
                    );
                }
                Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
            }
            refresh_all_views(&state, weak, filters).await;
        }
        AppCommand::CreateConnection { input } => match state.connection_service.create(input) {
            Ok(_) => {
                let weak_c = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = weak_c.upgrade() {
                        w.set_conn_modal_open(false);
                    }
                });
                show_toast(weak, "Connection added".to_string(), ToastKind::Success);
                refresh_all_views(&state, weak, filters).await;
            }
            Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
        },
        AppCommand::UpdateConnection { id, input } => {
            match state.connection_service.update(id, input) {
                Ok(_) => {
                    let weak_c = weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(w) = weak_c.upgrade() {
                            w.set_conn_modal_open(false);
                        }
                    });
                    show_toast(weak, "Connection updated".to_string(), ToastKind::Success);
                    refresh_all_views(&state, weak, filters).await;
                }
                Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
            }
        }
        AppCommand::DeleteConnection { id } => match state.connection_service.delete(id) {
            Ok(()) => {
                show_toast(weak, "Connection removed".to_string(), ToastKind::Info);
                refresh_all_views(&state, weak, filters).await;
            }
            Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
        },
        AppCommand::WipeDatabase { connection_id } => {
            match state.backup_service.wipe_database(connection_id).await {
                Ok(()) => show_toast(weak, "Database wiped".to_string(), ToastKind::Success),
                Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
            }
        }
        AppCommand::RestoreBackup { backup_id, target } => {
            match state.backup_service.restore(backup_id, target).await {
                Ok(()) => {
                    let weak_c = weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(w) = weak_c.upgrade() {
                            w.set_restore_busy(false);
                            w.set_restore_modal_open(false);
                        }
                    });
                    show_toast(weak, "Restore complete".to_string(), ToastKind::Success);
                }
                Err(err) => {
                    let weak_c = weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(w) = weak_c.upgrade() {
                            w.set_restore_busy(false);
                        }
                    });
                    show_toast(weak, err.to_string(), ToastKind::Error);
                }
            }
        }
        AppCommand::DeleteBackup { backup_id } => {
            match state.backup_service.delete_backup(backup_id) {
                Ok(()) => {
                    show_toast(weak, "Backup deleted".to_string(), ToastKind::Info);
                    refresh_all_views(&state, weak, filters).await;
                }
                Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
            }
        }
        AppCommand::CreateSchedule { input } => match state.schedule_service.create(input) {
            Ok(_) => {
                let weak_c = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = weak_c.upgrade() {
                        w.set_sched_modal_open(false);
                    }
                });
                show_toast(weak, "Schedule created".to_string(), ToastKind::Success);
                refresh_all_views(&state, weak, filters).await;
            }
            Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
        },
        AppCommand::ToggleSchedule { id } => match state.schedule_service.toggle(id) {
            Ok(_) => refresh_all_views(&state, weak, filters).await,
            Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
        },
        AppCommand::DeleteSchedule { id } => match state.schedule_service.delete(id) {
            Ok(()) => {
                show_toast(weak, "Schedule deleted".to_string(), ToastKind::Info);
                refresh_all_views(&state, weak, filters).await;
            }
            Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
        },
        AppCommand::DeleteAllBackups { confirm } => {
            match state.danger_service.delete_all_backups(&confirm) {
                Ok(()) => {
                    danger::close_danger_modals(weak);
                    show_toast(
                        weak,
                        "All backup files deleted".to_string(),
                        ToastKind::Success,
                    );
                    refresh_all_views(&state, weak, filters).await;
                }
                Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
            }
        }
        AppCommand::CreateVpsPeer { input } => match state.bridge_service.create_peer(input) {
            Ok(_) => {
                let weak_c = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = weak_c.upgrade() {
                        w.set_vps_modal_open(false);
                    }
                });
                show_toast(weak, "VPS peer added".to_string(), ToastKind::Success);
                refresh_all_views(&state, weak, filters).await;
            }
            Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
        },
        AppCommand::UpdateVpsPeer { id, input } => {
            match state.bridge_service.update_peer(id, input) {
                Ok(_) => {
                    let weak_c = weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(w) = weak_c.upgrade() {
                            w.set_vps_modal_open(false);
                        }
                    });
                    show_toast(weak, "VPS peer updated".to_string(), ToastKind::Success);
                    refresh_all_views(&state, weak, filters).await;
                }
                Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
            }
        }
        AppCommand::DeleteVpsPeer { id } => match state.bridge_service.delete_peer(id) {
            Ok(()) => {
                show_toast(weak, "VPS peer removed".to_string(), ToastKind::Info);
                refresh_all_views(&state, weak, filters).await;
            }
            Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
        },
        AppCommand::PullFromVps { peer_id } => {
            match state.bridge_service.pull_from_vps(peer_id).await {
                Ok(res) => {
                    if let Err(err) = state
                        .retention_service
                        .run_for_endpoint(BackupSourceKind::VpsPull, peer_id)
                        .await
                    {
                        tracing::error!(peer_id, error = %err, "post-pull retention failed");
                    }
                    let msg = format!(
                        "Pulled {} ({}){}",
                        res.peer_name,
                        fmt_size(res.entry.file_size),
                        if res.restored_to_local_db {
                            " & restored to local DB"
                        } else {
                            " (VPS staging deleted)"
                        }
                    );
                    show_toast(weak, msg, ToastKind::Success);
                }
                Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
            }
            let weak_c = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(w) = weak_c.upgrade() {
                    w.set_pull_busy(false);
                }
            });
            refresh_all_views(&state, weak, filters).await;
        }
        AppCommand::RevealBackup { backup_id } => {
            if let Err(err) = state.backup_service.reveal_backup(backup_id) {
                show_toast(weak, err.to_string(), ToastKind::Error);
            }
        }
        AppCommand::MigrateEndpoints { source, dest } => {
            match state.bridge_service.migrate_endpoints(source, dest).await {
                Ok(res) => {
                    let weak_c = weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(w) = weak_c.upgrade() {
                            w.set_migrate_busy(false);
                            w.set_migrate_modal_open(false);
                        }
                    });
                    show_toast(
                        weak,
                        format!(
                            "Migrated {} -> {} ({})",
                            res.source_name,
                            res.dest_name,
                            fmt_size(res.entry.file_size)
                        ),
                        ToastKind::Success,
                    );
                    refresh_all_views(&state, weak, filters).await;
                }
                Err(err) => {
                    let weak_c = weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(w) = weak_c.upgrade() {
                            w.set_migrate_busy(false);
                        }
                    });
                    show_toast(weak, err.to_string(), ToastKind::Error);
                }
            }
        }
        AppCommand::SetRunInBackground { enabled } => {
            match state.settings_service.set_run_in_background(enabled) {
                Ok(_) => {
                    show_toast(
                        weak,
                        if enabled {
                            "Background mode enabled — closing window keeps ChronoBase in tray"
                                .to_string()
                        } else {
                            "Background mode disabled".to_string()
                        },
                        ToastKind::Info,
                    );
                    refresh_all_views(&state, weak, filters).await;
                }
                Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
            }
        }
        AppCommand::SetRunOnStartup { enabled } => {
            match state.settings_service.set_run_on_startup(enabled) {
                Ok(_) => {
                    show_toast(
                        weak,
                        if enabled {
                            "ChronoBase will start in tray on OS login".to_string()
                        } else {
                            "OS startup disabled".to_string()
                        },
                        ToastKind::Info,
                    );
                }
                Err(err) => {
                    let weak_c = weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(w) = weak_c.upgrade() {
                            w.set_startup_enabled(!enabled);
                        }
                    });
                    show_toast(weak, err.to_string(), ToastKind::Error);
                }
            }
        }
        AppCommand::UpdateRetentionPolicy { policy, frequency } => {
            match state.settings_service.update_retention(policy, frequency) {
                Ok(_) => {
                    show_toast(
                        weak,
                        "Retention policy saved".to_string(),
                        ToastKind::Success,
                    );
                    refresh_all_views(&state, weak, filters).await;
                }
                Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
            }
        }
        AppCommand::PreviewRetention => match state.retention_service.preview() {
            Ok(plan) => {
                let text = format!(
                    "{} snapshot(s), {} will be deleted",
                    plan.to_delete.len(),
                    fmt_size(plan.bytes_freed)
                );
                let weak_c = weak.clone();
                let text_c = text.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = weak_c.upgrade() {
                        w.set_retention_preview_text(text_c.into());
                    }
                });
                show_toast(weak, text, ToastKind::Info);
            }
            Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
        },
        AppCommand::RunRetentionNow => {
            match state.retention_service.run().await {
                Ok(report) => {
                    let msg = if report.errors.is_empty() {
                        format!(
                            "Cleaned {} snapshot(s), freed {}",
                            report.deleted_count,
                            fmt_size(report.bytes_freed)
                        )
                    } else {
                        format!(
                            "Cleaned {} snapshot(s) with {} error(s): {}",
                            report.deleted_count,
                            report.errors.len(),
                            report.errors[0]
                        )
                    };
                    show_toast(
                        weak,
                        msg,
                        if report.errors.is_empty() {
                            ToastKind::Success
                        } else {
                            ToastKind::Error
                        },
                    );
                }
                Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
            }
            let weak_c = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(w) = weak_c.upgrade() {
                    w.set_retention_busy(false);
                    w.set_retention_preview_text("".into());
                }
            });
            refresh_all_views(&state, weak, filters).await;
        }
        AppCommand::ScheduleFailed(ev) => {
            let msg = format!(
                "Schedule '{}' failed ({}): {}",
                ev.schedule_name,
                ev.failed_connections.join(", "),
                ev.error_summary
            );
            show_toast(weak, msg, ToastKind::Error);
            refresh_all_views(&state, weak, filters).await;
        }
        AppCommand::CheckReleases { silent } => {
            match state.updater_service.check_releases().await {
                Ok(res) => {
                    releases::push_releases(weak, res, true);
                }
                Err(err) => {
                    let weak_c = weak.clone();
                    let err_msg = err.to_string();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(w) = weak_c.upgrade() {
                            w.set_rel_check_busy(false);
                            w.set_rel_status_note(
                                format!("Release check failed: {err_msg}").into(),
                            );
                        }
                    });
                    if !silent {
                        show_toast(weak, err.to_string(), ToastKind::Error);
                    }
                }
            }
        }
        AppCommand::InstallRelease { tag_name } => {
            show_toast(
                weak,
                format!("Downloading & verifying {tag_name}..."),
                ToastKind::Info,
            );
            let check = state.updater_service.check_releases().await;
            let res: Result<(), String> = match check {
                Ok(info) => {
                    if let Some(rel) = info.releases.into_iter().find(|r| r.tag_name == tag_name) {
                        match state.updater_service.download_and_verify(&rel).await {
                            Ok(staged) => {
                                if let Err(err) = state.store.flush_now() {
                                    tracing::warn!(error = %err, "flush before update failed");
                                }
                                state
                                    .updater_service
                                    .launch_installer_and_reopen(&staged)
                                    .map_err(|e| e.to_string())
                            }
                            Err(e) => Err(e.to_string()),
                        }
                    } else {
                        Err(format!("Release {tag_name} not found"))
                    }
                }
                Err(e) => Err(e.to_string()),
            };

            match res {
                Ok(()) => {
                    let _ = slint::invoke_from_event_loop(|| {
                        let _ = slint::quit_event_loop();
                    });
                }
                Err(err_msg) => {
                    let weak_c = weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(w) = weak_c.upgrade() {
                            w.set_rel_install_busy(false);
                            w.set_rel_installing_tag("".into());
                        }
                    });
                    show_toast(weak, err_msg, ToastKind::Error);
                }
            }
        }
        AppCommand::ResetEverything { confirm } => {
            match state.danger_service.reset_everything(&confirm) {
                Ok(()) => {
                    danger::close_danger_modals(weak);
                    show_toast(
                        weak,
                        "ChronoBase has been reset".to_string(),
                        ToastKind::Info,
                    );
                    refresh_all_views(&state, weak, filters).await;
                }
                Err(err) => show_toast(weak, err.to_string(), ToastKind::Error),
            }
        }
        AppCommand::TestConnection { db_type, url } => {
            let tools = state.tool_discovery.status().await;
            let res = chronobase_core::connection::service::test_connection_url(
                db_type,
                &url,
                &tools,
                state.store.data_dir(),
            )
            .await;
            let weak_cb = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(w) = weak_cb.upgrade() {
                    w.set_conn_test_busy(false);
                    match res {
                        Ok(msg) => {
                            w.set_conn_test_ok(true);
                            w.set_conn_test_result(msg.into());
                        }
                        Err(e) => {
                            w.set_conn_test_ok(false);
                            w.set_conn_test_result(e.to_string().into());
                        }
                    }
                }
            });
        }
        AppCommand::UpdateSecurityAndOffsite {
            encrypt_at_rest,
            compress_backups,
            min_free_disk_mb,
            s3,
            s3_secret_key,
        } => {
            if let Some(secret_key) = s3_secret_key {
                let vault = default_secret_vault(state.store.data_dir());
                if let Err(e) = vault.set_secret("s3_secret_key", &secret_key) {
                    show_toast(
                        weak,
                        format!("Failed to store S3 key: {e}"),
                        ToastKind::Error,
                    );
                    return;
                }
            }
            let mut recovery_note = None;
            if encrypt_at_rest {
                let vault = default_secret_vault(state.store.data_dir());
                match get_or_init_master_key(vault.as_ref()) {
                    Ok((_, Some(rk))) => {
                        recovery_note = Some(rk);
                    }
                    Ok((_, None)) => {}
                    Err(e) => {
                        show_toast(
                            weak,
                            format!("Key vault init failed: {e}"),
                            ToastKind::Error,
                        );
                        return;
                    }
                }
            }
            match state.settings_service.update_security_and_offsite(
                encrypt_at_rest,
                compress_backups,
                min_free_disk_mb,
                s3,
            ) {
                Ok(_) => {
                    if let Some(rk) = recovery_note {
                        let weak_cb = weak.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(w) = weak_cb.upgrade() {
                                w.set_lp_script_text(
                                    format!(
                                        "IMPORTANT: Save this Recovery Key in a password manager.\nIt is only shown once and unlocks encrypted backups if your OS keyring is reset:\n\n{rk}"
                                    )
                                    .into(),
                                );
                                w.set_lp_modal_open(true);
                            }
                        });
                    }
                    show_toast(
                        weak,
                        "Security & Offsite S3 settings saved".to_string(),
                        ToastKind::Success,
                    );
                    refresh_all_views(&state, weak, filters).await;
                }
                Err(e) => show_toast(weak, e.to_string(), ToastKind::Error),
            }
        }
        AppCommand::UpdateAlerts { alerts } => match state.settings_service.update_alerts(alerts) {
            Ok(_) => {
                show_toast(weak, "Alert settings saved".to_string(), ToastKind::Success);
                refresh_all_views(&state, weak, filters).await;
            }
            Err(e) => show_toast(weak, e.to_string(), ToastKind::Error),
        },
        AppCommand::ReadBackupLog { backup_id } => {
            let entry = state
                .backup_service
                .list_filtered(None, None, None)
                .ok()
                .and_then(|list| list.into_iter().find(|b| b.id == backup_id));
            let Some(entry) = entry else {
                show_toast(weak, "Backup entry not found".to_string(), ToastKind::Error);
                return;
            };
            let Some(log_name) = entry.log_file else {
                show_toast(
                    weak,
                    "No run log recorded for this backup".to_string(),
                    ToastKind::Info,
                );
                return;
            };
            let log_path = state.store.data_dir().join("logs").join(log_name);
            let body = std::fs::read_to_string(&log_path)
                .unwrap_or_else(|e| format!("Could not read log file: {e}"));
            let title = format!("Run Log — {} ({})", entry.connection_name, entry.created_at);
            let weak_cb = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(w) = weak_cb.upgrade() {
                    w.set_log_modal_title(title.into());
                    w.set_log_modal_body(body.into());
                    w.set_log_modal_open(true);
                }
            });
        }
        AppCommand::InstallService => {
            match chronobase_core::platform::install_headless_service(state.store.data_dir()) {
                Ok(msg) => {
                    show_toast(weak, msg, ToastKind::Success);
                    refresh_all_views(&state, weak, filters).await;
                }
                Err(e) => show_toast(weak, e.to_string(), ToastKind::Error),
            }
        }
        AppCommand::UninstallService => {
            match chronobase_core::platform::uninstall_headless_service() {
                Ok(msg) => {
                    show_toast(weak, msg, ToastKind::Info);
                    refresh_all_views(&state, weak, filters).await;
                }
                Err(e) => show_toast(weak, e.to_string(), ToastKind::Error),
            }
        }
        AppCommand::TogglePinBackup { backup_id, pinned } => {
            match state.backup_service.set_pinned(backup_id, pinned) {
                Ok(entry) => {
                    chronobase_core::store::append_audit_event(
                        state.store.data_dir(),
                        if pinned { "pin_backup" } else { "unpin_backup" },
                        &format!("backup_id={}", entry.id),
                    );
                    show_toast(
                        weak,
                        if pinned {
                            format!("Pinned snapshot #{} (legal hold)", entry.id)
                        } else {
                            format!("Unpinned snapshot #{}", entry.id)
                        },
                        ToastKind::Success,
                    );
                    refresh_all_views(&state, weak, filters).await;
                }
                Err(e) => show_toast(weak, e.to_string(), ToastKind::Error),
            }
        }
        AppCommand::ForensicFreeze => {
            show_toast(
                weak,
                "Activating Forensic Freeze and capturing evidence snapshots...".to_string(),
                ToastKind::Info,
            );
            match state.backup_service.forensic_freeze().await {
                Ok(results) => {
                    chronobase_core::store::append_audit_event(
                        state.store.data_dir(),
                        "forensic_freeze",
                        &format!("snapshots={}", results.len()),
                    );
                    show_toast(
                        weak,
                        format!(
                            "Forensic Freeze ACTIVE — {} evidence snapshots pinned",
                            results.len()
                        ),
                        ToastKind::Success,
                    );
                    refresh_all_views(&state, weak, filters).await;
                }
                Err(e) => show_toast(weak, e.to_string(), ToastKind::Error),
            }
        }
        AppCommand::ClearForensicFreeze => {
            state.store.mutate_with(|d| {
                d.settings.forensic_freeze = false;
            });
            let _ = state.store.flush_now();
            chronobase_core::store::append_audit_event(
                state.store.data_dir(),
                "clear_forensic_freeze",
                "cleared",
            );
            show_toast(
                weak,
                "Forensic Freeze cleared (pinned evidence snapshots remain protected)".to_string(),
                ToastKind::Info,
            );
            refresh_all_views(&state, weak, filters).await;
        }
        AppCommand::RunBitRotScrub => {
            let repo =
                chronobase_core::backup::StoreBackupRepository::new(Arc::clone(&state.store));
            let report = chronobase_core::backup::scrub_all_backups(&state.store, &repo);
            chronobase_core::store::append_audit_event(
                state.store.data_dir(),
                "bit_rot_scrub",
                &format!(
                    "checked={} ok={} missing={} corrupted={}",
                    report.checked,
                    report.verified_ok,
                    report.missing,
                    report.corrupted.len()
                ),
            );
            if report.corrupted.is_empty() {
                show_toast(
                    weak,
                    format!(
                        "Scrub OK: {} verified, {} legacy, {} missing",
                        report.verified_ok, report.no_manifest, report.missing
                    ),
                    ToastKind::Success,
                );
            } else {
                show_toast(
                    weak,
                    format!(
                        "BIT-ROT ALERT: {} corrupted snapshot(s) detected!",
                        report.corrupted.len()
                    ),
                    ToastKind::Error,
                );
            }
        }
    }
}

fn page_guide_content(
    page: &str,
) -> (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
) {
    match page {
        "connections" => (
            "Connections Guide",
            "Store PostgreSQL and MongoDB URLs organised by group. Credentials are redacted in logs and masked on screen.",
            "Click Add connection, pick PostgreSQL or MongoDB, assign a group, and paste your connection URL.",
            "Filter by Group or Type, then click Back up group to snapshot an entire environment together.",
            "Run single-row Backup, Edit, or Wipe (requires confirmation) directly from any connection row.",
            "Run `chronobase --headless` in Task Scheduler or systemd for unattended background execution.",
        ),
        "backups" => (
            "Backups Guide",
            "Browse local .sql and MongoDB BSON snapshots stored under backups/, inspect status/size, or restore into any database.",
            "Filter backup history by group, engine type, or Success/Failed status.",
            "Click Restore on any healthy snapshot to overwrite its source DB or clone into a different URL.",
            "Failed runs record diagnostic tool output so you can spot wrong credentials or missing binaries quickly.",
            "All backup files remain portable plain dumps inside your ChronoBase backups/ folder.",
        ),
        "retention" => (
            "Automatic Retention Guide",
            "Automatically prune old snapshots while always protecting your newest good backup per database.",
            "Keep-last and max-age are both limits: a snapshot is pruned if it exceeds either limit.",
            "The newest healthy snapshot in each (connection, source) group is NEVER deleted, regardless of age.",
            "Snapshots created within the last hour and unparseable timestamps are always kept.",
            "Use Preview to inspect exact counts and bytes before enabling scheduled cleanup or running `chronobase cleanup`.",
        ),
        "schedules" => (
            "Schedules Guide",
            "Run automatic recurring snapshots on standard 5-field cron expressions using local wall-clock time.",
            "Click Add schedule, give it a clear name, and cycle Target group (All Connections or one group).",
            "Choose a preset chip (Daily 2am, Every 6h, Hourly, Weekly, Monthly) or enter custom 5-field cron.",
            "Toggle switches let you pause or resume schedules at any time without losing settings.",
            "Keep ChronoBase open or run `chronobase --headless` so scheduled jobs fire reliably.",
        ),
        "bridge" => (
            "VPS & Migrate Guide",
            "Pull encrypted snapshots from a remote VPS without exposing DB ports, OR migrate directly from one saved DB to another in one click.",
            "On the VPS run `chronobase agent-init` to generate chronobase-agent.json (0600) & 256-bit key, then start `chronobase --agent --bind 0.0.0.0:9443`.",
            "Click Add VPS peer here, enter the VPS endpoint, remote DB URL (localhost inside VPS), pairing key, and Local storage or Local DB target.",
            "Click Pull Now: authenticates via mutual HMAC-SHA256 + ChaCha20-Poly1305 AEAD, checks SHA-256, and deletes the VPS staging dump automatically.",
            "For two already configured local/remote connections, click Migrate DB -> DB and pick Source -> Destination in one click.",
        ),
        "releases" => (
            "Releases & Updates Guide",
            "Browse all published ChronoBase GitHub releases, compare versions, and install updates in one click.",
            "Opening Releases automatically checks GitHub against your installed version and shows a status note.",
            "If a newer version exists, a bottom update popup lets you download & install in one click.",
            "Every package is verified against SHA256SUMS.txt before ChronoBase closes, installs, and reopens.",
            "All your connections, schedules, settings, and backups/ data remain untouched across updates.",
        ),
        "setup" => (
            "Setup Guide",
            "Verify native PostgreSQL (pg_dump / psql) and MongoDB (mongodump / mongorestore) binaries are installed and discoverable.",
            "Install PostgreSQL Client Tools and MongoDB Database Tools using the OS tabs below.",
            "Click Re-check Tools in the header once installation completes to update sidebar pills.",
            "ChronoBase scans PATH and common OS installation directories automatically.",
            "For remote VPS pulls, install these same DB tools on the VPS where `chronobase --agent` runs.",
        ),
        "danger" => (
            "Danger Zone Guide",
            "Execute irreversible storage cleanup or a complete application reset with explicit typed confirmation.",
            "Delete all backup files wipes backups/ contents and backup history while keeping Connections, Schedules, and VPS peers.",
            "Reset everything clears connections, schedules, VPS peers, history, and files on disk back to a blank state.",
            "Both modals require typing the exact uppercase confirmation phrase before the destructive action enables.",
            "Need to empty just one database? Use Wipe on that specific row inside the Connections tab.",
        ),
        _ => (
            "Dashboard Guide",
            "Monitor overall protection status, total snapshots, disk usage, active schedules, and kick off an immediate Back up all.",
            "Add databases under Connections or configure a remote VPS peer under VPS & Migrate.",
            "Click Back up all in the header to back up all configured connections and VPS peers.",
            "Use Quick navigation tiles to jump straight to Schedules, Backups, VPS Pull, or Setup.",
            "Check Recent snapshots below for instant visibility into status, size, and relative timestamp.",
        ),
    }
}

async fn refresh_all_views(
    state: &Arc<AppState>,
    weak: &Weak<MainWindow>,
    filters: &Arc<Mutex<FilterState>>,
) {
    let f = filters.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let tools = state.tool_discovery.status().await;
    let settings = state.settings_service.get();
    let stats = DashboardStats::from_store(&state.store);
    let all_backups = state
        .backup_service
        .list_filtered(None, None, None)
        .unwrap_or_default();
    dashboard::push_dashboard(
        weak,
        stats,
        all_backups,
        &tools,
        state.store.data_dir(),
        &settings,
    );

    let all_conns = state
        .connection_service
        .list_filtered(None, None)
        .unwrap_or_default();
    let all_peers = state.bridge_service.list_peers().unwrap_or_default();
    let total_targets = all_conns.len() + all_peers.len();
    if let Ok(conns) = state
        .connection_service
        .list_filtered(f.conn_group.as_deref(), f.conn_type)
    {
        let filtered_peers = all_peers
            .iter()
            .filter(|p| {
                f.conn_group
                    .as_deref()
                    .is_none_or(|g| p.group_name.eq_ignore_ascii_case(g))
                    && f.conn_type.is_none_or(|t| p.db_type == t)
            })
            .cloned()
            .collect();
        connections::push_connections(weak, conns, filtered_peers, &all_conns, total_targets);
    }

    if let Ok(bks) =
        state
            .backup_service
            .list_filtered(f.bk_group.as_deref(), f.bk_type, f.bk_status)
    {
        backups::push_backups(weak, bks, f.bk_grouped_by_date);
    }

    if let Ok(scheds) = state.schedule_service.list() {
        schedules::push_schedules(weak, scheds, &settings);
    }

    bridge::push_vps_peers(weak, all_peers, &all_conns);
    setup::push_tools(weak, tools);
    setup::push_settings_and_service(weak, &settings);
    let freeze = settings.forensic_freeze;

    let groups = state.connection_service.list_groups().unwrap_or_default();
    let mut group_options = vec!["All Groups".to_string()];
    group_options.extend(groups);
    let type_options: Vec<String> = std::iter::once("All Types".to_string())
        .chain(DB_KIND_ORDER.iter().map(|k| k.display_name().to_string()))
        .collect();
    let status_options = vec![
        "All Status".to_string(),
        "Success".to_string(),
        "Failed".to_string(),
    ];

    let weak_freeze = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(w) = weak_freeze.upgrade() {
            w.set_forensic_freeze(freeze);
            w.set_conn_group_options(str_model(group_options.clone()));
            w.set_conn_type_options(str_model(type_options.clone()));
            w.set_bk_group_options(str_model(group_options));
            w.set_bk_type_options(str_model(type_options));
            w.set_bk_status_options(str_model(status_options));
        }
    });
}

/// Resolves a `Dropdown` index into a group filter value: index `0` is the "All" sentinel
/// (`None`), any other index selects `groups[idx - 1]`.
fn option_at(idx: i32, groups: &[String]) -> Option<String> {
    if idx <= 0 {
        None
    } else {
        groups.get(idx as usize - 1).cloned()
    }
}

/// Fixed display order for every engine-filter `Dropdown`, matching `EngineBadge`.
const DB_KIND_ORDER: [DbKind; 5] = [
    DbKind::Postgres,
    DbKind::Mongodb,
    DbKind::Mysql,
    DbKind::Sqlite,
    DbKind::Redis,
];

/// Resolves a `Dropdown` index into an engine filter value: index `0` is the "All" sentinel
/// (`None`), any other index selects `DB_KIND_ORDER[idx - 1]`.
fn db_kind_at(idx: i32) -> Option<DbKind> {
    if idx <= 0 {
        None
    } else {
        DB_KIND_ORDER.get(idx as usize - 1).copied()
    }
}

/// Wraps strings as a Slint `[string]` model for a `Dropdown`'s `options` property.
fn str_model(items: Vec<String>) -> slint::ModelRc<slint::SharedString> {
    slint::ModelRc::new(slint::VecModel::from(
        items
            .into_iter()
            .map(slint::SharedString::from)
            .collect::<Vec<_>>(),
    ))
}

fn state_opt_timeout(st: &Arc<AppState>, id: u64) -> Option<u64> {
    st.connection_service
        .get(id)
        .ok()
        .and_then(|c| c.backup_timeout_secs)
}

/// Reads the saved `pg_jobs` for a connection, so editing it without a `pg_jobs` form field
/// never silently clears the value.
fn state_opt_pg_jobs(st: &Arc<AppState>, id: u64) -> Option<u32> {
    st.connection_service.get(id).ok().and_then(|c| c.pg_jobs)
}

/// Builds the `S3Config` to save from the Security & Offsite form fields, keeping
/// `force_path_style`, `local_cache_limit_mb` and Object Lock from the saved config since the
/// UI has no fields for them.
fn merge_s3_config(
    existing: &S3Config,
    enabled: bool,
    endpoint: String,
    bucket: String,
    region: String,
    prefix: String,
    access_key: String,
) -> S3Config {
    S3Config {
        enabled,
        endpoint,
        bucket,
        region,
        prefix,
        access_key,
        secret_key: String::new(),
        force_path_style: existing.force_path_style,
        local_cache_limit_mb: existing.local_cache_limit_mb,
        object_lock_mode: existing.object_lock_mode.clone(),
        object_lock_days: existing.object_lock_days,
    }
}

/// The Alerts form's editable outbound destinations.
struct AlertUrls {
    webhook_url: Option<String>,
    slack_webhook_url: Option<String>,
    discord_webhook_url: Option<String>,
    telegram_bot_token: Option<String>,
    telegram_chat_id: Option<String>,
    heartbeat_url: Option<String>,
}

/// Builds the `AlertConfig` to save from the Alerts form fields, keeping `notify_on_success`,
/// `notify_on_failure` and quiet hours from the saved config since the UI has no fields for
/// them.
fn merge_alert_config(existing: &AlertConfig, enabled: bool, urls: AlertUrls) -> AlertConfig {
    AlertConfig {
        enabled,
        notify_on_success: existing.notify_on_success,
        notify_on_failure: existing.notify_on_failure,
        webhook_url: urls.webhook_url,
        slack_webhook_url: urls.slack_webhook_url,
        discord_webhook_url: urls.discord_webhook_url,
        telegram_bot_token: urls.telegram_bot_token,
        telegram_chat_id: urls.telegram_chat_id,
        heartbeat_url: urls.heartbeat_url,
        quiet_hours_start: existing.quiet_hours_start,
        quiet_hours_end: existing.quiet_hours_end,
    }
}

fn parse_db_kind(s: &str) -> DbKind {
    match s {
        "mongodb" => DbKind::Mongodb,
        "mysql" => DbKind::Mysql,
        "sqlite" => DbKind::Sqlite,
        "redis" => DbKind::Redis,
        _ => DbKind::Postgres,
    }
}

fn parse_opt_u32(raw: &str) -> Result<Option<u32>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<u32>()
        .map(Some)
        .map_err(|_| format!("Invalid positive integer '{trimmed}'"))
}

fn build_retention_from_ui(
    enabled: bool,
    keep_last: &str,
    max_age: &str,
    failed_age: &str,
    freq_kind: &str,
    custom_cron: &str,
) -> Result<(RetentionPolicy, CleanupFrequency), String> {
    let policy = RetentionPolicy {
        enabled,
        keep_last: parse_opt_u32(keep_last)?,
        max_age_days: parse_opt_u32(max_age)?,
        failed_max_age_days: parse_opt_u32(failed_age)?,
        gfs: None,
    };
    let frequency = match freq_kind {
        "weekly" => CleanupFrequency::Weekly,
        "monthly" => CleanupFrequency::Monthly,
        "custom" => CleanupFrequency::Custom(custom_cron.trim().to_string()),
        _ => CleanupFrequency::Daily,
    };
    Ok((policy, frequency))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("chronobase_uimod_{label}_{nanos}"));
        fs::create_dir_all(&dir).expect("create temp");
        dir
    }

    #[test]
    fn saving_security_offsite_preserves_fields_without_ui_controls() {
        let existing = S3Config {
            enabled: true,
            endpoint: "https://old.example.com".into(),
            bucket: "old-bucket".into(),
            region: "old-region".into(),
            prefix: "old-prefix".into(),
            access_key: "OLDKEY".into(),
            secret_key: "ignored".into(),
            force_path_style: false,
            local_cache_limit_mb: Some(512),
            object_lock_mode: Some("GOVERNANCE".into()),
            object_lock_days: Some(30),
        };

        let saved = merge_s3_config(
            &existing,
            true,
            "https://new.example.com".into(),
            "new-bucket".into(),
            "new-region".into(),
            "new-prefix".into(),
            "NEWKEY".into(),
        );

        assert_eq!(saved.endpoint, "https://new.example.com");
        assert_eq!(saved.bucket, "new-bucket");
        assert_eq!(saved.secret_key, "");
        assert!(
            !saved.force_path_style,
            "force_path_style must survive a save"
        );
        assert_eq!(saved.local_cache_limit_mb, Some(512));
        assert_eq!(saved.object_lock_mode.as_deref(), Some("GOVERNANCE"));
        assert_eq!(saved.object_lock_days, Some(30));
    }

    #[test]
    fn saving_alerts_preserves_fields_without_ui_controls() {
        let existing = AlertConfig {
            enabled: true,
            notify_on_success: true,
            notify_on_failure: false,
            webhook_url: Some("https://old.example.com/hook".into()),
            slack_webhook_url: None,
            discord_webhook_url: None,
            telegram_bot_token: None,
            telegram_chat_id: None,
            heartbeat_url: None,
            quiet_hours_start: Some(22),
            quiet_hours_end: Some(7),
        };

        let saved = merge_alert_config(
            &existing,
            true,
            AlertUrls {
                webhook_url: Some("https://new.example.com/hook".into()),
                slack_webhook_url: None,
                discord_webhook_url: None,
                telegram_bot_token: None,
                telegram_chat_id: None,
                heartbeat_url: None,
            },
        );

        assert_eq!(
            saved.webhook_url.as_deref(),
            Some("https://new.example.com/hook")
        );
        assert!(
            saved.notify_on_success,
            "notify_on_success must survive a save"
        );
        assert!(
            !saved.notify_on_failure,
            "notify_on_failure must survive a save"
        );
        assert_eq!(saved.quiet_hours_start, Some(22));
        assert_eq!(saved.quiet_hours_end, Some(7));
    }

    #[test]
    fn editing_a_connection_preserves_pg_jobs() {
        let dir = temp_dir("pgjobs");
        let state = Arc::new(AppState::build(&dir).expect("build state"));

        let created = state
            .connection_service
            .create(CreateConnectionInput {
                name: "Prod".into(),
                group_name: "".into(),
                db_type: DbKind::Postgres,
                url: Secret::new("postgresql://user:pass@localhost:5432/db"),
                notes: "".into(),
                retention: None,
                backup_timeout_secs: None,
                pg_format: Default::default(),
                pg_jobs: Some(4),
                include_globals: false,
            })
            .expect("create");

        // Mirrors on_save_connection: read the saved pg_jobs before building the update,
        // since the edit form has no pg_jobs field of its own.
        let preserved_pg_jobs = state_opt_pg_jobs(&state, created.id);
        let preserved_timeout = state_opt_timeout(&state, created.id);
        assert_eq!(preserved_pg_jobs, Some(4));

        state
            .connection_service
            .update(
                created.id,
                UpdateConnectionInput {
                    name: "Prod Renamed".into(),
                    group_name: "Default".into(),
                    db_type: DbKind::Postgres,
                    url: Secret::new("postgresql://user:pass@localhost:5432/db"),
                    notes: "".into(),
                    retention: None,
                    backup_timeout_secs: preserved_timeout,
                    pg_format: Default::default(),
                    pg_jobs: preserved_pg_jobs,
                    include_globals: false,
                },
            )
            .expect("update");

        let after = state.connection_service.get(created.id).expect("get");
        assert_eq!(after.pg_jobs, Some(4), "pg_jobs must survive an edit");

        drop(state);
        let _ = fs::remove_dir_all(&dir);
    }
}
