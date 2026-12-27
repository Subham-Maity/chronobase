//! Hidden `--ui-snapshots <out_dir>` CLI action: renders every page and modal, at two window
//! sizes, into "before" PNGs for visual review. Built only behind the `ui-snapshots` feature
//! so release binaries never link the PNG writer or `flate2` for this.

use std::cell::Cell;
use std::collections::VecDeque;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, PhysicalSize, Timer, VecModel, Weak};

use super::{
    BackupRow, ConnectionRow, GroupBreakdownRow, MainWindow, RecentBackupRow, ReleaseRow,
    ScheduleRow, ToolDetailRow, VpsPeerRow,
};

/// Builds `MainWindow` with fixture data and saves `<out_dir>/<page-or-modal>_<w>x<h>.png`
/// for every page and in-page modal, at 900x600 and 1280x800. Opens no store, no runtime,
/// no vault.
pub fn run_ui_snapshots(out_dir: &Path) -> ExitCode {
    if let Err(err) = std::fs::create_dir_all(out_dir) {
        eprintln!("Failed to create snapshot output directory: {err}");
        return ExitCode::FAILURE;
    }

    let window = match MainWindow::new() {
        Ok(w) => w,
        Err(err) => {
            eprintln!("Failed to build snapshot window: {err}");
            return ExitCode::FAILURE;
        }
    };
    fill_fixtures(&window);

    let mut queue = VecDeque::new();
    for &(w_px, h_px) in &[(900u32, 600u32), (1280u32, 800u32)] {
        for &(name, setup) in page_and_modal_jobs() {
            queue.push_back((format!("{name}_{w_px}x{h_px}"), w_px, h_px, setup));
        }
    }

    let failed = Rc::new(Cell::new(false));
    schedule_next(
        window.as_weak(),
        queue,
        out_dir.to_path_buf(),
        Rc::clone(&failed),
    );

    if let Err(err) = window.show() {
        eprintln!("Failed to show snapshot window: {err}");
        return ExitCode::FAILURE;
    }
    if let Err(err) = slint::run_event_loop() {
        eprintln!("Snapshot event loop failed: {err}");
        return ExitCode::FAILURE;
    }

    if failed.get() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

type Setup = fn(&MainWindow);
type Jobs = VecDeque<(String, u32, u32, Setup)>;

/// Pops the next (name, width, height, setup) job, applies it, lets the event loop turn once,
/// snapshots, then recurses; quits the event loop once the queue is empty.
fn schedule_next(
    weak: Weak<MainWindow>,
    mut queue: Jobs,
    out_dir: PathBuf,
    failed: Rc<Cell<bool>>,
) {
    let Some((name, w_px, h_px, setup)) = queue.pop_front() else {
        let _ = slint::quit_event_loop();
        return;
    };
    let Some(window) = weak.upgrade() else {
        failed.set(true);
        let _ = slint::quit_event_loop();
        return;
    };
    reset_modals(&window);
    setup(&window);
    window.window().set_size(PhysicalSize::new(w_px, h_px));

    Timer::single_shot(Duration::from_millis(50), move || {
        if let Some(window) = weak.upgrade() {
            match window.window().take_snapshot() {
                Ok(buf) => {
                    let path = out_dir.join(format!("{name}.png"));
                    if let Err(err) = write_png(&path, buf.as_bytes(), buf.width(), buf.height()) {
                        eprintln!("Failed to write {}: {err}", path.display());
                        failed.set(true);
                    }
                }
                Err(err) => {
                    eprintln!("Failed to snapshot {name}: {err}");
                    failed.set(true);
                }
            }
        }
        schedule_next(weak, queue, out_dir, failed);
    });
}

fn reset_modals(w: &MainWindow) {
    w.set_conn_modal_open(false);
    w.set_lp_modal_open(false);
    w.set_restore_modal_open(false);
    w.set_log_modal_open(false);
    w.set_vps_modal_open(false);
    w.set_migrate_modal_open(false);
    w.set_sched_modal_open(false);
    w.set_delete_backups_modal_open(false);
    w.set_delete_all_modal_open(false);
    w.set_guide_open(false);
    w.set_confirm_open(false);
    w.set_palette_open(false);
}

/// One entry per page, plus one per modal that opens on a given page.
fn page_and_modal_jobs() -> &'static [(&'static str, Setup)] {
    &[
        ("dashboard", |w| w.set_active_page("dashboard".into())),
        ("connections", |w| w.set_active_page("connections".into())),
        ("backups", |w| w.set_active_page("backups".into())),
        ("bridge", |w| w.set_active_page("bridge".into())),
        ("schedules", |w| w.set_active_page("schedules".into())),
        ("setup", |w| w.set_active_page("setup".into())),
        ("releases", |w| w.set_active_page("releases".into())),
        ("danger", |w| w.set_active_page("danger".into())),
        ("conn-modal", |w| {
            w.set_active_page("connections".into());
            w.set_conn_modal_open(true);
        }),
        ("lp-modal", |w| {
            w.set_active_page("connections".into());
            w.set_lp_modal_open(true);
        }),
        ("restore-modal", |w| {
            w.set_active_page("backups".into());
            w.set_restore_modal_open(true);
        }),
        ("log-modal", |w| {
            w.set_active_page("backups".into());
            w.set_log_modal_open(true);
        }),
        ("vps-modal", |w| {
            w.set_active_page("bridge".into());
            w.set_vps_modal_open(true);
        }),
        ("migrate-modal", |w| {
            w.set_active_page("bridge".into());
            w.set_migrate_modal_open(true);
        }),
        ("sched-modal", |w| {
            w.set_active_page("schedules".into());
            w.set_sched_modal_open(true);
        }),
        ("delete-backups-modal", |w| {
            w.set_active_page("danger".into());
            w.set_delete_backups_modal_open(true);
        }),
        ("delete-all-modal", |w| {
            w.set_active_page("danger".into());
            w.set_delete_all_modal_open(true);
        }),
        ("guide-modal", |w| {
            w.set_active_page("dashboard".into());
            w.set_guide_open(true);
        }),
        ("confirm-modal", |w| {
            w.set_active_page("danger".into());
            w.set_confirm_open(true);
        }),
        ("palette", |w| {
            w.set_active_page("dashboard".into());
            w.set_palette_open(true);
        }),
    ]
}

