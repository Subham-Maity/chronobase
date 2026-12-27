# Command-line reference

[← Back to README](../README.md)

The desktop app and the command line are the same program and share the same data, so databases you add in the app are available here.

## Common tasks

| Task | Command |
|---|---|
| Back up everything | `chronobase backup --all` |
| Back up one group | `chronobase backup --group Production` |
| See connection and backup IDs | `chronobase list` |
| Preview what cleanup would delete | `chronobase cleanup --dry-run` |
| Check all backup files for damage | `chronobase scrub` |
| Test that a backup restores | `chronobase drill <backup-id> <test-database-url>` |
| Add databases from a `.env` file | `chronobase config import-env .env` |

`backup` exits with code `0` when everything succeeds and `1` when any backup fails, so it fits into scripts and CI jobs.

> [!WARNING]
> `drill` restores into the URL you give it. Always use an empty test database.

## All commands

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
  decrypt <in> <out>       Decrypt a .cbenc backup using this computer's key store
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
  --bind <host:port>       Listen address (default: 127.0.0.1:9443 for --agent, 127.0.0.1:8080 for --web)
  --allow-ip <ip>          Allowlist client IP for --agent (repeatable)
  --allow-url <url>        Database URL the agent may dump, for agent-init / --agent (repeatable)
  --allow-any-url          Let clients choose any database URL on --agent (unsafe)
  --data-dir <path>        Override data directory (or set CHRONOBASE_HOME)
  --tray                   Start the app minimized to the system tray
  -h, --help               Print help message
  -V, --version            Print version
```

> [!NOTE]
> `decrypt` currently works only on the computer that made the backup. Decrypting on another computer is [planned](../ROADMAP.md).

## Run schedules without a window

`chronobase --headless` runs your schedules in the background. The easiest way to start it automatically is the built-in service, which uses Task Scheduler on Windows, `launchd` on macOS and `systemd --user` on Linux:

```bash
chronobase service install
chronobase service status
chronobase service uninstall
```

You can also click **Install Service** on the **Setup** page. To set it up by hand instead:

<details>
<summary><strong>Windows: Startup folder</strong></summary>

1. Press `Win + R`, type `shell:startup`, and press Enter.
2. Create a shortcut to `chronobase.exe` and add `--headless` to the end of **Target**, for example `"C:\Tools\ChronoBase\chronobase.exe" --headless`.

</details>

<details>
<summary><strong>macOS: launchd</strong></summary>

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
<summary><strong>Linux: systemd user service</strong></summary>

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

## Web page, REST API and metrics

`chronobase --web` starts a small status page and API, by default on `http://127.0.0.1:8080`.

```bash
chronobase --web --token <secret>
```

| Endpoint | What it returns |
|---|---|
| `GET /` | Status page |
| `GET /metrics` | Prometheus metrics |
| `GET /api/v1/status` | Backup, encryption and audit status as JSON |
| `GET /api/v1/connections` | Connection names, groups and types, without URLs |
| `POST /api/v1/backup/all` | Backs up every database |

> [!IMPORTANT]
> The token protects only `/api/` addresses. The status page and `/metrics` are open to anyone who can reach the port, and traffic is plain HTTP. Keep it on `127.0.0.1`, or put it behind a reverse proxy with HTTPS and a login.

`--web` does not run schedules. Run `--headless` for that.
