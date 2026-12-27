# ChronoBase Step-by-Step User Guide

A visual, step-by-step walkthrough of every page in ChronoBase. Numbers in the text match the numbered badges on each screenshot. For an overview, see the [README](README.md).

---

## 1. Dashboard Overview, Quick Backups, Tray & Startup

![Dashboard Annotated](assets/guide/01_dashboard.png)

### Features Covered
- **One-Click & Group Backups:**
  1. Click **Back up all** (badge **1**) in the top-right to snapshot every configured database and VPS peer at once.
  2. Or expand **Group & storage breakdown** (badge **2**) and click **Back up** next to a single project group (`Production`, `Staging`, `Local`).
- **System Tray & Auto-Start:**
  3. Toggle **Run in background** (badge **3**) in the bottom-left sidebar so scheduled backups keep running after closing the window, and click **Run on OS startup** to launch ChronoBase automatically when you sign in.
- **Per-Run Logs:**
  4. Click any row in **Recent snapshots** (badge **4**) to inspect full backup metadata, SHA-256 verification status, and run logs.
- **Live Progress & Activity Panel (new in v1.1, not released yet):**
  - Backup, restore, pull, copy and wipe buttons show a spinner while they work, then **Done** or **Failed**.
  - Click the activity box above **Run in background** (it reads **All quiet** or **1 running**) to see running work, its current step, and the last 20 results.

![Activity panel](assets/screenshots/activity.png)

---

## 2. Connections, 5 Database Engines, Security & Least-Privilege

![Connections Annotated](assets/guide/02_connections.png)

### Features Covered
- **Five Database Engines (`PostgreSQL, MongoDB, MySQL/MariaDB, SQLite, Redis`):**
  1. Click **+ Add connection** (badge **1**), pick your engine, enter a friendly name + group, and paste your connection string (or click **+ Add VPS** for a remote agent).
- **PostgreSQL Formats & Cluster Globals:**
  - Inside the connection modal for PostgreSQL, select `Plain SQL`, `Custom (-Fc)`, or `Directory (-Fd)`, and toggle **Include cluster globals** (`pg_dumpall --globals-only`).
- **Test Connection, Pooler & TLS Checks:**
  - Click **Test connection** inside the Add/Edit modal before saving. ChronoBase checks that it can connect and warns you if the URL goes through PgBouncer or Supavisor. For a custom TLS CA certificate, set `tls_ca_cert` on the connection in `chronobase-data.json`.
- **Least-Privilege User Generator:**
  - Click **Least-privilege SQL** in the connection modal to copy a ready-to-run read-only user script instead of using an admin password.
- **SSH Bastion Tunnels & Read Replicas:**
  - These have no screen in the app yet. Close ChronoBase, then set `ssh_tunnel` or `read_replica_url` on the connection in `chronobase-data.json`. They apply to backups only; restores use the main URL directly.
- **Masked Credentials Everywhere:**
  - Notice column **3** (badge **3**): all connection URLs, passwords, and endpoints are masked (`••••••••`) across tables and forms, making screenshots safe to share.
- **One-Click Single / Group Backup:**
  - Use the filter pills (**2**) + **Back up group**, or click **Back up** / **Pull** on any row (**4**).

---

## 3. Backups History, Restore, Legal Hold & Bit-Rot Scrubbing

![Backups Annotated](assets/guide/03_backups.png)

### Features Covered
- **Organized History & Folder Reveal:**
  - Snapshots are grouped by **Project Group** and **Date** (badge **2**). Click the **Folder** icon (badge **3**) on any row to open the exact backup file in Explorer/Finder.
- **Safe One-Click Restore:**
  - Click **Restore** on any healthy snapshot. Choose **Same DB** (ChronoBase creates an automatic safety backup first and requires typing the DB name to confirm) or **Different DB**.
- **Partial Table / Collection Restore:**
  - Inside the **Restore** modal, enter a comma-separated list of PostgreSQL tables (`--table`) or MongoDB namespaces (`--nsInclude`) to restore only those items. PostgreSQL needs a **Custom** or **Directory** backup for this: a **Plain SQL** backup is always restored in full, even if you list tables.
- **Legal Hold (Pinning):**
  - Click **Pin** (badge **3**) on any critical backup (audit, tax year, pre-release). A **Pinned** snapshot can never be deleted by automatic retention or accidental deletes.
- **Tamper-Proof Manifests & Bit-Rot Scrubber:**
  - Every backup writes a `.manifest.json` SHA-256 sidecar. Click **Scrub Checksums** (badge **1**) at any time (or run `chronobase scrub`) to verify every stored file on disk against its SHA-256 hash.

---

## 4. Encrypted VPS Pull Bridge & One-Click DB-to-DB Migration

![VPS and Migrate Annotated](assets/guide/04_vps_migrate.png)

### Features Covered
- **Encrypted VPS Pull Bridge:**
  1. On your remote server, run `chronobase agent-init` to generate a pairing key, passing `--allow-url <database-url>` for each database it may back up, then start `chronobase --agent --bind 0.0.0.0:9443`. See the [VPS guide](docs/VPS-PULL.md).
  2. In the desktop app, go to **VPS & Migrate** and click **+ Add VPS peer** (badge **1**).
  3. Verify the **Key SHA-256** fingerprint (badge **2**) matches your server, then click **Pull** (badge **3**) whenever you want an encrypted snapshot (the remote staging file is auto-deleted after download).
