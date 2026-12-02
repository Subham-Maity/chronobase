# ChronoBase Open Format Specification (`CBENC1`, Manifests & Audit Chain)

This document specifies ChronoBase's on-disk formats so backups can be verified and decrypted independently even without the ChronoBase GUI.

## 1. Encrypted Archive Format (`CBENC1`)

Every `.cbenc` file uses the following binary layout (big-endian integers):

1. **Magic Header (6 bytes):** ASCII `CBENC1` (`0x43 0x42 0x45 0x4E 0x43 0x31`).
2. **Header Length (4 bytes, `u32` BE):** Byte length `L` of the JSON header.
3. **JSON Header (`L` bytes, UTF-8):**
   - `version`: `1`
   - `compressed`: `bool` (`true` = gzip stream before encryption)
   - `is_archive`: `bool` (`true` = directory tar/pack, `false` = single file)
   - `chunk_size`: `u32` (default `1048576` = 1 MiB)
   - `orig_sha256`: lowercase hex SHA-256 of the unencrypted plaintext/tar stream
   - `wrapped_dek`: `{ wrap_nonce_b64, ciphertext_b64 }` (`XChaCha20-Poly1305` under the 256-bit Master KEK)
4. **Encrypted Chunks (repeated until EOF):**
   - `chunk_len` (`u32` BE): byte length of `[24-byte XNonce || ciphertext + 16-byte Poly1305 tag]`
   - Payload (`chunk_len` bytes): authenticated with `XChaCha20-Poly1305` using the unwrapped 256-bit DEK.

To decrypt standalone via CLI:
```bash
chronobase decrypt <backup.cbenc> <output_path> --recovery-key CBREC-...
```

## 2. Integrity Manifest Sidecar (`<artifact>.manifest.json`)

Written atomically alongside every backup:
- `version`: `1`
- `db_type`: `"postgres" | "mongodb" | "mysql" | "sqlite" | "redis"`
- `format`: `"plain_sql" | "custom" | "directory" | "bson" | "mysql_sql" | "sqlite" | "redis_rdb"`
- `sha256`: lowercase hex SHA-256 of the stored artifact (or sorted relative-path + file stream for directories)
- `size_bytes`: `u64`
- `encrypted`: `bool`
- `compressed`: `bool`
- `verified`: `bool`

## 3. Tamper-Evident Audit Log (`logs/audit.jsonl`)

Each line is a JSON object:
`{ "timestamp": "...", "event": "...", "detail": "...", "prev_hash": "<64-hex>", "hash": "<64-hex>" }`
where `hash = SHA-256(prev_hash + "|" + timestamp + "|" + event + "|" + detail)`.
Genesis `prev_hash` is 64 ASCII `'0'` characters. Verify with `chronobase audit-verify`.

