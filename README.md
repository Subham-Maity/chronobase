<div align="center">

<img src="logo/logo.svg" alt="ChronoBase logo" width="96" />

# ChronoBase

**Free, open-source desktop app to back up and restore PostgreSQL, MongoDB, MySQL, MariaDB, SQLite and Redis databases.**

Schedule backups, encrypt them, copy them to S3, and restore with one click.<br/>
Runs on Windows, macOS and Linux. No account, no subscription, no Docker.

[![Release](https://img.shields.io/github/v/release/Subham-Maity/chronobase?label=release&color=6366f1)](https://github.com/Subham-Maity/chronobase/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/Subham-Maity/chronobase/ci.yml?label=build)](https://github.com/Subham-Maity/chronobase/actions)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Platforms](https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-informational)

[**Download**](#download) ·
[**Quick start**](#quick-start) ·
[**Features**](#features) ·
[**User guide**](GUIDE.md) ·
[**FAQ**](#faq) ·
[**Roadmap**](ROADMAP.md)

<img src="assets/screenshots/dashboard.png" alt="ChronoBase dashboard showing database backup status, storage used and the next scheduled backup" width="880" />

</div>

## What is ChronoBase?

ChronoBase is a database backup manager with a simple desktop interface. You add your databases once. After that, you can back them up with a click or on a schedule, see every backup in one list, and restore any of them when something goes wrong.

It uses the official tools you already trust, such as `pg_dump` and `mongodump`, so your backups stay in standard formats. Everything is stored on your own computer unless you choose to copy it to cloud storage.

**Use it to:**

- Back up production databases every night without writing cron scripts
- Take a quick safety copy before a deployment or migration
- Copy a production database to your laptop or a staging server
- Back up a database on a VPS without opening its port to the internet

### Watch the demo

https://github.com/user-attachments/assets/b47a9f76-5efc-4c68-8528-122c70e23e44

## Download

| System | Recommended | Other formats |
|---|---|---|
| **Windows 10 / 11** (x64) | `ChronoBase-windows-x64-setup.exe` | `.msi`, portable `.zip` |
| **macOS** (Apple Silicon) | `ChronoBase-macos-arm64.dmg` | `.app.tar.gz` |
| **macOS** (Intel) | `ChronoBase-macos-x64.dmg` | `.app.tar.gz` |
| **Linux** (x86_64) | `ChronoBase-linux-x86_64.deb` | `.tar.gz` |

**[Get the latest release →](https://github.com/Subham-Maity/chronobase/releases/latest)** Downloads are 5 to 9 MB.

The apps are not code-signed yet, so Windows or macOS may show a warning the first time. [How to open it](docs/INSTALLATION.md#first-launch-warnings).

### Prerequisites

ChronoBase runs your database's own command-line tools, so install the ones for the databases you use:

| Database | Tools needed |
|---|---|
| PostgreSQL | `pg_dump`, `psql` |
| MongoDB | `mongodump`, `mongorestore`, `mongosh` |
| MySQL / MariaDB | `mysqldump` or `mariadb-dump`, `mysql` |
| SQLite | `sqlite3` (recommended) |
| Redis | `redis-cli` |

The **Setup** page in the app shows how to install the PostgreSQL and MongoDB tools. For install commands, see the [installation guide](docs/INSTALLATION.md).

## Quick start

1. **Add a database.** Open **Connections**, click **Add connection**, and paste your connection URL. Click **Test connection** to check it.
2. **Back it up.** Click **Back up** next to the database, or **Back up all** on the dashboard.
3. **Make it automatic.** Open **Schedules**, click **New schedule**, and pick a time such as *Daily 2am*.
4. **Keep it running.** Turn on **Run in background** so schedules continue after you close the window.

To restore, open **Backups** and click **Restore** next to any snapshot. The [user guide](GUIDE.md) covers each page with screenshots.

## Supported databases

| Database | Back up | Restore | Restore selected tables | Pull from a VPS |
|---|:---:|:---:|:---:|:---:|
| **PostgreSQL** | ✅ | ✅ | ✅ ¹ | ✅ |
| **MongoDB** | ✅ | ✅ | ✅ | ✅ |
| **MySQL / MariaDB** | ✅ | ✅ | – | – |
| **SQLite** | ✅ | ✅ | – | – |
| **Redis** | ✅ | Manual ² | – | – |

¹ Only for backups made in **Custom** or **Directory** format. A **Plain SQL** backup is always restored in full, even if you list tables.<br/>
² ChronoBase saves an `.rdb` file, which you place in your Redis server's data folder.

## Features

### Backups

- **One click:** back up a single database, a group, or everything at once.
- **Schedules:** hourly, daily, weekly, monthly, or any cron time. Backups missed while the computer was off run when ChronoBase starts again.
- **Organized history:** backups are sorted by project and date, with a log for each run and a button to open the file.
- **PostgreSQL formats:** Plain SQL, Custom or Directory, with optional roles and cluster settings.

### Restore and copy

- **Safe restore:** before overwriting a database, ChronoBase takes a fresh backup of it and asks you to type its name.
- **Restore anywhere:** send a backup to a different database to test it or build a staging copy.
- **Database to database:** copy one database straight into another of the same type.
- **Restore drills:** load a backup into a test database and see how long recovery takes.

### Live progress <sub>new in v1.1, not released yet</sub>

- **Buttons that tell you what is happening:** each backup, restore, pull, copy or wipe button shows a spinner while it works, then *Done* or *Failed*.
- **Activity panel:** see everything running now, the current step (for example *Dumping · 148 MB*), and the last 20 results.

<div align="center">
<img src="assets/screenshots/activity.png" alt="ChronoBase Activity panel showing a running database backup with live progress and recent results" width="760" />
</div>

### Storage and cleanup

- **Cloud copies:** upload backups to AWS S3, Cloudflare R2, Backblaze B2, MinIO or other S3-compatible storage.
- **Automatic cleanup:** remove old backups by count or age. The newest good backup of each database is always kept.
- **Pin a backup:** pinned backups are never removed by cleanup.

### Security and checks

- **Encryption:** protect backup files with XChaCha20-Poly1305. It is off by default; turn it on in **Setup**.
- **Damage detection:** backups are saved with a SHA-256 checksum, and **Scrub Checksums** finds files that have changed or been corrupted.
- **Size warnings:** if a backup is suddenly much smaller than usual, ChronoBase flags it and pauses cleanup.
- **Emergency freeze:** one button backs up your databases and blocks all deletions, for when you think you have been hacked.
- **Hidden passwords:** connection URLs and keys are masked in the app, so screenshots are safe to share.

### Servers and automation

- **VPS pull:** run a small agent on your server and download encrypted backups without exposing the database port.
- **Alerts:** get a message on Slack, Discord, Telegram or a webhook when a scheduled backup fails.
- **Command line:** run backups, cleanup and health checks from scripts.
- **Monitoring:** a small web page, REST API and Prometheus metrics for servers without a screen.

## Screenshots

| Backup history | Safe restore |
|---|---|
| <img src="assets/screenshots/backups.png" alt="List of PostgreSQL, MongoDB, MySQL, Redis and SQLite backups grouped by project and date" /> | <img src="assets/screenshots/restore.png" alt="Restore dialog that asks for the database name before overwriting it" /> |

<sub>Screenshots show sample data.</sub>

## Command line

The same program works in a terminal:

```bash
chronobase backup --all              # back up every database
chronobase backup --group Production # back up one group
chronobase list                      # show connections, schedules and recent backups
chronobase doctor                    # check tools, disk space and permissions
chronobase --headless                # run schedules without a window
```

See the [command-line reference](docs/CLI.md) for all commands, running at startup, and the web API.

## Good to know

A few current limits to plan around:

- **Encrypted backups open only on the computer that made them.** The key is kept in that computer's key store, so losing the computer means losing access to them. If you need to restore elsewhere, leave encryption off for now and protect the files another way. Portable encrypted backups are the [first item on the roadmap](ROADMAP.md).
- **Cloud upload handles single files.** MongoDB and PostgreSQL *Directory* backups are folders, so they upload only when encryption is on.
- **Backups pulled from a VPS stay on your computer.** They are encrypted during transfer, but not on your disk, and they are not uploaded to S3 or covered by **Scrub Checksums**.

Whatever tool you use, test a restore from time to time. A backup is only proven once it has been restored.

## FAQ

<details>
<summary><strong>Is ChronoBase free?</strong></summary>

Yes. It is open source under the MIT License, with no paid plan and no account.
</details>

<details>
<summary><strong>How do I back up PostgreSQL automatically on Windows, macOS or Linux?</strong></summary>

Add your PostgreSQL connection, open **Schedules**, and create a schedule such as *Daily 2am*. Turn on **Run in background** and **Run on OS startup** so it keeps working after you close the window or restart.
</details>

<details>
<summary><strong>Can I back up a database on a VPS without opening its port?</strong></summary>

Yes, for PostgreSQL and MongoDB. Run the ChronoBase agent on the server and pull backups from your desktop over an encrypted connection. The agent uses its own port, and the database stays private. See the [VPS guide](docs/VPS-PULL.md).
</details>

<details>
<summary><strong>Does it work with MongoDB Atlas, Supabase, Neon or Amazon RDS?</strong></summary>

It works with standard connection URLs, including `mongodb+srv://` for Atlas. For PostgreSQL, use the direct connection rather than a pooled one. ChronoBase warns you if the URL looks like a connection pooler.
</details>

<details>
<summary><strong>Where are my backups stored?</strong></summary>

In a `backups` folder on your computer, sorted by group and date. Click the folder icon next to any backup to open it. See [where data is stored](docs/INSTALLATION.md#where-data-is-stored).
</details>

<details>
<summary><strong>Does ChronoBase send my data anywhere?</strong></summary>

There is no telemetry. It connects to the databases, storage and alert services you set up, and to GitHub for new releases.
</details>

## Documentation

| Guide | What it covers |
|---|---|
| [User guide](GUIDE.md) | Every page in the app, step by step with screenshots |
| [Installation](docs/INSTALLATION.md) | Database tools, first launch, data location, troubleshooting |
| [Command line](docs/CLI.md) | All commands, running at startup, web API and metrics |
| [VPS pull](docs/VPS-PULL.md) | Server setup and how the connection is secured |
| [Architecture](docs/ARCHITECTURE.md) | Code structure, building from source, performance |
| [Security policy](SECURITY.md) | Reporting a vulnerability |
| [Changelog](CHANGELOG.md) | What changed in each release |

## Contributing

Bug reports, ideas and pull requests are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md), or [open an issue](https://github.com/Subham-Maity/chronobase/issues). If ChronoBase helps you, a star helps other people find it.

ChronoBase is written in Rust with [Slint](https://slint.dev). To build it yourself, see [building from source](docs/ARCHITECTURE.md#building-from-source).

## License

[MIT](LICENSE) © [Subham Maity](https://github.com/Subham-Maity) · [Instagram](https://www.instagram.com/subham_xam/)

Built with Slint under its [royalty-free license](https://slint.dev). Uses the Geist fonts under the [SIL Open Font License](crates/app/ui/fonts/OFL.txt). The original Node.js version is [ChronoBase v1](https://github.com/Subham-Maity/chronobase/tree/d695de05d8e5966a39b9e0b37e612e182ab9eb48).
