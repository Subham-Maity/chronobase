# ChronoBase Step-by-Step User Guide (`v1.0.1`)

A visual, step-by-step walkthrough for every feature listed in the **All Features and Why They Matter** table in [README.md](README.md). Every screenshot below is marked with numbered rounded borders and callout notes so anyone can follow along.

---

## 1. Dashboard Overview, Quick Backups, Tray & Startup

![Dashboard Annotated](assets/guide/01_dashboard.png)

### Features Covered
- **#2 One-Click & Group Backups:**
  1. Click **Back up all** (badge **1**) in the top-right to snapshot every configured database and VPS peer at once.
  2. Or expand **Group & storage breakdown** (badge **2**) and click **Back up** next to a single project group (`Production`, `Staging`, `Local`).
- **#9 System Tray & Auto-Start:**
  3. Toggle **Run in background** (badge **3**) in the bottom-left sidebar so scheduled backups keep running after closing the window, and click **Run on OS startup** to launch ChronoBase automatically when you sign in.
- **#26 Per-Run Logs:**
  4. Click any row in **Recent snapshots** (badge **4**) to inspect full backup metadata, SHA-256 verification status, and run logs.

---

## 2. Connections, 5 Database Engines, Security & Least-Privilege

![Connections Annotated](assets/guide/02_connections.png)

### Features Covered
- **#1 Five Database Engines (`PostgreSQL, MongoDB, MySQL/MariaDB, SQLite, Redis`):**
  1. Click **+ Add connection** (badge **1**), pick your engine, enter a friendly name + group, and paste your connection string (or click **+ Add VPS** for a remote agent).
- **#16 PostgreSQL Formats & Cluster Globals:**
  - Inside the connection modal for PostgreSQL, select `Plain SQL`, `Custom (-Fc)`, or `Directory (-Fd)`, and toggle **Include cluster globals** (`pg_dumpall --globals-only`).
- **#21 Test Connection, Pooler & TLS Checks:**
  - Click **Test connection** inside the Add/Edit modal before saving. ChronoBase checks reachability, warns if you are connecting through PgBouncer/Supavisor, and supports custom TLS CA certificates.
- **#22 Least-Privilege User Generator:**
  - Click **Least-privilege SQL** in the connection modal to copy a ready-to-run read-only user script instead of using an admin password.
- **#23 SSH Bastion Tunnels & Read Replicas:**
  - Expand **Advanced** in the connection modal to route backups through an SSH jump host or a read-replica URL while keeping your primary URL for restores.
- **#25 Masked Credentials Everywhere:**
  - Notice column **3** (badge **3**): all connection URLs, passwords, and endpoints are masked (`••••••••`) across tables and forms, making screenshots safe to share.
- **#2 One-Click Single / Group Backup:**
  - Use the filter pills (**2**) + **Back up group**, or click **Back up** / **Pull** on any row (**4**).

---

## 3. Backups History, Restore, Legal Hold & Bit-Rot Scrubbing

![Backups Annotated](assets/guide/03_backups.png)

### Features Covered
- **#3 Organized History & Folder Reveal:**
  - Snapshots are grouped by **Project Group** and **Date** (badge **2**). Click the **Folder** icon (badge **3**) on any row to open the exact backup file in Explorer/Finder.
- **#4 Safe One-Click Restore:**
  - Click **Restore** on any healthy snapshot. Choose **Same DB** (ChronoBase creates an automatic safety backup first and requires typing the DB name to confirm) or **Different DB**.
- **#5 Partial Table / Collection Restore:**
  - Inside the **Restore** modal, enter a comma-separated list of PostgreSQL tables (`--table`) or MongoDB namespaces (`--nsInclude`) to restore only those items.
- **#11 Legal Hold (Pinning):**
  - Click **Pin** (badge **3**) on any critical backup (audit, tax year, pre-release). A **Pinned** snapshot can never be deleted by automatic retention or accidental deletes.
- **#15 Tamper-Proof Manifests & Bit-Rot Scrubber:**
  - Every backup writes a `.manifest.json` SHA-256 sidecar. Click **Scrub Checksums** (badge **1**) at any time (or run `chronobase scrub`) to verify every stored file on disk against its SHA-256 hash.

---

## 4. Encrypted VPS Pull Bridge & One-Click DB-to-DB Migration

![VPS and Migrate Annotated](assets/guide/04_vps_migrate.png)

### Features Covered
- **#7 Encrypted VPS Pull Bridge:**
  1. On your remote server, run `chronobase agent-init` to generate a pairing key and `chronobase-agent.json`, then start `chronobase --agent --bind 0.0.0.0:9443`.
  2. In the desktop app, go to **VPS & Migrate** and click **+ Add VPS peer** (badge **1**).
  3. Verify the **Key SHA-256** fingerprint (badge **2**) matches your server, then click **Pull** (badge **3**) whenever you want an encrypted snapshot (the remote staging file is auto-deleted after download).
- **#6 DB-to-DB One-Click Migration:**
  - Click **Migrate DB -> DB** (badge **1**), pick your source (direct DB or VPS peer) and target DB, review version compatibility, and run the transfer in one click.

---

## 5. Cron Schedules, Run Now, Retention & GFS Rules

![Schedules Annotated](assets/guide/05_schedules.png)

