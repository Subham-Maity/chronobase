<div align="center">

<img src="logo/logo.svg" alt="ChronoBase Logo" width="112" />

# ChronoBase
### One simple 5 MB Rust app to back up, encrypt, restore, and move your databases across your PC, servers, and cloud S3. No monthly fees.

## [Guide with Steps](./GUIDE.md)

<img src="assets/hero-architecture.svg" alt="ChronoBase Architecture" width="880" />


https://github.com/user-attachments/assets/b47a9f76-5efc-4c68-8528-122c70e23e44


<br/>

**ChronoBase** is the pure-Rust native desktop successor to [**ChronoBase v1 (Original Node.js Version)**](https://github.com/Subham-Maity/chronobase/tree/d695de05d8e5966a39b9e0b37e612e182ab9eb48).<br/>
No Node.js runtime. No Express server. No webview. Just **Rust + Slint + Tokio** in a single native desktop app, headless scheduler, and encrypted VPS pull agent.

[![Release](https://img.shields.io/github/v/release/Subham-Maity/chronobase?label=release&color=6366f1)](https://github.com/Subham-Maity/chronobase/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/Subham-Maity/chronobase/ci.yml?label=build)](https://github.com/Subham-Maity/chronobase/actions)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Built with Rust](https://img.shields.io/badge/core-Rust%20%2B%20Slint-orange?logo=rust)
![Platforms](https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-informational)
![100% Local](https://img.shields.io/badge/privacy-100%25%20local-10b981)

[**Download**](https://github.com/Subham-Maity/chronobase/releases) ·
[**Step-by-Step Guide**](GUIDE.md) ·
[**All Features**](#all-features-and-why-they-matter) ·
[**Features & Security**](#features-and-security-engine) ·
[**VPS Pull & Migration**](#vps-pull-bridge-and-db-to-db-migration) ·
[**Installation**](#installation) ·
[**Headless, Agent & CLI**](#headless-daemon-and-cli-reference) ·
[**Roadmap**](ROADMAP.md)

<br/>

**Created by [<img src="assets/icons/star.svg" width="15" height="15" align="absmiddle" alt="" /> Subham-Maity](https://github.com/Subham-Maity) · [ChronoBase v1 (d695de05)](https://github.com/Subham-Maity/chronobase/tree/d695de05d8e5966a39b9e0b37e612e182ab9eb48) · [Instagram](https://www.instagram.com/subham_xam/)**

</div>

---

## All Features and Why They Matter

| # | Feature | What It Is | Why Use It |
|---|---|---|---|
| 1 | **5 Database Engines** | Backs up **PostgreSQL, MongoDB, MySQL/MariaDB, SQLite, and Redis**. | Protect all your app databases and caches from one simple desktop app. |
| 2 | **One-Click & Group Backups** | Click **Back up all**, **Back up group**, or back up one DB at a time. | Take instant safety copies before updates, deployments, or risky changes. |
| 3 | **Organized History & Folder Reveal** | Groups every backup by **Project Group** and **Date** with a **Folder** button. | Never hunt through folders; click one icon to open the exact backup file. |
| 4 | **Safe One-Click Restore** | Restores a backup back into the **Same DB** (with automatic safety backup + typed name confirmation) or a **Different DB**. | Recover from accidental deletes without risking a blind overwrite. |
| 5 | **Partial Table / Collection Restore** | Restore only specific tables or collections instead of the entire database. | Fix one broken table in minutes without wiping the rest of your data. |
| 6 | **DB-to-DB One-Click Migration** | Copy any database directly into another (e.g., server → local laptop) with version checks. | Clone production data to your laptop or move between servers effortlessly. |
| 7 | **Encrypted VPS Pull Bridge** | Runs a tiny agent on your VPS (`--agent`) so your laptop can pull backups securely without opening database ports. | Back up private server databases safely; the temporary VPS file is auto-deleted after download. |
| 8 | **Automatic Cron Schedules & Run Now** | Set daily/hourly/weekly/monthly schedules with an instant **Run** button and missed-run catch-up. | Set it once and never forget a backup again, even if your PC was asleep. |
| 9 | **System Tray & Auto-Start** | Toggle **Run in background** and **Run on OS startup** from the sidebar, or install as a native OS service. | Keeps your scheduled backups running silently even when you close the window. |
| 10 | **Automatic Retention & GFS Rules** | Automatically cleans up old backups by count, age, or calendar buckets (hourly/daily/weekly/monthly/yearly). | Saves disk space automatically while **always keeping your newest healthy backup**. |
| 11 | **Legal Hold (Pinning)** | Click **Pin** on any important backup (tax year, audit, pre-launch). | Guarantees auto-cleanup and accidental deletes can never erase that snapshot. |
| 12 | **Forensic Freeze ("I'm Hacked")** | One-click emergency button in **Danger Zone** (`chronobase freeze`). | Immediately snapshots all databases, locks all deletions, and preserves evidence. |
| 13 | **Encryption at Rest (`CBENC1`)** | Encrypts your backup files using strong `XChaCha20-Poly1305` encryption + optional gzip compression. | Even if someone steals your hard drive or cloud bucket, they cannot read your data. |
| 14 | **OS Keyring & Split Recovery Key** | Stores your master key in Windows Credential Manager / macOS Keychain / Linux secret-tool, with 2-of-2 split recovery key support. | No plain-text master keys lying around, and you can split emergency recovery across two people. |
| 15 | **Tamper-Proof Manifests & Bit-Rot Scrubber** | Saves a SHA-256 fingerprint for every backup and checks all files on demand (**Scrub Checksums** / `chronobase scrub`). | Proves your backup files haven't silently corrupted on disk over time. |
| 16 | **PostgreSQL Formats & Cluster Globals** | Supports Plain SQL, Custom (`-Fc`), and Directory (`-Fd`) formats plus `pg_dumpall --globals-only` and `pg_basebackup`. | Faster parallel backups/restores and automatic verification with `pg_restore --list`. |
| 17 | **Offsite S3 Storage & Object Lock** | Automatically uploads backups to **AWS S3, Cloudflare R2, Backblaze B2, or MinIO** with optional Object Lock. | Protects against laptop theft, fire, or ransomware (even keys cannot delete locked objects). |
| 18 | **Failure Alerts & Heartbeat Switch** | Sends instant failure alerts to **Slack, Discord, Telegram, or Webhooks**, plus dead-man's switch pings and quiet hours. | Know immediately if a backup fails, or if your backup machine went silent. |
| 19 | **Anomaly & Schema Drift Detection** | Warns and pauses pruning if a backup suddenly shrinks by >50%, and detects added/removed tables between runs. | Catches accidental mass deletes or unexpected database changes before old backups are pruned. |
| 20 | **Automated Restore Drills** | `chronobase drill` restores a backup into a scratch DB, runs your sanity checks, and measures recovery time (RTO). | Proves your backups actually restore cleanly instead of assuming they work. |
| 21 | **Test Connection, Pooler & TLS Checks** | **Test connection** button checks reachability, warns about PgBouncer/Supavisor poolers, and supports strict TLS CA certs. | Catches wrong passwords or misconfigured poolers before you rely on a schedule. |
| 22 | **Least-Privilege User Generator** | One-click **Least-privilege SQL** script generator inside the Connection modal. | Creates a safe read-only backup user instead of using your root/admin password. |
| 23 | **SSH Bastion Tunnels & Read Replicas** | Route dumps through an SSH jump host or a read-replica URL while keeping primary URLs for restores. | Safely back up private cloud databases with zero load on your live primary server. |
| 24 | **PII Masking for Staging Clones** | Deterministic masking helpers for emails, phones, and sensitive IDs. | Share realistic staging data with developers without leaking real customer info. |
| 25 | **Masked Credentials Everywhere** | All connection URLs, IPs, endpoints, pairing keys, and tokens are hidden (`••••••`) in tables and forms. | Safe to share screenshots or screen-share without leaking database passwords or server IPs. |
| 26 | **Per-Run Logs & `chronobase doctor`** | Saves full run logs per backup (**Log** button) and runs full system health checks (`chronobase doctor`). | Quickly diagnose missing tools, low disk space, or permission issues. |
| 27 | **In-App Releases & One-Click Updater** | Dedicated **Releases** tab + bottom update banner that downloads, verifies SHA-256, and launches the installer cleanly. | Stay on the latest version in one click without hunting through GitHub. |
| 28 | **Config Export & `.env` Importer** | Export password-free setup JSON (`config export`) or auto-import URLs from `.env` (`config import-env`). | Onboard new projects in seconds and share setups safely with your team. |
| 29 | **Tamper-Evident Audit Log & Compliance** | Hash-chained `logs/audit.jsonl` (`audit-verify`) and one-click JSON/CSV compliance reports (`chronobase compliance`). | Gives auditors cryptographic proof of backups, encryption, and retention. |
| 30 | **Headless Web Console, REST API & `/metrics`** | `chronobase --web` serves a lightweight dark status UI, Bearer-token RBAC REST API, and Prometheus `/metrics`. | Monitor and trigger backups on headless Linux/Docker servers with zero Node.js overhead. |

---

## <img src="assets/icons/sparkles.svg" width="22" height="22" align="absmiddle" alt="" /> At a Glance

| | |
|---|---|
| <img src="assets/icons/zap.svg" width="16" height="16" align="absmiddle" alt="" /> **Zero Cloud, Zero Telemetry** | All connection URLs, `.sql` dumps, MongoDB BSON directories, VPS peer keys, and schedules stay 100% under your control. |
| <img src="assets/icons/layers.svg" width="16" height="16" align="absmiddle" alt="" /> **Strata Stone-Glass Native UI** | Built with **Slint 1.19** (`Geist` & `Geist Mono`), expandable **Dashboard Breakdown**, virtualized `Group · Date` history with **Folder Reveal**, in-app **Releases & One-Click Updater**, and per-tab **`(i)` Setup Guides**. |
| <img src="assets/icons/shield.svg" width="16" height="16" align="absmiddle" alt="" /> **Hardened Against Leaks & Traversal** | Passwords never enter `argv` or logs; optional `XChaCha20-Poly1305` encryption-at-rest (`CBENC1`) + OS keyring + SHA-256 `.manifest.json` verification; VPS transfers use mutual HMAC-SHA256 + `ChaCha20-Poly1305` + SHA-256 checksums. |
| <img src="assets/icons/database.svg" width="16" height="16" align="absmiddle" alt="" /> **Unified Connections, Formats & Migration** | Group Direct DBs & VPS Peers together; choose PostgreSQL `Plain SQL`, `Custom (-Fc)`, or `Directory (-Fd)` + cluster globals; test URLs & generate least-privilege SQL; migrate **`VPS -> Local DB`** or **`DB -> DB`** in one click. |
| <img src="assets/icons/clock.svg" width="16" height="16" align="absmiddle" alt="" /> **Offsite S3, Alerts, Retention & Service** | Upload snapshots to S3-compatible buckets (AWS/R2/B2/MinIO), send Webhook/Slack/Discord/Telegram failure alerts + heartbeat pings, run **Automatic Retention**, and install the native OS headless service. |
| <img src="assets/icons/database.svg" width="16" height="16" align="absmiddle" alt="" /> **Drop-In `v1` Migration** | Existing [ChronoBase v1 (`d695de05`)](https://github.com/Subham-Maity/chronobase/tree/d695de05d8e5966a39b9e0b37e612e182ab9eb48) `chronobase-data.json` files load directly and re-base stale paths. |
| <img src="assets/icons/terminal.svg" width="16" height="16" align="absmiddle" alt="" /> **GUI, Headless, Agent & CLI** | Run the desktop app interactively, `--headless` scheduler daemon, `--agent` VPS listener, or scriptable `backup`, `list`, `pull` commands. |

---

## <img src="assets/icons/layers.svg" width="22" height="22" align="absmiddle" alt="" /> Architecture

```mermaid
flowchart LR
    subgraph App["crates/app (chronobase binary)"]
        UI["Slint 1.19 Strata UI<br/>(Dashboard, Connections, Backups, VPS & Migrate, Schedules, Setup, Danger + Info Guides)"]
        CLI["CLI, --headless & --agent<br/>(backup, list, agent-init, pull)"]
        RT["BackgroundRuntime<br/>(1 dedicated tokio current_thread)"]
    end

    subgraph Core["crates/core (chronobase-core, UI-free)"]
        CONN["connection::Service"]
        BK["backup::Service + CommandRunner"]
        BRIDGE["bridge::Service + Client + Agent<br/>(HMAC-SHA256 + ChaCha20-Poly1305 + SHA-256)"]
        SCHED["schedule::Service + ScheduleRunner"]
        SYS["system::Stats + DangerService"]
        TOOLS["tools::ToolDiscovery (cached)"]
        STORE["store::JsonStore (fs4 lock + atomic write)"]
    end

    subgraph External["Database CLI Tools"]
        PG["pg_dump / psql<br/>(PGPASSWORD env)"]
        MG["mongodump / mongorestore / mongosh<br/>(0600 temp --config / --file)"]
    end

    UI <-->|mpsc + invoke_from_event_loop| RT
    CLI --> Core
    RT --> Core
    CONN --> STORE
    BK --> STORE
    BK --> TOOLS
    BRIDGE --> BK
    BRIDGE --> STORE
    SCHED --> BK
    SYS --> STORE
    BK --> PG
    BK --> MG
```

### Workspace Crates

| Crate | Purpose |
|---|---|
| [`crates/core`](crates/core/Cargo.toml) | Pure, UI-free domain crate (`chronobase-core`): typed `thiserror` errors, `Secret` redaction & URL masking, safe slugification, atomic `JsonStore` with `fs4` lock & `v1` path re-basing, cached OS tool discovery, `CommandRunner` trait (mocked via `mockall` in unit tests), backup/restore/wipe engine, `bridge` (VPS Pull Agent/Client, mutual HMAC + `ChaCha20-Poly1305` + SHA-256 verification + one-click DB-to-DB migration), single-task `ScheduleRunner`, and Danger Zone verification. |
| [`crates/app`](crates/app/Cargo.toml) | Native composition root (`chronobase`): hand-parsed CLI, `--headless` scheduler & `--agent` VPS server signal handlers, `AppState` wiring, dedicated background Tokio thread, Slint `MainWindow` callbacks & per-tab `(i)` setup guides, bundled `Geist` / `Geist Mono` fonts, and Windows `.ico` embedding. |

---

## <img src="assets/icons/shield.svg" width="22" height="22" align="absmiddle" alt="" /> Features and Security Engine

### Backup, Restore & Wipe Behavior
- **PostgreSQL (`pg_dump` & `psql`):**
  - Splits credentials using `url::Url`: passes password via `PGPASSWORD` env var and password-free URI in `argv`.
  - Dumps with `--clean --if-exists --no-owner -f <GroupSlug>/<NameSlug>_YYYYMMDD_HHMMSS.sql`.
  - Restores with `psql -v ON_ERROR_STOP=1 --single-transaction -f <file>` to either the original database or a different target URL.
  - Wipes `public` schema safely on confirmation (`60s` timeout).
- **MongoDB (`mongodump`, `mongorestore`, `mongosh`):**
  - Writes a temporary `0600` YAML config (`--config=<tmp.yaml>`) for `mongodump` / `mongorestore` (falling back to `--uri` only if the installed binary rejects `--config`) and a `0600` temporary JS script (`--file`) for `mongosh` wipe, deleted immediately via RAII `Drop` guard.
  - Same-database restores pass `--drop` so collections cleanly match the snapshot.
  - Supports `mongodb://` and MongoDB Atlas `mongodb+srv://` URIs natively.
- **Diagnostics & History Cap:**
  - Subprocess stderr is capped at 8 KB; timeouts are enforced (`600s` backup/restore, `60s` wipe, `5s` probe).
  - Failed backups record `error_msg` in `chronobase-data.json` and surface it in a dedicated detail strip on the **Backups** page.
  - Failed history entries are pruned first past 500 entries; successful snapshots are never silently evicted (only removed manually or by retention).

### Performance Profile (Measured on Windows 11 x64 Release, v0.1.0 baseline)

| Renderer Feature | Release Binary Size | Window Visible (Startup) | Idle RSS | Verification |
|---|---|---|---|---|
| `default` (`renderer-femtovg`) | **10.75 MB** (`11,270,656` B) | **139 ms** | **144.97 MB** *(includes OpenGL driver working set)* | Measured locally |
| `software` (`--no-default-features --features software`) | **10.71 MB** (`11,230,720` B) | **438 ms** | **42.16 MB** | Measured locally |

---

## <img src="assets/icons/shield.svg" width="22" height="22" align="absmiddle" alt="" /> VPS Pull Bridge and DB-to-DB Migration

Never expose PostgreSQL (`5432`) or MongoDB (`27017`) ports to the public internet just to pull production backups. ChronoBase lets you run a zero-trust, encrypted pull agent on any VPS (`chronobase --agent`) and pull snapshots in one click from your local desktop, either straight into local `backups/` storage **or** automatically restored into a local development/staging database, then **deletes the temporary dump from the VPS** once verified.

### 1. Zero-Trust VPS Pull Security Architecture

1. **Cryptographically Random 256-Bit Pairing Key:** Generated via `getrandom` inside `chronobase agent-init` and stored on the VPS in `chronobase-agent.json` with strict **`0600` POSIX permissions** (user-entered passphrases >= 24 chars use domain-tagged SHA-256 `CBV1-KEY-DERIVE:`).
2. **Per-Session Key Derivation:** Derives a fresh 32-byte `ChaCha20-Poly1305` session key per connection via `HMAC-SHA256(master_key, "CBV1-SESSION-KEY" || server_nonce || client_nonce)`.
3. **Mutual HMAC-SHA256 Challenge-Response (`subtle::ConstantTimeEq`):**
   - Server sends `ServerHello(server_nonce)`.
   - Client replies with `ClientAuth(client_nonce, timestamp, HMAC(master_key, "CBV1-CLIENT-AUTH" || server_nonce || client_nonce || ts))`.
   - Server validates timestamp skew (`+/-60s`), rejects replayed nonces (`ReplayGuard`), verifies HMAC in constant time, and proves identity back with `ServerAuth(HMAC(master_key, "CBV1-SERVER-AUTH" || client_nonce || server_nonce))`.
4. **URL Pinning, Brute-Force Lockout & IP Allowlist:** `allowed_urls` (or `--allow-url`) pins which local database URLs the VPS agent is allowed to dump; `AuthRateLimiter` locks out IPs after 5 failed handshakes; `--allow-ip` filters peers on accept.
5. **Authenticated Encryption & Binary Chunk Framing (`ChaCha20-Poly1305`):** Control frames and raw binary file chunks (`0x01` tag) use unique directional counter nonces (`DIR_C2S` / `DIR_S2C`) preventing cross-direction or replay attacks without JSON byte-array bloat.
6. **SHA-256 Integrity & Mandatory VPS Cleanup:**
   - The VPS dumps into an isolated temporary `.cb_vps_stage_*` directory, hashes all payload bytes (`SHA-256`), and streams chunks.
   - Only after the client verifies the exact `SHA-256` digest does it send `AckDelete`; the VPS agent wipes `.cb_vps_stage_*` immediately AND via an **RAII `Drop` guard** even on disconnects or timeouts.
   - Client validates every streamed path through `safe_rel_path` (blocking `..` traversal or absolute paths).

### 2. Quick Setup (Local <-> VPS Pull)

**Step A: On your VPS:**
```bash
# 1. Generate a 256-bit pairing key and 0600 config (copy the printed key)
chronobase agent-init --bind 0.0.0.0:9443

# 2. Start the agent (recommended: add --allow-ip or bind 127.0.0.1 behind SSH/Tailscale)
chronobase --agent --bind 0.0.0.0:9443 --allow-ip <YOUR_HOME_OR_TAILSCALE_IP>
```

**Step B: On your desktop app:**
1. Open **VPS & Migrate** (click the **`(i)`** button on any tab for quick in-app setup steps).
2. Click **Add VPS peer**, fill in a name, endpoint (`host:9443`), engine (`Postgres` or `MongoDB`), the VPS-local DB URL (`postgresql://user:pass@127.0.0.1:5432/app`), and the pairing key (verify the SHA-256 fingerprint matches!).
3. Choose **Pull destination**: `Local backups/ storage ONLY` **or** any local ChronoBase database connection.
4. Click **Pull** anytime (or script `chronobase pull <vps-name>`): ChronoBase authenticates, downloads encrypted, verifies SHA-256, deletes the staging file on the VPS, records the snapshot locally, and optionally pushes it straight into your chosen local DB.

### 3. One-Click Migration (`VPS -> Local DB` & `DB -> DB`)

Click **Migrate DB -> DB** under **VPS & Migrate** to pick any Source (**VPS Peer** or **Direct Connection**) and any compatible Destination **Direct Connection**. ChronoBase verifies engine compatibility and PostgreSQL major-version parity before restoring cleanly (`--clean --if-exists --no-owner` / `mongorestore --drop`), saving the snapshot under `backups/<Group>/<YYYY-MM-DD>/`.

### 4. Background System Tray & OS Startup

Use the **Run in background** card at the bottom of the left sidebar to minimize ChronoBase to the native OS system tray on window close while keeping `ScheduleRunner` cron jobs active across both direct connections and grouped VPS peers. Enable **Run on OS startup** to launch automatically with `--tray` on login (Windows `HKCU\...\Run`, macOS `LaunchAgents`, Linux XDG autostart).

---

## <img src="assets/icons/package.svg" width="22" height="22" align="absmiddle" alt="" /> Installation

Download prebuilt installers and portable archives from the [Releases page](https://github.com/Subham-Maity/chronobase/releases). Every release ships `SHA256SUMS.txt`.

### Supported Platforms

| Platform | Target | Release Installers & Archives | Status & Notes |
|---|---|---|---|
| **Windows 10 / 11 (x64)** | `x86_64-pc-windows-msvc` | `ChronoBase-windows-x64-setup.exe` (NSIS), `ChronoBase-windows-x64.msi` (MSI), `ChronoBase-windows-x64-portable.zip` | Built & verified in CI; Start Menu + Desktop shortcuts in `.exe` / `.msi` |
| **Linux (x86_64, X11 & Wayland)** | `x86_64-unknown-linux-gnu` | `ChronoBase-linux-x86_64.tar.gz`, `ChronoBase-linux-x86_64.deb` | Tested in CI; `software` feature runs without GPU |
| **macOS (Apple Silicon)** | `aarch64-apple-darwin` | `ChronoBase-macos-arm64.dmg`, `ChronoBase-macos-arm64.app.tar.gz` | Native `arm64` build tested in CI |
| **macOS (Intel)** | `x86_64-apple-darwin` | `ChronoBase-macos-x64.dmg`, `ChronoBase-macos-x64.app.tar.gz` | Cross-compiled in release CI (build-only, not tested on Intel hardware) |

### Prerequisites (Database CLI Tools)

ChronoBase invokes the official PostgreSQL and MongoDB CLI utilities directly (not bundled). GUI apps on macOS and Linux do not inherit your shell `PATH`, so ChronoBase also probes standard installation directories automatically.

<details>
<summary><strong>PostgreSQL (<code>pg_dump</code> &amp; <code>psql</code>)</strong></summary>

- **Windows:** Install from [postgresql.org/download/windows](https://www.postgresql.org/download/windows) (Command Line Tools). ChronoBase scans `PATH` and `C:\Program Files\PostgreSQL\*\bin`.
- **macOS:** `brew install libpq && brew link --force libpq` (also probes Homebrew's keg-only `/opt/homebrew/opt/libpq/bin` and `/usr/local/opt/libpq/bin`).
- **Linux (Ubuntu / Debian):** `sudo apt update && sudo apt install -y postgresql-client` (also probes `/usr/lib/postgresql/*/bin`).

</details>

<details>
<summary><strong>MongoDB (<code>mongodump</code>, <code>mongorestore</code>, <code>mongosh</code>)</strong></summary>

- **Windows:** Install Database Tools MSI from [mongodb.com/try/download/database-tools](https://www.mongodb.com/try/download/database-tools). ChronoBase scans `PATH` and `C:\Program Files\MongoDB\Tools\*\bin`.
- **macOS:** `brew tap mongodb/brew && brew install mongodb-database-tools`
- **Linux (Ubuntu / Debian):** `sudo apt install -y mongo-tools` (or extract the official Database Tools tarball into `PATH`).

</details>

---

## <img src="assets/icons/terminal.svg" width="22" height="22" align="absmiddle" alt="" /> Headless Daemon and CLI Reference

### CLI Commands

```text
chronobase [OPTIONS] [COMMAND]

COMMANDS:
  backup --all             Run backups for all connections (exit 0 if all succeed, 1 on any failure)
  backup --group <name>    Run backups for a specific group
  backup --conn <id>       Run backup for a single connection ID
  cleanup [--dry-run]      Run backup retention cleanup (or preview without deleting)
  doctor [--json]          Check DB tools, disk space, permissions, and key vault
  audit-verify [--json]    Verify tamper-evident hash chain in logs/audit.jsonl
  compliance [--format csv] Export SOC 2 / ISO compliance report (json or csv)
  bench [--json]           Benchmark local gzip & XChaCha20-Poly1305 throughput
  diag-bundle [out.json]   Generate redacted local-only diagnostic bundle
  decrypt <in> <out>       Decrypt a .cbenc backup standalone (with vault or --recovery-key)
  config export            Export secret-free connections, schedules, and retention JSON
  config import-env <file> Import database URLs from a .env file
  scrub                    Verify SHA-256 manifests across all stored snapshots
  pin / unpin <id>         Set or clear legal-hold pin on a snapshot
  freeze                   Activate Forensic Freeze mode and pin evidence snapshots
  drill <id> <url>         Restore snapshot into a scratch DB and measure RTO
  service <action>         Manage native headless OS service (install|uninstall|status)
  list [--json]            List connections (masked URLs), schedules, and recent backups
  agent-init               Generate 256-bit VPS pairing key and chronobase-agent.json (0600)
  pull <vps-name-or-id>    Pull a verified encrypted snapshot from a configured VPS peer

OPTIONS:
  --headless               Run background cron scheduler without opening a GUI window
  --web                    Run embedded headless web UI, REST API, and Prometheus /metrics
  --token <secret>         Require Bearer token for --web /api/* endpoints
  --agent                  Run the encrypted VPS Pull Agent TCP server
  --bind <host:port>       Override VPS agent listen address (default: 127.0.0.1:9443)
  --allow-ip <ip>          Allowlist client IP for --agent (repeatable)
  --data-dir <path>        Override data directory (or set CHRONOBASE_HOME)
  -h, --help               Print help message
  -V, --version            Print version
```

### Auto-Start on Boot (`--headless`)

<details>
<summary><strong>Windows: Startup folder or Task Scheduler</strong></summary>

1. Press `Win + R` → type `shell:startup` → Enter.
2. Create a shortcut to `chronobase.exe` and append `--headless` to **Target** (e.g. `"C:\Tools\ChronoBase\chronobase.exe" --headless`).

</details>

<details>
<summary><strong>macOS: <code>launchd</code></strong></summary>

Create `~/Library/LaunchAgents/com.chronobase.plist`:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
  "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>             <string>com.chronobase</string>
  <key>ProgramArguments</key>
  <array>
    <string>/Applications/ChronoBase.app/Contents/MacOS/chronobase</string>
    <string>--headless</string>
  </array>
  <key>RunAtLoad</key>         <true/>
  <key>KeepAlive</key>         <true/>
</dict>
</plist>
```

Load with `launchctl load ~/Library/LaunchAgents/com.chronobase.plist`.

</details>

<details>
<summary><strong>Linux: <code>systemd</code> user service</strong></summary>

Create `~/.config/systemd/user/chronobase.service`:

```ini
[Unit]
Description=ChronoBase Backup Scheduler
After=network-online.target

[Service]
Type=simple
ExecStart=/usr/bin/chronobase --headless
Restart=on-failure
RestartSec=5

[Install]
WantedBy=default.target
```

Enable and start: `systemctl --user enable --now chronobase`.

</details>

---

## <img src="assets/icons/folder.svg" width="22" height="22" align="absmiddle" alt="" /> Data Location & Project Structure

### Where Data Lives
1. **Override:** `--data-dir <path>` or `CHRONOBASE_HOME=<path>`.
2. **Portable mode:** If `chronobase-data.json` exists next to the executable or in the current working directory, ChronoBase uses that folder.
3. **Default OS user data dir:** `%APPDATA%\chronobase\ChronoBase\data` (Windows), `~/Library/Application Support/com.chronobase.ChronoBase` (macOS), or `~/.local/share/chronobase` (Linux).

```text
<data_dir>/
├── chronobase-data.json              ← connections, backup history (500-entry failed-first cap), schedules, vps_peers, settings (tray/startup/retention), _seq
├── chronobase-agent.json             ← 0600 VPS pairing config (generated via `chronobase agent-init`)
├── chronobase.lock                   ← advisory fs4 lock preventing concurrent store corruption
└── backups/
    └── <GroupSlug>/
        └── <YYYY-MM-DD>/
            ├── MyApp_20261127_020001.sql ← PostgreSQL dump (--clean --if-exists --no-owner)
            └── Analytics_20261127_020015/← MongoDB BSON dump folder
```

### Repository Structure

```text
.
├── assets/                     README hero SVG diagram & icons
├── crates/
│   ├── core/                   chronobase-core (store, connection, backup, bridge, schedule, tools, system)
│   │   └── tests/              end-to-end backup & VPS bridge integration tests + opt-in real DB tests
│   └── app/                    chronobase binary (CLI/headless/agent + Slint UI, Geist fonts, icons, build.rs)
│       └── ui/                 theme.slint, icons.slint, main.slint, components/, pages/
├── scripts/                    Windows (.zip + .exe NSIS + .msi WiX), Linux (.tar.gz + .deb), and macOS (.app + .dmg) scripts
├── .github/workflows/          ci.yml (3-OS + software renderer checks) & release.yml (4-target releases)
├── CHANGELOG.md                Keep a Changelog history
├── CONTRIBUTING.md             contributor guide
├── LICENSE                     MIT License
└── README.md
```

---

## <img src="assets/icons/hammer.svg" width="22" height="22" align="absmiddle" alt="" /> Building from Source

### Prerequisites
- **All platforms:** Rust toolchain (`1.95+`, workspace tested on `1.98.0`).
- **Linux (Debian / Ubuntu) build & runtime libraries:**
  ```bash
  sudo apt-get update && sudo apt-get install -y --no-install-recommends \
    libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-dev \
    libx11-dev libxcb1-dev libwayland-dev libgl1-mesa-dev
  ```

### Build & Test Commands

```bash
# Run formatting, strict clippy, and workspace tests
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Build release binary (default hardware-accelerated femtovg renderer)
cargo build --release --locked -p chronobase

# Build release binary with CPU software renderer (no GPU required)
cargo build --release --locked -p chronobase --no-default-features --features software
```

---

## <img src="assets/icons/flask.svg" width="22" height="22" align="absmiddle" alt="" /> CI and Automated Releases

- **Continuous Integration ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)):** Runs `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` on every push and PR across **Windows (`windows-latest`)**, **Linux (`ubuntu-22.04`)**, and **macOS (`macos-latest`)**, plus a dedicated Linux job checking the `--no-default-features --features software` build.
- **Automated Releases ([`.github/workflows/release.yml`](.github/workflows/release.yml)):** Triggered by pushing a `v*` tag (`git tag v0.1.0 && git push origin v0.1.0`) or manually via `workflow_dispatch`. Builds all 4 targets via [`scripts/`](scripts/package-windows.ps1), generates `SHA256SUMS.txt`, extracts release notes from [`CHANGELOG.md`](CHANGELOG.md), and publishes the GitHub Release.

---

## <img src="assets/icons/stethoscope.svg" width="22" height="22" align="absmiddle" alt="" /> Troubleshooting

- **Windows SmartScreen Warning:** Release binaries are unsigned. Click **More info → Run anyway** on first launch.
- **macOS Gatekeeper Block:** Right-click → **Open**, use **System Settings → Privacy & Security → Open Anyway**, or run `xattr -cr /Applications/ChronoBase.app`.
- **Linux Missing GPU / OpenGL:** Build with `--no-default-features --features software` to run entirely on the CPU software rasterizer; both X11 and Wayland are supported via Slint's `winit` backend.
- **Connection URL Formats:**
  - PostgreSQL: `postgresql://username:password@host:5432/database_name`
  - MongoDB: `mongodb://username:password@host:27017/database_name` or `mongodb+srv://username:password@cluster0.xxxxx.mongodb.net/database_name`

---

## <img src="assets/icons/handshake.svg" width="22" height="22" align="absmiddle" alt="" /> Author & Contributing

Built and maintained by **Subham Maity**:
- **GitHub:** [github.com/Subham-Maity](https://github.com/Subham-Maity)
- **Instagram:** [@subham_xam](https://www.instagram.com/subham_xam/)
- **Original v1:** [ChronoBase v1 (Original Node.js Version, `d695de05d8e5966a39b9e0b37e612e182ab9eb48`)](https://github.com/Subham-Maity/chronobase/tree/d695de05d8e5966a39b9e0b37e612e182ab9eb48)

Contributions, bug reports, and PRs are welcome (see [CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md), [SPEC.md](SPEC.md), and [RUNBOOKS.md](RUNBOOKS.md)).

---

## <img src="assets/icons/file-text.svg" width="22" height="22" align="absmiddle" alt="" /> License & Attribution

- ChronoBase is released under the [MIT License](LICENSE).
- Built with **[Slint](https://slint.dev)** (triple-licensed under **Slint Royalty-Free Desktop, Mobile, and Web Applications License v2.0**, **GNU GPLv3**, and **Commercial License**).
- Bundled UI fonts: **Geist** and **Geist Mono** ([SIL Open Font License 1.1](crates/app/ui/fonts/OFL.txt)).