/// Minimal 8-bit RGBA PNG encoder: signature, IHDR, one zlib-compressed IDAT (each row
/// prefixed with filter-type 0 = None), IEND. `flate2` is already a workspace dependency used
/// for backup compression, so this adds no new crate.
fn write_png(path: &Path, rgba: &[u8], width: u32, height: u32) -> std::io::Result<()> {
    let mut png = Vec::with_capacity(rgba.len() / 2 + 64);
    png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit depth, color type 6 = RGBA
    write_chunk(&mut png, b"IHDR", &ihdr);

    let stride = width as usize * 4;
    let mut raw = Vec::with_capacity((stride + 1) * height as usize);
    for row in rgba.chunks_exact(stride) {
        raw.push(0); // filter type: None
        raw.extend_from_slice(row);
    }
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&raw)?;
    write_chunk(&mut png, b"IDAT", &encoder.finish()?);

    write_chunk(&mut png, b"IEND", &[]);
    std::fs::write(path, &png)
}

fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = flate2::Crc::new();
    crc.update(kind);
    crc.update(data);
    out.extend_from_slice(&crc.sum().to_be_bytes());
}

/// Repeats `base` until it reaches exactly `len` characters, for worst-case fixture text.
fn exactly(base: &str, len: usize) -> String {
    base.chars().cycle().take(len).collect()
}

