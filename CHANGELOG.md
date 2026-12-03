# Changelog

All notable changes to ChronoBase will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.2] - 2026-12-03

### Changed
- **New Brand Logo & Icon Suite:** Added vector `logo/logo.svg`, `logo/favicon.svg`, `logo/favicon.ico`, `logo/logo.png`, `logo/logo-app-icon.png`, `logo/logo.jpg`, and `logo/apple-touch-icon.png`, and updated the desktop app icon, sidebar brand mark, Web UI favicon, and README header.

## [1.0.1] - 2026-12-03

### Added
- **Keyboard Command Palette (`Ctrl+K`):** Press `Ctrl+K` anywhere in the desktop UI to jump directly to any tab or trigger **Back up all** / **Scrub Checksums**.
- **Read-Only AI/MCP Health Endpoint:** Added `GET /api/v1/mcp/health` to `chronobase --web` returning read-only snapshot, encryption, and audit-chain health JSON.
- **End-to-End Tamper Detection Test & Winget Manifest:** Added `encryption_manifest_tamper_detection_and_decrypt_round_trip` integration test (`encrypt -> corrupt -> detect -> verify`) and `packaging/winget/SubhamMaity.ChronoBase.yaml`.

## [1.0.0] - 2026-12-03

### Added
- **Standalone Decryption, Benchmark & Diagnostic CLI:** Added `chronobase decrypt <in> <out> [--recovery-key CBREC-...]` for standalone `.cbenc` recovery, `chronobase bench [--json]` for local gzip/XChaCha20-Poly1305 throughput measurement, and `chronobase diag-bundle [out.json]` for local-only redacted diagnostic bundles.
- **Trust, Spec & Runbook Documentation:** Added `SECURITY.md` (threat model & vulnerability disclosure), `SPEC.md` (open `CBENC1`, `.manifest.json`, and `audit.jsonl` specifications), and `RUNBOOKS.md` (3-2-1 setup, Forensic Freeze playbook, offline disaster recovery).
- **Containers & Package Manager Manifests:** Added multi-stage `Dockerfile`, `docker-compose.yml`, `packaging/scoop/chronobase.json`, and `packaging/homebrew/chronobase.rb`.

## [0.10.0] - 2026-12-03

### Added
- **Tamper-Evident Hash-Chained Audit Log:** Upgraded `logs/audit.jsonl` with SHA-256 `prev_hash` / `hash` chaining and added `chronobase audit-verify [--json]` to detect tampering.
- **Compliance Report Export:** Added `chronobase compliance [--format csv]` exporting encryption, verification, retention, legal-hold, and audit-chain status in JSON or CSV.
- **Embedded Headless Web UI, Scoped REST API & Prometheus `/metrics`:** Added `chronobase --web [--bind 127.0.0.1:8080] [--token <secret>]` serving a zero-Node HTML status console, Bearer-authenticated `/api/v1/*` endpoints with RBAC roles (`Viewer`/`Operator`/`Admin`), and `/metrics`.
- **Split Recovery Key & Governance Fields:** Added 2-of-2 XOR recovery key splitting (`split_recovery_key_2of2` / `combine_recovery_key_2of2`), environment tags (`environment`), data residency region tags (`residency_region`), and alert quiet hours (`quiet_hours_start` / `quiet_hours_end`).

### Fixed
- **Responsive Release Notes Layout:** Replaced fixed-height `ListView` rows with auto-sizing `ScrollView` cards in **Releases & Updates**, and filtered out Markdown table lines so release notes never overlap on small screens or wrap poorly on wide screens.

## [0.9.0] - 2026-12-03

### Added
- **Multi-Engine Support (MySQL/MariaDB, SQLite, Redis/Valkey):** Added native `mysqldump`/`mariadb-dump` + `mysql` restore, online `sqlite3 .backup` (with safe file-copy fallback), and `redis-cli --rdb` snapshot support alongside PostgreSQL and MongoDB.
- **Diagnostics & Machine-Readable CLI:** Added `chronobase doctor [--json]` (checks tools, disk space, permissions, key vault), `chronobase backup --conn <id>`, and `--json` output on `chronobase list`.
- **Portable Config Export & `.env` Import:** Added `chronobase config export` (secret-free JSON) and `chronobase config import-env <file>` to auto-discover database URLs from `.env` files.
- **Schedule Run Now & Cron Preview:** Added an instant **Run** button per schedule row and `next_runs_preview` helper, plus cloud provider presets (`cloud_provider_presets`).

