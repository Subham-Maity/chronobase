# ChronoBase Operational Runbooks

## 1. Recommended 3-2-1 Backup Setup

1. **Local Copy (Copy 1):** Add your databases in **Connections** (use PostgreSQL `Custom (-Fc)` or `Directory (-Fd)` for fast parallel restores and `--list` verification).
2. **Encryption & Verification:** Enable **Encryption at rest** in **Setup**, store your one-time **Recovery Key** in a password manager (or split it via `split_recovery_key_2of2`), and keep **Minimum free disk space** at `>= 256 MB`.
3. **Offsite Copy (Copy 2 & 3):** Enable **Offsite S3 Upload** in **Setup** (AWS S3, Cloudflare R2, Backblaze B2, or MinIO) and enable **Object Lock** on your bucket so compromised keys cannot delete backups.
4. **Alerts & Heartbeat:** Configure Slack/Discord/Telegram/Webhook failure alerts and a dead-man's switch heartbeat URL (`hc-ping.com` or Cronitor).
5. **Monthly Drill:** Run `chronobase drill <backup_id> <scratch_db_url>` and `chronobase scrub` to verify end-to-end recoverability and zero bit-rot.

## 2. Incident Playbook: "I Got Hacked" (Forensic Freeze)

1. Immediately click **Danger Zone → Activate Freeze** (or run `chronobase freeze`).
   - Locks all automatic retention and manual/danger deletions (`forensic_freeze = true`).
   - Takes an immediate snapshot of every configured database and pins them as forensic evidence.
2. Run `chronobase audit-verify --json` to confirm the audit log chain is intact.
3. Run `chronobase scrub` to verify SHA-256 integrity of all stored snapshots.
4. Export a compliance snapshot for incident responders: `chronobase compliance --format json > incident-compliance.json`.

## 3. Offline Disaster Recovery

1. Install ChronoBase (or use an existing binary) on a clean machine.
2. Restore `<data_dir>/backups/` from your S3 bucket or offline drive.
3. Decrypt any `.cbenc` archive standalone using your Recovery Key:
   ```bash
   chronobase decrypt ./backups/Prod/2026-12-03/app_20261203_020001.dump.cbenc ./app.dump --recovery-key CBREC-...
   ```
4. Restore to a fresh PostgreSQL instance:
   ```bash
   pg_restore --clean --if-exists --no-owner -d postgresql://user:pass@localhost:5432/app ./app.dump
   ```