fn fill_fixtures(window: &MainWindow) {
    let group_long = "Production-EU-West-Primary";
    let conn_name_60 = exactly("ConnAcctProdEuWestPrimaryAnalyticsReplicaNode-", 60);
    let file_name_90 = exactly(
        "chronobase-production-nightly-full-snapshot-2026-12-27-compressed-encrypted-verified-",
        90,
    );
    let error_400 = exactly(
        "connection timed out while running pg_dump against db-prod-01.internal:5432 after 30s; \
         check network ACLs, firewall rules and VPC peering for the production subnet, then \
         retry the backup job once connectivity to the primary database host is restored. ",
        400,
    );
    let log_body = (1..=40)
        .map(|i| {
            exactly(
                &format!(
                    "[{i:02}] pg_dump worker job={i} backend=postgres stream=stdout chunk=4096 \
                     bytes elapsed_ms={} status=running retrying=false ",
                    i * 37
                ),
                160,
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    window.set_connection_rows(
        Rc::new(VecModel::from(vec![
            ConnectionRow {
                id: 1,
                origin: "direct".into(),
                name: conn_name_60.into(),
                group_name: group_long.into(),
                db_type: "postgres".into(),
                masked_url: "postgres://••••:••••@db-01.internal:5432/app".into(),
                endpoint: "".into(),
                target_label: "Local backups/".into(),
            },
            ConnectionRow {
                id: 2,
                origin: "direct".into(),
                name: "mongo-primary".into(),
                group_name: "Default".into(),
                db_type: "mongodb".into(),
                masked_url: "mongodb://••••:••••@mongo-01:27017".into(),
                endpoint: "".into(),
                target_label: "Local backups/".into(),
            },
            ConnectionRow {
                id: 3,
                origin: "direct".into(),
                name: "mysql-reporting".into(),
                group_name: "Default".into(),
                db_type: "mysql".into(),
                masked_url: "mysql://••••:••••@mysql-01:3306".into(),
                endpoint: "".into(),
                target_label: "Local backups/".into(),
            },
            ConnectionRow {
                id: 4,
                origin: "direct".into(),
                name: "sqlite-local".into(),
                group_name: "Default".into(),
                db_type: "sqlite".into(),
                masked_url: "sqlite:///var/data/app.db".into(),
                endpoint: "".into(),
                target_label: "Local backups/".into(),
            },
            ConnectionRow {
                id: 5,
                origin: "vps".into(),
                name: "redis-cache-vps".into(),
                group_name: "Default".into(),
                db_type: "redis".into(),
                masked_url: "redis://••••@vps-01:6379".into(),
                endpoint: "••••••••••••".into(),
                target_label: "-> mongo-primary".into(),
            },
        ]))
        .into(),
    );

    window.set_backup_rows(
        Rc::new(VecModel::from(vec![
            BackupRow {
                id: 1,
                connection_name: "pg-primary".into(),
                group_name: group_long.into(),
                date_group: format!("{group_long} · Today (2026-12-27)").into(),
                file_name: file_name_90.clone().into(),
                source_kind: "Direct".into(),
                db_type: "postgres".into(),
                status: "success".into(),
                missing_on_disk: false,
                error_msg: "".into(),
                size_text: "1023.9 MB".into(),
                when_text: "2h ago".into(),
                exact_time: "2026-12-27 10:00:00".into(),
                encrypted: true,
                verified: true,
                has_log: true,
                pinned: false,
            },
            BackupRow {
                id: 2,
                connection_name: "mongo-primary".into(),
                group_name: "Default".into(),
                date_group: "Default · Today (2026-12-27)".into(),
                file_name: "mongo-primary-2026-12-27.archive.gz.cbenc".into(),
                source_kind: "Direct".into(),
                db_type: "mongodb".into(),
                status: "failed".into(),
                missing_on_disk: false,
                error_msg: error_400.clone().into(),
                size_text: "0 B".into(),
                when_text: "3h ago".into(),
                exact_time: "2026-12-27 09:00:00".into(),
                encrypted: false,
                verified: false,
                has_log: true,
                pinned: false,
            },
            BackupRow {
                id: 3,
                connection_name: "mysql-reporting".into(),
                group_name: "Default".into(),
                date_group: "Default · Yesterday (2026-12-26)".into(),
                file_name: "mysql-reporting-2026-12-26.sql.gz.cbenc".into(),
                source_kind: "Direct".into(),
                db_type: "mysql".into(),
                status: "success".into(),
                missing_on_disk: false,
                error_msg: "".into(),
                size_text: "48.2 MB".into(),
                when_text: "1d ago".into(),
                exact_time: "2026-12-26 03:00:00".into(),
                encrypted: true,
                verified: true,
                has_log: true,
                pinned: true,
            },
            BackupRow {
                id: 4,
                connection_name: "redis-cache-vps".into(),
                group_name: "Default".into(),
                date_group: "Default · Yesterday (2026-12-26)".into(),
                file_name: "redis-cache-vps-2026-12-26.rdb.cbenc".into(),
                source_kind: "VPS Pull".into(),
                db_type: "redis".into(),
                status: "success".into(),
                missing_on_disk: false,
                error_msg: "".into(),
                size_text: "12.4 MB".into(),
                when_text: "1d ago".into(),
                exact_time: "2026-12-26 03:30:00".into(),
                encrypted: true,
                verified: true,
                has_log: false,
                pinned: false,
            },
            BackupRow {
                id: 5,
                connection_name: "sqlite-local".into(),
                group_name: "Default".into(),
                date_group: "Default · Yesterday (2026-12-26)".into(),
                file_name: "sqlite-local-2026-12-26.db.cbenc".into(),
                source_kind: "Direct".into(),
                db_type: "sqlite".into(),
                status: "success".into(),
                missing_on_disk: true,
                error_msg: "".into(),
                size_text: "2.1 MB".into(),
                when_text: "1d ago".into(),
                exact_time: "2026-12-26 04:00:00".into(),
                encrypted: true,
                verified: false,
                has_log: false,
                pinned: false,
            },
        ]))
        .into(),
    );

    window.set_schedule_rows(
        Rc::new(VecModel::from(vec![
            ScheduleRow {
                id: 1,
                name: "Nightly full".into(),
                group_name: group_long.into(),
                cron_expr: "0 2 * * *".into(),
                enabled: true,
                last_run: "2026-12-27 02:00:00".into(),
            },
            ScheduleRow {
                id: 2,
                name: "Hourly incremental".into(),
                group_name: "Default".into(),
                cron_expr: "0 * * * *".into(),
                enabled: false,
                last_run: "never".into(),
            },
        ]))
        .into(),
    );

    window.set_vps_rows(
        Rc::new(VecModel::from(vec![VpsPeerRow {
            id: 1,
            name: "vps-eu-west-1".into(),
            group_name: "Default".into(),
            endpoint: "••••••••••••".into(),
            db_type: "postgres".into(),
            fingerprint: "SHA256:ab12cd34ef56".into(),
            target_label: "Local storage".into(),
            last_pull: "2026-12-26 22:00:00".into(),
        }]))
        .into(),
    );

    window.set_dash_group_rows(
        Rc::new(VecModel::from(
            (1i32..=12)
                .map(|i| GroupBreakdownRow {
                    group_name: if i == 1 {
                        group_long.into()
                    } else {
                        format!("Group-{i:02}").into()
                    },
                    local_conns: i,
                    vps_peers: i32::from(i % 3 == 0),
                    backup_count: i * 4,
                    failed_count: i32::from(i % 4 == 0),
                    total_size: format!("{i}.{i} GB").into(),
                    last_backup: "2h ago".into(),
                })
                .collect::<Vec<_>>(),
        ))
        .into(),
    );

    window.set_dash_tool_rows(
        Rc::new(VecModel::from(vec![
            ToolDetailRow {
                name: "pg_dump".into(),
                ready: true,
                version: "PostgreSQL 18.3".into(),
                path: "/usr/bin/pg_dump".into(),
            },
            ToolDetailRow {
                name: "mongodump".into(),
                ready: true,
                version: "100.9.4".into(),
                path: "/usr/bin/mongodump".into(),
            },
            ToolDetailRow {
                name: "mysqldump".into(),
                ready: false,
                version: "".into(),
                path: "".into(),
            },
            ToolDetailRow {
                name: "sqlite3".into(),
                ready: true,
                version: "3.45.1".into(),
                path: "/usr/bin/sqlite3".into(),
            },
            ToolDetailRow {
                name: "redis-cli".into(),
                ready: true,
                version: "7.2.4".into(),
                path: "/usr/bin/redis-cli".into(),
            },
        ]))
        .into(),
    );

    window.set_recent_rows(
        Rc::new(VecModel::from(vec![
            RecentBackupRow {
                id: 1,
                connection_name: "pg-primary".into(),
                group_name: group_long.into(),
                source_kind: "Direct".into(),
                db_type: "postgres".into(),
                status: "success".into(),
                size_text: "1023.9 MB".into(),
                when_text: "2h ago".into(),
                exact_time: "2026-12-27 10:00:00".into(),
                file_path: file_name_90.clone().into(),
                error_msg: "".into(),
                missing_on_disk: false,
            },
            RecentBackupRow {
                id: 2,
                connection_name: "mongo-primary".into(),
                group_name: "Default".into(),
                source_kind: "Direct".into(),
                db_type: "mongodb".into(),
                status: "failed".into(),
                size_text: "0 B".into(),
                when_text: "3h ago".into(),
                exact_time: "2026-12-27 09:00:00".into(),
                file_path: "".into(),
                error_msg: error_400.into(),
                missing_on_disk: false,
            },
        ]))
        .into(),
    );

    window.set_release_rows(
        Rc::new(VecModel::from(vec![ReleaseRow {
            tag_name: "v1.1.0".into(),
            version: "1.1.0".into(),
            title: "ChronoBase 1.1.0".into(),
            published_at: "2026-12-27".into(),
            notes: "Destinations, advanced metrics dashboard, and point-in-time restore.".into(),
            asset_name: "chronobase-windows-x64.zip".into(),
            asset_size: "18.4 MB".into(),
            is_newer: false,
            is_current: true,
            has_package: true,
        }]))
        .into(),
    );

    window.set_restore_backup_id(1);
    window.set_restore_info_db("pg-primary".into());
    window.set_restore_info_type("postgres".into());
    window.set_restore_info_size("1023.9 MB".into());
    window.set_restore_info_date("2026-12-27 10:00:00".into());
    window.set_restore_same_url_masked("postgres://••••:••••@db-01.internal:5432/app".into());
    window.set_restore_has_original(true);

    window.set_log_modal_title(file_name_90.into());
    window.set_log_modal_body(log_body.into());

    window.set_lp_script_text(
        "-- Least-privilege backup role\n\
         CREATE ROLE chronobase_backup WITH LOGIN PASSWORD '...';\n\
         GRANT CONNECT ON DATABASE app TO chronobase_backup;\n\
         GRANT pg_read_all_data TO chronobase_backup;"
            .into(),
    );

    window.set_guide_title("How backups work".into());
    window.set_guide_purpose("Understand what happens when ChronoBase runs a backup.".into());
    window.set_guide_step_1("Dump the database to a local file.".into());
    window.set_guide_step_2("Verify the SHA-256 checksum.".into());
    window.set_guide_step_3("Encrypt the verified snapshot.".into());
    window.set_guide_step_4("Copy it to every enabled destination.".into());

    window.set_confirm_title("Delete this snapshot?".into());
    window.set_confirm_body(
        "This removes the local file. Copies on other destinations are kept unless you also \
         tick \"Also delete copies\"."
            .into(),
    );
    window.set_confirm_label("Delete".into());
    window.set_confirm_destructive(true);
}
