# Installing ChronoBase

[← Back to README](../README.md)

Download an installer from the [latest release](https://github.com/Subham-Maity/chronobase/releases/latest). Every release includes `SHA256SUMS.txt` so you can check your download.

| System | Files | Notes |
|---|---|---|
| **Windows 10 / 11** (x64) | `-setup.exe`, `.msi`, portable `.zip` | Adds Start Menu and Desktop shortcuts (`.exe` and `.msi`) |
| **macOS** (Apple Silicon) | `-macos-arm64.dmg`, `.app.tar.gz` | Tested in CI |
| **macOS** (Intel) | `-macos-x64.dmg`, `.app.tar.gz` | Built in CI, not tested on Intel hardware |
| **Linux** (x86_64) | `.deb`, `.tar.gz` | Works on X11 and Wayland |

## First-launch warnings

The apps are not code-signed yet, so your system may block them the first time.

- **Windows SmartScreen:** click **More info**, then **Run anyway**.
- **macOS Gatekeeper:** right-click the app and choose **Open**, or use **System Settings → Privacy & Security → Open Anyway**. You can also run `xattr -cr /Applications/ChronoBase.app`.

## Database tools

ChronoBase runs each database's official command-line tools. They are not included in the download. It looks in your `PATH` and in the usual install folders. Open **Setup** in the app and click **Re-check** to see whether the PostgreSQL and MongoDB tools were found.

### PostgreSQL

Needs `pg_dump` and `psql`. Custom and Directory backups also use `pg_restore`, which comes with them.

- **Windows:** install the Command Line Tools from [postgresql.org](https://www.postgresql.org/download/windows).
- **macOS:** `brew install libpq && brew link --force libpq`
- **Ubuntu / Debian:** `sudo apt update && sudo apt install -y postgresql-client`

Use a `pg_dump` version equal to or newer than your server.

### MongoDB

Needs `mongodump` and `mongorestore`. **Test connection** and **Wipe** also need `mongosh`.

- **Windows:** install the [Database Tools MSI](https://www.mongodb.com/try/download/database-tools).
- **macOS:** `brew tap mongodb/brew && brew install mongodb-database-tools`
- **Linux:** install the official [Database Tools](https://www.mongodb.com/try/download/database-tools) package for your distribution.

### MySQL, SQLite and Redis

- **MySQL / MariaDB:** `mysqldump` or `mariadb-dump` to back up, and `mysql` or `mariadb` to restore.
- **SQLite:** `sqlite3`. Without it, ChronoBase copies the database file directly, which is less safe while the database is in use.
- **Redis / Valkey:** `redis-cli` or `valkey-cli`.

## Connection URLs

| Database | Example |
|---|---|
| PostgreSQL | `postgresql://user:password@host:5432/database` |
| MongoDB | `mongodb://user:password@host:27017/database` |
| MongoDB Atlas | `mongodb+srv://user:password@cluster0.example.mongodb.net/database` |
| MySQL / MariaDB | `mysql://user:password@host:3306/database` |
| SQLite | `sqlite:///path/to/app.db` |
| Redis | `redis://user:password@host:6379` |

For PostgreSQL, use the direct connection rather than a pooled one (often port `6432` or `6543`), because `pg_dump` is unreliable through a transaction pooler.

## Where data is stored

ChronoBase picks its data folder in this order:

1. **Your choice:** `--data-dir <path>` or the `CHRONOBASE_HOME` environment variable.
2. **Portable mode:** the folder next to the program, or the current folder, if it already contains `chronobase-data.json`.
3. **Default user folder:**
   - Windows: `%APPDATA%\chronobase\ChronoBase\data`
   - macOS: `~/Library/Application Support/com.chronobase.ChronoBase`
   - Linux: `~/.local/share/chronobase`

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

## Troubleshooting

- **A tool is reported as missing:** install it, then click **Re-check** on the **Setup** page. If it is in an unusual folder, add that folder to your `PATH`.
- **A backup failed:** click **Why it failed** or the log button next to it on the **Backups** page.
- **Blank window or graphics errors on Linux:** [build with the software renderer](ARCHITECTURE.md#building-from-source), which does not need a GPU.
- **Anything else:** run `chronobase doctor` and include its output when you [open an issue](https://github.com/Subham-Maity/chronobase/issues).