### Security & UI Fixes
- **Strict URL & Endpoint Masking:** All connection URLs, VPS endpoints (`host:port`), remote DB URLs, pairing keys, S3 keys, and webhook URLs are now masked (`••••••••••••`) across **Connections**, **VPS & Migrate**, **Restore**, and **Setup** forms/tables.
- **Formatted Release Notes:** Stripped raw Markdown headings/links/backticks and boilerplate intro lines in the **Releases** tab so every release displays clean bullet points.

## [0.8.0] - 2026-12-03

### Added
- **Legal Hold Pinning & GFS Retention:** Pin individual snapshots (`Pin` / `chronobase pin <id>`) so automatic retention and manual deletes cannot remove them, plus Grandfather-Father-Son (`GfsPolicy`) hourly/daily/weekly/monthly/yearly bucket protection.
- **Forensic Freeze Mode:** One-click incident mode (**Danger Zone → Activate Freeze** or `chronobase freeze`) that locks all deletions/retention, snapshots all databases immediately, and marks them as pinned forensic evidence.
- **Backup Anomaly Detection & Bit-Rot Scrubber:** Automatically flags sharp snapshot size drops (`anomaly_drop_pct`, pausing retention pruning) and adds on-demand SHA-256 manifest scrubbing (`Scrub Checksums` / `chronobase scrub`).
- **Table / Collection-Level Partial Restore:** Restore specific PostgreSQL tables (`--table`) or MongoDB namespaces (`--nsInclude`) into a different target database from the Restore modal.
- **Automated Restore Drills & Assertions:** `chronobase drill <id> <scratch-url>` restores into a scratch DB, measures RTO duration, and supports SQL/Mongo post-restore assertions.
- **Advanced Connectivity & Concurrency:** SSH bastion tunnels (`SshTunnelConfig`), read-replica dump routing, custom TLS CA bundles (`PGSSLROOTCERT`), PgBouncer/Supavisor pooler detection, MongoDB `--oplog`, `pg_basebackup` PITR spec, S3 Object Lock headers, schema drift diff, deterministic PII masking helpers, append-only `logs/audit.jsonl`, and bounded concurrent `backup_group` execution.

## [0.7.0] - 2026-12-03

### Added
- **Encryption at Rest (`CBENC1`) & OS Key Vault:** Optional chunked `XChaCha20-Poly1305` encryption-at-rest for backups (with optional `flate2` gzip compression), OS keyring integration (Windows Credential Manager, macOS Keychain, Linux `secret-tool`, or `0600` sealed vault fallback), and one-time recovery key generation.
- **Integrity Manifests & Structural Verification:** Every backup writes a `<artifact>.manifest.json` SHA-256 checksum sidecar verified automatically before restore. Custom (`-Fc`) and Directory (`-Fd`) PostgreSQL backups are structurally verified with `pg_restore --list`.
- **PostgreSQL Dump Formats & Cluster Globals:** Per-connection `pg_format` selector (`Plain SQL`, `Custom -Fc`, `Directory -Fd`) and `pg_dumpall --globals-only` toggle for roles/tablespaces.
- **Offsite S3-Compatible Storage:** Pure-Rust AWS SigV4 S3 upload support (AWS S3, Cloudflare R2, Backblaze B2, MinIO) with vault-protected secret keys.
- **Failure Alerts & Dead-Man's Switch Heartbeat:** Outbound notifications on scheduled backup failures via Generic Webhook, Slack, Discord, and Telegram Bot API, plus dead-man's switch heartbeat pings on success.
- **Safety & Reliability Guards:** Disk-space preflight check (`min_free_disk_mb`), OS sleep-inhibitor guard during active dumps, typed database-name confirmation lock on destructive `SameDatabase` restores, and per-run backup log capture (`logs/run_*.log` + in-app **Log** viewer).
- **Connection Pre-Flight & Least-Privilege Helper:** In-modal **Test connection** button with actionable error hints and a **Least-privilege SQL** role script generator.
- **Native Headless OS Service:** Manage unattended background execution via `chronobase service install | uninstall | status` or the **Setup** tab (Windows Task Scheduler, macOS `launchd`, Linux `systemd --user`).

## [0.6.0] - 2026-12-02

### Added
- **In-App Releases & One-Click Auto-Updater:** Added a dedicated **Releases** tab showing all GitHub releases, release notes, and installed-vs-latest version comparison note (`Check for updates` / automatic check on opening **Releases**).
- **Bottom Update Popup Banner:** Automatically checks on startup; when a newer version is available, displays a bottom one-click **Download & Install** popup banner.
- **Verified Self-Update Flow:** Downloads the platform package (`setup.exe` on Windows, `.app.tar.gz` on macOS, `.tar.gz` on Linux) into `updates/`, verifies its SHA-256 digest against `SHA256SUMS.txt` (enforcing trusted GitHub origins), closes ChronoBase cleanly, installs the new version, and relaunches automatically.