- **DB-to-DB One-Click Migration:**
  - Click **Migrate DB -> DB** (badge **1**), pick your source (direct DB or VPS peer) and target DB, review version compatibility, and run the transfer in one click.

---

## 5. Cron Schedules, Run Now, Retention & GFS Rules

![Schedules Annotated](assets/guide/05_schedules.png)

### Features Covered
- **Automatic Cron Schedules & Run Now:**
  1. Click **+ New schedule** (badge **1**), choose a target group (or `All`), and pick a preset or 5-field cron expression.
  2. Click **Run** (badge **2**) on any schedule row to trigger it immediately. Missed runs while the PC was asleep catch up automatically on wake.
- **Automatic Retention & GFS Rules:**
  3. Under **Automatic Retention** (badge **3**), set **Keep last (count)**, **Max age (days)**, and **Failed age (days)**, then click **Preview** or **Save policy**. ChronoBase always preserves the newest healthy backup per database.
  - For Grandfather-Father-Son (GFS) calendar buckets (`hourly`, `daily`, `weekly`, `monthly`, `yearly`), close ChronoBase and set `retention.gfs` in `chronobase-data.json`.

---

## 6. Setup, Encryption at Rest, OS Vault, Offsite S3 & Alerts

![Setup Annotated](assets/guide/06_setup.png)

### Features Covered
- **Encryption at Rest (`CBENC1`):**
  - Scroll to **Security, Encryption & Offsite S3** (badge **2**) and turn on **Encryption** (`XChaCha20-Poly1305`) and **Gzip compression**.
- **Key Storage:**
  - Master keys are stored in Windows Credential Manager, macOS Keychain, or Linux `secret-tool`. Encrypted backups can currently be opened only on the computer that made them, so do not rely on them as your only copy. On that computer, `chronobase decrypt <in.cbenc> <out>` decrypts a file by hand.
- **Offsite S3 Storage:**
  - Enter your **AWS S3, Cloudflare R2, Backblaze B2, or MinIO** endpoint, bucket, region and credentials. MongoDB and PostgreSQL **Directory** backups are folders, so they upload only when encryption is on.
- **Failure Alerts & Heartbeat Switch:**
  - Configure **Slack, Discord, Telegram, or custom Webhook URLs**, plus a **Heartbeat URL** that is pinged after each successful scheduled backup. Alerts are sent for scheduled backups.
- **Tooling Health (`pg_dump`, `mongodump`, etc.):**
  - Pick your OS tab (badge **1**) and click **Re-check** to verify database CLI tools are on `PATH`.

---

## 7. In-App Releases & SHA-256 Verified Auto-Updater

![Releases Annotated](assets/guide/07_releases.png)

### Features Covered
- **In-App Releases & One-Click Updater:**
  1. Open **Releases** and click **Check for updates** (badge **1**).
  2. Review the formatted changelog for any version and click **Download & Install** (or use the bottom update banner). ChronoBase verifies the downloaded installer's SHA-256 checksum against `SHA256SUMS.txt` before launching it.

---

## 8. Danger Zone & Forensic Freeze ("I'm Hacked" Mode)

![Danger Zone Annotated](assets/guide/08_danger.png)

### Features Covered
- **Forensic Freeze ("I'm Hacked"):**
  - Click **Activate Freeze** (badge **2**) in **Danger Zone** (or run `chronobase freeze`). ChronoBase immediately snapshots every database, locks all deletions and retention pruning, and pins the snapshots as forensic evidence.
- **Guarded Destructive Actions:**
  - **Delete all backups** and **Reset everything** (badge **1**) require typing an exact confirmation phrase so nothing can be wiped by accident.

---

## 9. Keyboard Quick Command Palette (`Ctrl+K`)

![Command Palette Annotated](assets/guide/09_command_palette.png)

- Press **`Ctrl+K`** from anywhere in the app (and `Escape` to close) to jump straight to any tab or trigger **Back up all** / **Scrub Checksums**.

---

## 10. CLI, Security & Automation Commands

Run these directly from your terminal (`chronobase --help`):

| Feature | Command / Flag | What It Does |
|---|---|---|
| **Size Warnings** | Automatic on backup | Flags a backup that is more than 50% smaller than usual and pauses cleanup. |
| **Automated Restore Drills** | `chronobase drill <backup_id> <scratch_db_url>` | Restores a snapshot into a scratch DB, verifies it, and reports recovery time (RTO). |
| **System Doctor** | `chronobase doctor [--json]` | Checks DB CLI tools, disk space, file permissions, and OS key vault health. |
| **Config Export & `.env` Import** | `chronobase config export` / `config import-env .env` | Export secret-free setup JSON or auto-discover database URLs from `.env` files. |
| **Audit Log & Compliance** | `chronobase audit-verify` / `chronobase compliance --format csv` | Verifies hash-chained `logs/audit.jsonl` and exports SOC 2 / ISO compliance reports. |
| **Headless Web Console & Metrics** | `chronobase --web --token <secret>` | Serves a status page, REST API and Prometheus `/metrics`. See the [command-line reference](docs/CLI.md#web-page-rest-api-and-metrics). |
| **Standalone Benchmark & Diag Bundle** | `chronobase bench` / `chronobase diag-bundle` | Measures local gzip + `XChaCha20` throughput and exports a redacted local diagnostic bundle. |

