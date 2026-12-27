# Architecture and development

[← Back to README](../README.md)

ChronoBase is a Rust workspace with two crates. It uses [Slint](https://slint.dev) for the interface and Tokio for background work, with no web view and no Node.js.

| Crate | Purpose |
|---|---|
| [`crates/core`](../crates/core/Cargo.toml) | All backup logic, with no interface code: connections, backup and restore, encryption, schedules, cleanup, VPS pull, storage and progress tracking |
| [`crates/app`](../crates/app/Cargo.toml) | The `chronobase` program: desktop interface, command line, background scheduler and VPS agent |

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

### Live progress

Long-running work reports its current step to one shared `OperationHub` in the core crate. The interface listens to it and updates the matching button and the Activity panel. Each operation has a key, such as `backup:group:Production`, which links it to its button.

## How backups are made

**PostgreSQL**

- Backs up with `pg_dump` and restores with `psql` or `pg_restore`.
- The password goes through the `PGPASSWORD` environment variable, not the command line.
- Plain SQL restores run in a single transaction and stop at the first error.
- Custom and Directory backups are checked with `pg_restore --list`.

**MongoDB**

- Backs up with `mongodump` and restores with `mongorestore`.
- The connection URL goes in a temporary private config file that is deleted afterwards. Old tool versions that do not support `--config` receive the URL on the command line instead.
- Restoring to the same database uses `--drop`, so collections match the backup.

**All databases**

- Files are written under a temporary name and renamed only when complete.
- Each backup is saved with a `.manifest.json` containing its SHA-256 checksum.
- When history passes 500 entries, failed entries are removed first. Successful backups are never dropped silently.

The encrypted file format is described in [SPEC.md](../SPEC.md).

## Building from source

- **All platforms:** Rust toolchain (`1.95+`, workspace tested on `1.98.0`).
- **Linux (Debian / Ubuntu) build & runtime libraries:**
  ```bash
  sudo apt-get update && sudo apt-get install -y --no-install-recommends \
    libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-dev \
    libx11-dev libxcb1-dev libwayland-dev libgl1-mesa-dev
  ```

### Build and test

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

## Performance

Measured on Windows 11 x64 with version 0.1.0. Newer versions may differ.

| Renderer | Program size | Time to window | Idle memory |
|---|---|---|---|
| Default (GPU) | 10.75 MB | 139 ms | 145 MB, including the graphics driver |
| Software (CPU) | 10.71 MB | 438 ms | 42 MB |

## Repository layout

```text
.
├── assets/                     README screenshots, guide images & icons
├── docs/                       installation, CLI, VPS and architecture docs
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

## Releases

- [`ci.yml`](../.github/workflows/ci.yml) checks formatting, lints and tests on Windows, Linux and macOS.
- [`release.yml`](../.github/workflows/release.yml) runs when a `v*` tag is pushed. It builds every installer, creates `SHA256SUMS.txt`, and publishes the release with notes from [CHANGELOG.md](../CHANGELOG.md).
