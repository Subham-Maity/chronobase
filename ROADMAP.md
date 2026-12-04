# ChronoBase Roadmap

Upcoming features and improvements planned for future releases of **ChronoBase**.

Have a feature request or want to help prioritize? Open an issue or react with 👍 on the [Issues page](https://github.com/Subham-Maity/chronobase/issues).

---

## Upcoming Features

| # | Feature | What It Does | Current State | Priority |
|---|---|---|---|---|
| 1 | **Self-Contained Encrypted Backups (`.cbenc` Header + Passphrase)** | Embed the wrapped recovery key inside the `.cbenc` file header and add standalone passphrase support so you only need the backup file and your passphrase/recovery key on a brand-new machine. | Recovery currently requires the backup file, recovery key, and wrapped key payload from the data directory. | 🔥 High |
| 2 | **Clean-VM Isolated Recovery Testing** | Automated release verification that restores a backup in a clean VM/isolated environment using only the `.cbenc` file and recovery key (without the original machine's keyring), then runs row assertions. | `chronobase drill` supports row assertions, but clean-VM testing without the local vault depends on #1. | 🔥 High |
| 3 | **S3 / R2 Bucket Browser & Direct Restore** | Connect an AWS S3, Cloudflare R2, Backblaze B2, or MinIO bucket on a fresh machine, browse remote snapshots, and download + restore directly without needing your old local history DB. | Auto-upload is live; bucket listing/browser UI is planned. | 🔥 High |
| 4 | **Two-Way Local ↔ S3/R2 Sync (`Sync Now`)** | Catch up missed offsite uploads or mirror snapshots between your local machine and S3/R2 in one click. | Offsite uploads currently run per-backup only. | 🔥 High |
| 5 | **Scheduled Restore Drills in GUI** | Run automated restore drills (`chronobase drill`) on a recurring schedule directly from the **Schedules** tab. | Available in CLI (`chronobase drill`) with SQL/Mongo assertions and RTO measurement. | 🔥 High |
| 6 | **Scheduled DB-to-DB Sync (Standby Mirror)** | Automatically dump, verify, and restore a primary database into a standby target (e.g., Neon, RDS, or local replica) on a recurring cron schedule. | Scheduled backups and on-demand DB-to-DB migration exist separately. | 🔥 High |
| 7 | **Test S3/R2 Connection & Object Lock Pre-Flight Check** | One-click **Test Connection** button in Setup to verify bucket endpoint, credentials, write access, and Object Lock permissions before relying on a schedule. | Saves S3/R2 config without a pre-flight test button. | 🟡 Medium |
| 8 | **Optional Foreign-Key / Trigger Skip Toggle for Partial Restore** | Opt-in advanced toggle (with a clear data-integrity warning) for single-table restores when tables have foreign-key constraints to other tables. | Safe default: does not bypass FKs (restore related tables together or into a scratch DB). | 🟡 Medium |
| 9 | **Continuous PostgreSQL WAL Archiving (`--wal-sync` / PITR)** | Stream encrypted PostgreSQL WAL segments continuously to S3/R2 for near-zero-RPO point-in-time recovery without needing a separate sidecar. | Snapshot backups and `pg_basebackup` are supported; continuous WAL streaming is planned. | 🟡 Medium |
| 10 | **PostgreSQL Logical Replication Wizard & Lag Monitor** | Guided setup for `PUBLICATION` / `SUBSCRIPTION` replication between primary and standby Postgres instances, with replication-lag alerts via Discord, Slack, Telegram, or Webhooks. | Not yet implemented. | 🟡 Medium |
| 11 | **AI Agent Safety Guardrail Manifest** | Optional command-safety manifest for AI coding agent guardrails to separate safe read/drill commands from destructive live restores. | Not yet implemented. | 🟢 Low |

---

*ChronoBase includes an in-app **Releases** tab with one-click updates, so existing installs automatically pick up new releases as they ship.*