### Features Covered
- **#8 Automatic Cron Schedules & Run Now:**
  1. Click **+ New schedule** (badge **1**), choose a target group (or `All`), and pick a preset or 5-field cron expression.
  2. Click **Run** (badge **2**) on any schedule row to trigger it immediately. Missed runs while the PC was asleep catch up automatically on wake.
- **#10 Automatic Retention & GFS Rules:**
  3. Under **Automatic Retention** (badge **3**), set **Keep last (count)**, **Max age (days)**, and **Failed age (days)**, then click **Preview** or **Save policy**. ChronoBase always preserves the newest healthy backup per database.
  - For Grandfather-Father-Son (GFS) calendar buckets (`hourly`, `daily`, `weekly`, `monthly`, `yearly`), configure `retention.gfs` in `chronobase-data.json` or via `config export` / `import`.

---

## 6. Setup, Encryption at Rest, OS Vault, Offsite S3 & Alerts

![Setup Annotated](assets/guide/06_setup.png)

### Features Covered
- **#13 Encryption at Rest (`CBENC1`):**
  - Scroll to **Security, Encryption & Offsite S3** (badge **2**) and turn on **Encryption** (`XChaCha20-Poly1305`) and **Gzip compression**.
- **#14 OS Keyring & Split Recovery Key:**
  - Master keys are stored in Windows Credential Manager, macOS Keychain, or Linux `secret-tool`. You can also generate a 2-of-2 split recovery key or decrypt standalone via `chronobase decrypt <in.cbenc> <out> --recovery-key <key>`.
- **#17 Offsite S3 Storage & Object Lock:**
  - Enter your **AWS S3, Cloudflare R2, Backblaze B2, or MinIO** endpoint, bucket, region, credentials, and optional **Object Lock** retention days.
- **#18 Failure Alerts & Heartbeat Switch:**
  - Configure **Slack, Discord, Telegram, or custom Webhook URLs**, plus a dead-man's switch **Heartbeat URL** and **Quiet Hours** so you are alerted only when it matters.
- **#26 Tooling Health (`pg_dump`, `mongodump`, etc.):**
  - Pick your OS tab (badge **1**) and click **Re-check** to verify database CLI tools are on `PATH`.

---

## 7. In-App Releases & SHA-256 Verified Auto-Updater

![Releases Annotated](assets/guide/07_releases.png)

### Features Covered
- **#27 In-App Releases & One-Click Updater:**
  1. Open **Releases** and click **Check for updates** (badge **1**).
  2. Review the formatted changelog for any version and click **Download & Install** (or use the bottom update banner). ChronoBase verifies the downloaded installer's SHA-256 checksum against `SHA256SUMS.txt` before launching it.

---

## 8. Danger Zone & Forensic Freeze ("I'm Hacked" Mode)

![Danger Zone Annotated](assets/guide/08_danger.png)

### Features Covered
- **#12 Forensic Freeze ("I'm Hacked"):**
  - Click **Activate Freeze** (badge **2**) in **Danger Zone** (or run `chronobase freeze`). ChronoBase immediately snapshots every database, locks all deletions and retention pruning, and pins the snapshots as forensic evidence.
- **Guarded Destructive Actions:**
  - **Delete all backups** and **Reset everything** (badge **1**) require typing an exact confirmation phrase so nothing can be wiped by accident.

---

## 9. Keyboard Quick Command Palette (`Ctrl+K`)

![Command Palette Annotated](assets/guide/09_command_palette.png)

- Press **`Ctrl+K`** from anywhere in the app (and `Escape` to close) to jump straight to any tab or trigger **Back up all** / **Scrub Checksums**.

---

## 10. CLI, Security & Automation Commands (Features #19, #20, #24, #28, #29, #30)

Run these directly from your terminal (`chronobase --help`):

| Feature | Command / Flag | What It Does |
|---|---|---|
| **#19 Anomaly & Schema Drift Detection** | Automatic on backup | Flags >50% size drops, pauses retention pruning, and compares schemas between runs. |
| **#20 Automated Restore Drills** | `chronobase drill <backup_id> <scratch_db_url>` | Restores a snapshot into a scratch DB, verifies it, and reports recovery time (RTO). |
| **#24 PII Masking for Staging** | Built-in `chronobase_core::backup::masking` | Deterministic masking for emails, phones, and sensitive IDs in staging clones. |
| **#26 System Doctor** | `chronobase doctor [--json]` | Checks DB CLI tools, disk space, file permissions, and OS key vault health. |
| **#28 Config Export & `.env` Import** | `chronobase config export` / `config import-env .env` | Export secret-free setup JSON or auto-discover database URLs from `.env` files. |
| **#29 Audit Log & Compliance** | `chronobase audit-verify` / `chronobase compliance --format csv` | Verifies hash-chained `logs/audit.jsonl` and exports SOC 2 / ISO compliance reports. |
| **#30 Headless Web Console & Metrics** | `chronobase --web --token <secret>` | Serves the read-only dark status UI, RBAC REST API, `/api/v1/mcp/health`, and Prometheus `/metrics`. |
| **Standalone Benchmark & Diag Bundle** | `chronobase bench` / `chronobase diag-bundle` | Measures local gzip + `XChaCha20` throughput and exports a redacted local diagnostic bundle. |