## [0.5.0] - 2026-12-02

### Security & Reliability Fixes (Phase 0)
- **VPS Pull Agent URL Pinning (`B-04`):** `chronobase --agent` now requires target DB URLs to match `allowed_urls` in `chronobase-agent.json` (or `--allow-url <url>`, with explicit `--allow-any-url` opt-in), preventing a leaked pairing key from pivoting to arbitrary hosts.
- **Compact Binary Chunk Framing (`B-02`):** `EncryptedResponse::FileChunk` now uses raw binary framing (`0x01` + bytes) instead of `serde_json` integer-array serialization, eliminating 3–4x frame expansion on large/binary BSON and SQL transfers.
- **Strict `--config` Fallback Guard (`B-03`):** `is_config_flag_unsupported` now matches only precise unknown-option errors rather than any stderr containing `"--config"`, preventing unintended password fallback into `--uri=` argv.
- **Retention Endpoint Keying (`B-01`):** Retention planning and post-backup cleanup now key strictly by `(BackupSourceKind, id)` so VPS peer IDs and direct connection IDs never collide.
- **Atomic Backup Writes, Immediate Flush & Crash Sweeper (`B-06`, `B-08`):** Dumps write to `*.part`, reject 0-byte outputs, atomically rename on success, flush `chronobase-data.json` immediately after recording, and sweep stale `.part` / `.mongodump_cfg_*` / `.cb_vps_stage_*` leftovers at startup.
- **Concurrency, Pre-Restore Safety, Wipe & Missed-Run Catch-Up (`B-07`, `B-09`, `B-10`, `B-13`):** Added per-connection async backup locks, automatic pre-restore safety snapshots for `SameDatabase` restores, all-user-schema PostgreSQL wipe, startup missed-cron catch-up, and configurable per-connection timeouts (default raised to 1 hour).
- **UI & Docs Cleanup (`B-05`, `B-11`, `B-12`):** Removed duplicate Slint callback registrations in `ui/mod.rs`, corrected Dashboard guide text, and aligned `README.md` key-derivation documentation with `CBV1` implementation.

## [0.4.0] - 2026-11-27

### Added
- **Backup Retention & Auto-Cleanup (`chronobase cleanup [--dry-run]`):** Added pure `plan_retention` planner, `RetentionService::{preview, run}`, schema v4 (`AppSettings.retention`, `CleanupFrequency`, and per-connection `Connection.retention` overrides, disabled by default on v1/v3 upgrades), serialized locking against restore/migration, triggers (post-backup, startup, and `ScheduleRunner` cadence), and Slint **Schedules -> Automatic Retention** + Connection modal override controls. Retention deletes exclusively through `BackupService::delete_backup` (canonicalized `backups/` path containment), always protects the newest good snapshot per `(connection_id, source_kind)`, and never deletes snapshots under 1 hour old.
- **Scheduled Failure Notifications:** `ScheduleRunner::execute_schedule` now emits UI-free `ScheduleFailureEvent` broadcasts surfaced as GUI error toasts while preserving structured `tracing::error!` logs in `--headless`.

### Fixed
- **Backup History Cap Orphan Prevention:** `BackupRepository::record()` now evicts the oldest `Failed` entries first when exceeding 500 entries and never silently drops `Success` entries (preventing orphaned backup files/directories on disk).

## [0.3.0] - 2026-11-27

### Added
- **Unified Connections & VPS Groups (`group_name`):** Assign a `group_name` to every remote VPS peer, view and manage both Direct Connections and VPS Peers together under **Connections**, and run `ScheduleRunner` cron jobs, GUI `Back up all` / `Back up group`, and `chronobase backup` across both direct databases and VPS peers in the same group.
- **Version-Safe One-Click Migration (`VPS -> Local DB` & `DB -> DB`):** Migrate straight from any saved **VPS Peer** into a local database (or between any two direct connections) without hitting `"Add at least two connections"`, with preflight engine and PostgreSQL major-version checks before restore.
- **Background Tray Engine & OS Login Startup:** Prominent sidebar **Run in background** and **Run on OS startup** (`--tray` / `--minimized`) toggles powered by Slint's native `SystemTrayIcon` (`Shell_NotifyIconW` on Windows, `NSStatusItem` on macOS, pure-Rust `ksni` D-Bus on Linux), Windows `HKCU\...\Run` Registry, macOS `LaunchAgents`, and Linux XDG autostart. Closing the window hides to tray while keeping cron schedules live.
- **Expandable Dashboard Breakdown:** 4 KPI columns (Local + VPS targets, Success/Fail %, Direct vs VPS storage, Next Scheduled Cron Run), collapsible **Group & Storage Breakdown** with one-click per-group backup, collapsible **Tooling & Environment Health** with parsed CLI versions, and click-to-expand **Recent Snapshot Details** drawer with **Open Folder** and **Restore**.
- **Group + Date Backup History & Folder Reveal:** Snapshots are stored under `backups/<GroupSlug>/<YYYY-MM-DD>/`, grouped by **Group & Date** (`Today`, `Yesterday`, `YYYY-MM-DD`) in **Backups**, and include a **Folder** reveal button on every valid row (verified against canonical `backups/` containment before opening Explorer / Finder / `xdg-open`).

