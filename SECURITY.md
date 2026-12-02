# Security Policy & Threat Model

## Supported Versions

| Version | Supported |
|---|---|
| `1.0.x` | Yes |
| `< 1.0` | Upgrade to latest release |

## Reporting a Vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.
Instead, report security issues privately via GitHub Security Advisories on [`Subham-Maity/chronobase`](https://github.com/Subham-Maity/chronobase/security/advisories/new) or contact the maintainer directly. We aim to acknowledge reports within 48 hours.

## Security Architecture & Threat Model

1. **Zero Cloud & Zero Telemetry:** All database URLs, encryption keys, schedules, and backup artifacts remain on infrastructure you control.
2. **Credential Isolation:**
   - PostgreSQL credentials are passed via `PGPASSWORD` environment variable (never CLI `argv`).
   - MySQL credentials are passed via `MYSQL_PWD` environment variable (never CLI `argv`).
   - MongoDB credentials use `0600` temporary YAML config files (`TempSecretFile`) deleted on drop.
   - All UI tables, forms, logs, and exported configs redact/mask URLs, endpoints, and keys.
3. **Encryption at Rest (`CBENC1`):**
   - Chunked `XChaCha20-Poly1305` authenticated encryption with per-file random 256-bit DEKs wrapped by a 256-bit Master KEK.
   - Master KEKs are stored in the OS Keyring (Windows Credential Manager, macOS Keychain, Linux `secret-tool`) with a `0600` `LocalSealedVault` fallback and optional 2-of-2 split recovery keys.
4. **VPS Pull Bridge Security:**
   - Mutual HMAC-SHA256 handshake (`CBV1`) with 5-attempt rate-limiter lockout and replay protection.
   - `ChaCha20-Poly1305` encrypted transport, SHA-256 end-to-end verification, and `allowed_urls` pinning on `chronobase --agent`.
5. **Filesystem & Restore Safety:**
   - Path-containment checks (`canonicalize` + prefix check under `backups/`) before any reveal or delete.
   - Typed database-name confirmation + automatic pre-restore safety snapshot before `SameDatabase` overwrites.
   - Tamper-evident SHA-256 hash-chained `logs/audit.jsonl` (`chronobase audit-verify`).