### Fixed
- **Long URL & Pairing Key Overflow:** Added `clip: true`, `min-width: 0px`, and elided placeholders to `FormField`, `CopyableCommand`, and backup error strips so long PostgreSQL/MongoDB URLs and 256-bit pairing keys stay cleanly inside input borders.

## [0.2.1] - 2026-11-27

### Fixed
- **Modal Centering & Compact Sizing:** Replaced manual `x`/`y` modal positioning and unbounded height in `ModalOverlay` with native Slint flex centering (`alignment: center`) and content-driven height (`card-content.preferred-height`), eliminating oversized vertical gaps in form modals and the stretched empty box inside `(i)` Guide modals.
- **Per-Tab `(i)` Info Button Alignment:** Constrained `PageInfoButton` to a compact `32x32` circular pill (`horizontal-stretch: 0`) aligned cleanly next to each page heading instead of stretching across the header row.
- **Toast Notification Visibility & Position:** Bound `ToastBanner` height and wrapped `Text` width explicitly (`min-width: 0px`) inside a bottom-right `alignment: end` stack so error, success, and info toast icons and messages render crisply above the bottom edge.

## [0.2.0] - 2026-11-27

### Added
- **Secure VPS Pull Bridge (`chronobase agent-init`, `chronobase --agent`, `chronobase pull`):** Pull dumps directly from remote VPS instances without exposing database ports, secured with mutual HMAC-SHA256 challenge-response, domain-separated SHA-256 subkeys, `ChaCha20-Poly1305` AEAD encryption, anti-replay nonces & 60s clock skew check, per-IP rate limiting, `--allow-ip` filtering, SHA-256 full-stream integrity verification, and guaranteed VPS staging cleanup (immediate + RAII `Drop`).
- **One-Click DB-to-DB Migration:** Migrate directly between any two configured connections (or route incoming VPS pulls straight into a local target database or `backups/` storage only).
- **Per-Tab `(i)` Help Modals:** Interactive info button on every tab (`Dashboard`, `Connections`, `Backups`, `VPS & Migrate`, `Schedules`, `Setup`, `Danger Zone`) detailing purpose and step-by-step setup.
- **Windows Installers:** Automated CI packaging for `ChronoBase-windows-x64-setup.exe` (NSIS) and `ChronoBase-windows-x64.msi` (WiX Toolset v3) alongside `ChronoBase-windows-x64-portable.zip`.

### Fixed
- **Danger Zone Layout:** Prevented action button text clipping on narrower viewports by adding `min-width: 0px` and `horizontal-stretch: 0` layout constraints.

## [0.1.0] - 2026-11-27

### Added
- Native Rust desktop UI built with **Slint** (`renderer-femtovg` default + `software` CPU fallback).
- Full feature parity with ChronoBase v1: Dashboard, Connections (grouped, masked URLs, Wipe DB), Backups (virtualized `ListView`, filters, Restore Same/Different DB, 500-entry cap), Schedules (5-field cron presets, enable/pause, `last_run`), Setup (auto-detection + OS install steps), and Danger Zone (`DELETE BACKUPS` / `DELETE EVERYTHING`).
- Headless scheduler daemon (`chronobase --headless`) and CLI subcommands (`chronobase list`, `chronobase backup --all | --group <name>`).
- 100% compatibility with v1 `chronobase-data.json` files, including automatic re-basing of stale absolute backup paths.
- Security hardening: zero shell invocation, `PGPASSWORD` env var for Postgres, `0600` temporary config/script files for MongoDB, redacted `Secret` newtype, canonicalized path-containment check before deletion, `fs4` advisory file lock, atomic writes with `sync_all` + rename, and `.corrupt-<timestamp>` recovery.
- Failed backup `error_msg` recording and inline UI inspection.

