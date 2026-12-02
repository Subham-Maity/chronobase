//! Envelope encryption (`KEK -> DEK -> XChaCha20-Poly1305`), streaming gzip compression,
//! and printable recovery keys (`CBRK-...`).

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::bridge::crypto::hex_encode;
use crate::bridge::protocol::validate_safe_rel_path;
use crate::platform;
use crate::security::error::SecurityError;

/// Magic header for ChronoBase encrypted backup archives (`CBENC1`).
pub const CBENC_MAGIC: &[u8; 6] = b"CBENC1";
const CHUNK_SIZE: usize = 256 * 1024;
const RECOVERY_PREFIX: &str = "CBRK-";

/// 256-bit master Key Encryption Key (KEK), zeroized on drop via explicit overwrite.
#[derive(Clone)]
pub struct MasterKey(pub [u8; 32]);

impl Drop for MasterKey {
    fn drop(&mut self) {
        self.0.fill(0);
    }
}

/// 256-bit printable recovery key used to wrap/recover the Master KEK.
#[derive(Clone)]
pub struct RecoveryKey(pub [u8; 32]);

impl Drop for RecoveryKey {
    fn drop(&mut self) {
        self.0.fill(0);
    }
}

/// Wrapped Data Encryption Key (DEK) stored inside a `CBENC1` archive header.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WrappedDek {
    /// 192-bit XChaCha20-Poly1305 nonce used to wrap the DEK.
    pub wrap_nonce_b64: String,
    /// AEAD ciphertext of the 32-byte DEK.
    pub ciphertext_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ArchiveHeader {
    wrapped_dek: WrappedDek,
    base_nonce_b64: String,
    compressed: bool,
    is_directory: bool,
    orig_sha256: String,
    orig_size: u64,
}

/// Generates a fresh 256-bit Master KEK via OS CSPRNG.
pub fn generate_master_key() -> Result<MasterKey, SecurityError> {
    let mut raw = [0u8; 32];
    getrandom::fill(&mut raw).map_err(|e| SecurityError::Crypto(format!("CSPRNG failed: {e}")))?;
    Ok(MasterKey(raw))
}

/// Generates a printable recovery key string (`CBRK-XXXX-...`) from a 256-bit random key.
pub fn format_recovery_key(key: &RecoveryKey) -> String {
    let hex = hex_encode(&key.0).to_ascii_uppercase();
    let groups: Vec<&str> = hex
        .as_bytes()
        .chunks(8)
        .filter_map(|c| std::str::from_utf8(c).ok())
        .collect();
    format!("{RECOVERY_PREFIX}{}", groups.join("-"))
}

/// Parses a printable `CBRK-...` recovery key back into [`RecoveryKey`].
pub fn parse_recovery_key(raw: &str) -> Result<RecoveryKey, SecurityError> {
    let stripped = raw
        .trim()
        .strip_prefix(RECOVERY_PREFIX)
        .or_else(|| raw.trim().strip_prefix("cbrk-"))
        .unwrap_or(raw.trim());
    let clean: String = stripped.chars().filter(|c| *c != '-').collect();
    if clean.len() != 64 || !clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(SecurityError::InvalidRecoveryKey);
    }
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        let byte_str = &clean[i * 2..i * 2 + 2];
        *slot = u8::from_str_radix(byte_str, 16).map_err(|_| SecurityError::InvalidRecoveryKey)?;
    }
    Ok(RecoveryKey(out))
}

/// Wraps `master_key` using `recovery_key` with `XChaCha20-Poly1305`.
pub fn wrap_master_key_with_recovery(
    master_key: &MasterKey,
    recovery_key: &RecoveryKey,
) -> Result<WrappedDek, SecurityError> {
    wrap_key_32(&master_key.0, &recovery_key.0)
}

/// Unwraps `master_key` using `recovery_key`.
pub fn unwrap_master_key_with_recovery(
    wrapped: &WrappedDek,
    recovery_key: &RecoveryKey,
) -> Result<MasterKey, SecurityError> {
    let raw = unwrap_key_32(wrapped, &recovery_key.0)?;
    Ok(MasterKey(raw))
}

/// Rotates a Master KEK by unwrapping with an old recovery key and re-wrapping with a new KEK.
pub fn rewrap_master_key_with_recovery(
    wrapped: &WrappedDek,
    old_recovery: &RecoveryKey,
    new_recovery: &RecoveryKey,
) -> Result<WrappedDek, SecurityError> {
    let mk = unwrap_master_key_with_recovery(wrapped, old_recovery)?;
    wrap_master_key_with_recovery(&mk, new_recovery)
}

fn wrap_key_32(target: &[u8; 32], kek: &[u8; 32]) -> Result<WrappedDek, SecurityError> {
    let mut nonce = [0u8; 24];
    getrandom::fill(&mut nonce)
        .map_err(|e| SecurityError::Crypto(format!("CSPRNG failed: {e}")))?;
    let cipher = XChaCha20Poly1305::new(kek.into());
    let ct = cipher
        .encrypt((&nonce).into(), target.as_slice())
        .map_err(|e| SecurityError::Crypto(format!("Key wrap failed: {e}")))?;
    Ok(WrappedDek {
        wrap_nonce_b64: B64.encode(nonce),
        ciphertext_b64: B64.encode(ct),
    })
}

fn unwrap_key_32(wrapped: &WrappedDek, kek: &[u8; 32]) -> Result<[u8; 32], SecurityError> {
    let nonce_bytes = B64
        .decode(&wrapped.wrap_nonce_b64)
        .map_err(|_| SecurityError::CorruptArchive("Invalid wrap nonce".into()))?;
    if nonce_bytes.len() != 24 {
        return Err(SecurityError::CorruptArchive(
            "Invalid wrap nonce length".into(),
        ));
    }
    let xnonce = XNonce::try_from(nonce_bytes.as_slice())
        .map_err(|_| SecurityError::CorruptArchive("Invalid wrap nonce length".into()))?;
    let ct = B64
        .decode(&wrapped.ciphertext_b64)
        .map_err(|_| SecurityError::CorruptArchive("Invalid wrapped DEK".into()))?;
    let cipher = XChaCha20Poly1305::new(kek.into());
    let pt = cipher.decrypt(&xnonce, ct.as_slice()).map_err(|_| {
        SecurityError::Crypto("Failed to unwrap key (wrong KEK or tampered)".into())
    })?;
    if pt.len() != 32 {
        return Err(SecurityError::CorruptArchive(
            "Unwrapped key has wrong length".into(),
        ));
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&pt);
    Ok(out)
}

fn chunk_xnonce(base_nonce: &[u8; 16], seq: u64) -> [u8; 24] {
    let mut out = [0u8; 24];
    out[..16].copy_from_slice(base_nonce);
    out[16..24].copy_from_slice(&seq.to_be_bytes());
    out
}

/// Encrypts a file into `dest_path` using streaming gzip (optional) + `XChaCha20-Poly1305`
/// with a fresh per-backup DEK wrapped by `master_kek`. Returns `(orig_sha256, orig_size)`.
pub fn encrypt_file_to_cbenc(
    src_path: &Path,
    dest_path: &Path,
    master_kek: &MasterKey,
    compress: bool,
) -> Result<(String, u64), SecurityError> {
    encrypt_stream_internal(src_path, dest_path, master_kek, compress, false)
}

/// Packs a directory (e.g. MongoDB BSON folder) into a single encrypted `CBENC1` archive.
pub fn pack_dir_to_cbenc(
    src_dir: &Path,
    dest_path: &Path,
    master_kek: &MasterKey,
    compress: bool,
) -> Result<(String, u64), SecurityError> {
    let tmp_bundle = dest_path.with_extension("bundle.tmp");
    let mut entries = Vec::new();
    collect_files_sorted(src_dir, src_dir, &mut entries)?;
    {
        let f = platform::create_private_file(&tmp_bundle)?;
        let mut w = BufWriter::new(f);
        let count = entries.len() as u32;
        w.write_all(&count.to_be_bytes())?;
        for (rel, full) in entries {
            let rel_bytes = rel.as_bytes();
            let rel_len = rel_bytes.len() as u32;
            let file_len = fs::metadata(&full)?.len();
            w.write_all(&rel_len.to_be_bytes())?;
            w.write_all(rel_bytes)?;
            w.write_all(&file_len.to_be_bytes())?;
            let mut src = File::open(&full)?;
            std::io::copy(&mut src, &mut w)?;
        }
        w.flush()?;
    }
    let res = encrypt_stream_internal(&tmp_bundle, dest_path, master_kek, compress, true);
    let _ = fs::remove_file(&tmp_bundle);
    res
}

fn collect_files_sorted(
    root: &Path,
    dir: &Path,
    out: &mut Vec<(String, std::path::PathBuf)>,
) -> Result<(), SecurityError> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let p = entry.path();
        if p.is_dir() {
            collect_files_sorted(root, &p, out)?;
        } else {
            let rel = p
                .strip_prefix(root)
                .map_err(|_| SecurityError::CorruptArchive("Invalid relative path".into()))?
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, p));
        }
    }
    Ok(())
}

fn encrypt_stream_internal(
    src_path: &Path,
    dest_path: &Path,
    master_kek: &MasterKey,
    compress: bool,
    is_directory: bool,
) -> Result<(String, u64), SecurityError> {
    // 1. Compute original SHA-256 + optionally gzip-compress into a temp staging file
    // so the CBENC1 header contains exact orig_sha256 & orig_size up front.
    let mut dek = [0u8; 32];
    getrandom::fill(&mut dek).map_err(|e| SecurityError::Crypto(format!("CSPRNG failed: {e}")))?;
    let mut base_nonce = [0u8; 16];
    getrandom::fill(&mut base_nonce)
        .map_err(|e| SecurityError::Crypto(format!("CSPRNG failed: {e}")))?;

    let staged_payload = dest_path.with_extension("payload.tmp");
    let mut orig_hasher = Sha256::new();
    let mut orig_size: u64 = 0;

    {
        let mut src = BufReader::new(File::open(src_path)?);
        let out_f = platform::create_private_file(&staged_payload)?;
        let mut buf = [0u8; 64 * 1024];

        if compress {
            let mut gz = GzEncoder::new(BufWriter::new(out_f), Compression::fast());
            loop {
                let n = src.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                orig_hasher.update(&buf[..n]);
                orig_size = orig_size.saturating_add(n as u64);
                gz.write_all(&buf[..n])?;
            }
            let inner = gz.finish()?;
            drop(inner);
        } else {
            let mut w = BufWriter::new(out_f);
            loop {
                let n = src.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                orig_hasher.update(&buf[..n]);
                orig_size = orig_size.saturating_add(n as u64);
                w.write_all(&buf[..n])?;
            }
            w.flush()?;
        }
    }

    let orig_sha256 = hex_encode(&orig_hasher.finalize());
    let wrapped_dek = wrap_key_32(&dek, &master_kek.0)?;
    let header = ArchiveHeader {
        wrapped_dek,
        base_nonce_b64: B64.encode(base_nonce),
        compressed: compress,
        is_directory,
        orig_sha256: orig_sha256.clone(),
        orig_size,
    };
    let header_bytes =
        serde_json::to_vec(&header).map_err(|e| SecurityError::Crypto(e.to_string()))?;
    if header_bytes.len() > u16::MAX as usize {
        let _ = fs::remove_file(&staged_payload);
        return Err(SecurityError::Crypto("Archive header too large".into()));
    }

    let cipher = XChaCha20Poly1305::new(&dek.into());
    dek.fill(0);

    let part_dest = dest_path.with_extension("cbenc.part");
    {
        let mut out = BufWriter::new(platform::create_private_file(&part_dest)?);
        out.write_all(CBENC_MAGIC)?;
        out.write_all(&(header_bytes.len() as u16).to_be_bytes())?;
        out.write_all(&header_bytes)?;

        let mut payload_in = BufReader::new(File::open(&staged_payload)?);
        let mut chunk_buf = vec![0u8; CHUNK_SIZE];
        let mut seq: u64 = 0;
        loop {
            let n = payload_in.read(&mut chunk_buf)?;
            if n == 0 {
                break;
            }
            let nonce = chunk_xnonce(&base_nonce, seq);
            seq = seq
                .checked_add(1)
                .ok_or_else(|| SecurityError::Crypto("Chunk sequence overflow".into()))?;
            let ct = cipher
                .encrypt((&nonce).into(), &chunk_buf[..n])
                .map_err(|e| SecurityError::Crypto(format!("Chunk encryption failed: {e}")))?;
            out.write_all(&(ct.len() as u32).to_be_bytes())?;
            out.write_all(&ct)?;
        }
        // Final 0-length frame signals clean EOF (prevents truncation attacks).
        out.write_all(&0u32.to_be_bytes())?;
        out.flush()?;
        out.get_ref().sync_all()?;
    }

    let _ = fs::remove_file(&staged_payload);
    fs::rename(&part_dest, dest_path)?;
    Ok((orig_sha256, orig_size))
}

/// Decrypts a `CBENC1` file archive into `dest_path`, verifying Poly1305 tags and original SHA-256.
pub fn decrypt_cbenc_to_file(
    src_path: &Path,
    dest_path: &Path,
    master_kek: &MasterKey,
) -> Result<(), SecurityError> {
    let header = decrypt_stream_internal(src_path, dest_path, master_kek)?;
    if header.is_directory {
        let _ = fs::remove_file(dest_path);
        return Err(SecurityError::CorruptArchive(
            "Expected file archive, got directory bundle".into(),
        ));
    }
    Ok(())
}

/// Decrypts and unpacks a `CBENC1` directory bundle into `dest_dir`.
pub fn unpack_cbenc_to_dir(
    src_path: &Path,
    dest_dir: &Path,
    master_kek: &MasterKey,
) -> Result<(), SecurityError> {
    let tmp_bundle = dest_dir.with_extension("unbundle.tmp");
    let header = decrypt_stream_internal(src_path, &tmp_bundle, master_kek)?;
    if !header.is_directory {
        let _ = fs::remove_file(&tmp_bundle);
        return Err(SecurityError::CorruptArchive(
            "Expected directory bundle, got single-file archive".into(),
        ));
    }

    fs::create_dir_all(dest_dir)?;
    let res = (|| -> Result<(), SecurityError> {
        let mut r = BufReader::new(File::open(&tmp_bundle)?);
        let mut u32_buf = [0u8; 4];
        r.read_exact(&mut u32_buf)?;
        let count = u32::from_be_bytes(u32_buf);
        for _ in 0..count {
            r.read_exact(&mut u32_buf)?;
            let rel_len = u32::from_be_bytes(u32_buf) as usize;
            if rel_len == 0 || rel_len > 4096 {
                return Err(SecurityError::CorruptArchive(
                    "Invalid entry path length".into(),
                ));
            }
            let mut rel_bytes = vec![0u8; rel_len];
            r.read_exact(&mut rel_bytes)?;
            let rel_str = String::from_utf8(rel_bytes)
                .map_err(|_| SecurityError::CorruptArchive("Non-UTF8 entry path".into()))?;
            let safe_rel = validate_safe_rel_path(&rel_str)
                .map_err(|e| SecurityError::CorruptArchive(e.to_string()))?;

            let mut u64_buf = [0u8; 8];
            r.read_exact(&mut u64_buf)?;
            let file_len = u64::from_be_bytes(u64_buf);

            let out_file = dest_dir.join(safe_rel);
            if let Some(parent) = out_file.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut dst = BufWriter::new(File::create(&out_file)?);
            let mut limited = (&mut r).take(file_len);
            let copied = std::io::copy(&mut limited, &mut dst)?;
            if copied != file_len {
                return Err(SecurityError::CorruptArchive(
                    "Truncated bundle entry".into(),
                ));
            }
            dst.flush()?;
        }
        Ok(())
    })();

    let _ = fs::remove_file(&tmp_bundle);
    res
}

fn decrypt_stream_internal(
    src_path: &Path,
    dest_path: &Path,
    master_kek: &MasterKey,
) -> Result<ArchiveHeader, SecurityError> {
    let mut r = BufReader::new(File::open(src_path)?);
    let mut magic = [0u8; 6];
    r.read_exact(&mut magic)?;
    if &magic != CBENC_MAGIC {
        return Err(SecurityError::CorruptArchive("Invalid CBENC1 magic".into()));
    }

    let mut hdr_len_buf = [0u8; 2];
    r.read_exact(&mut hdr_len_buf)?;
    let hdr_len = u16::from_be_bytes(hdr_len_buf) as usize;
    let mut hdr_bytes = vec![0u8; hdr_len];
    r.read_exact(&mut hdr_bytes)?;
    let header: ArchiveHeader = serde_json::from_slice(&hdr_bytes)
        .map_err(|e| SecurityError::CorruptArchive(e.to_string()))?;

    let mut dek = unwrap_key_32(&header.wrapped_dek, &master_kek.0)?;
    let base_nonce_vec = B64
        .decode(&header.base_nonce_b64)
        .map_err(|_| SecurityError::CorruptArchive("Invalid base nonce".into()))?;
    if base_nonce_vec.len() != 16 {
        dek.fill(0);
        return Err(SecurityError::CorruptArchive(
            "Invalid base nonce length".into(),
        ));
    }
    let mut base_nonce = [0u8; 16];
    base_nonce.copy_from_slice(&base_nonce_vec);

    let cipher = XChaCha20Poly1305::new(&dek.into());
    dek.fill(0);

    let staged_payload = dest_path.with_extension("dec.tmp");
    {
        let mut w = BufWriter::new(platform::create_private_file(&staged_payload)?);
        let mut len_buf = [0u8; 4];
        let mut seq: u64 = 0;
        let mut saw_eof = false;
        while r.read_exact(&mut len_buf).is_ok() {
            let ct_len = u32::from_be_bytes(len_buf) as usize;
            if ct_len == 0 {
                saw_eof = true;
                break;
            }
            if ct_len > CHUNK_SIZE + 1024 {
                let _ = fs::remove_file(&staged_payload);
                return Err(SecurityError::CorruptArchive(
                    "Encrypted chunk too large".into(),
                ));
            }
            let mut ct = vec![0u8; ct_len];
            r.read_exact(&mut ct)?;
            let nonce = chunk_xnonce(&base_nonce, seq);
            seq = seq
                .checked_add(1)
                .ok_or_else(|| SecurityError::Crypto("Chunk sequence overflow".into()))?;
            let pt = cipher
                .decrypt((&nonce).into(), ct.as_slice())
                .map_err(|_| SecurityError::Crypto("Archive chunk authentication failed".into()))?;
            w.write_all(&pt)?;
        }
        if !saw_eof {
            let _ = fs::remove_file(&staged_payload);
            return Err(SecurityError::CorruptArchive(
                "Truncated encrypted stream (missing EOF)".into(),
            ));
        }
        w.flush()?;
    }

    let mut out_hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    {
        let mut out_f = BufWriter::new(File::create(dest_path)?);
        if header.compressed {
            let mut gz = GzDecoder::new(BufReader::new(File::open(&staged_payload)?));
            loop {
                let n = gz.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                out_hasher.update(&buf[..n]);
                out_f.write_all(&buf[..n])?;
            }
        } else {
            let mut raw = BufReader::new(File::open(&staged_payload)?);
            loop {
                let n = raw.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                out_hasher.update(&buf[..n]);
                out_f.write_all(&buf[..n])?;
            }
        }
        out_f.flush()?;
    }
    let _ = fs::remove_file(&staged_payload);

    let actual_sha = hex_encode(&out_hasher.finalize());
    if actual_sha != header.orig_sha256 {
        let _ = fs::remove_file(dest_path);
        return Err(SecurityError::CorruptArchive(
            "Decrypted payload SHA-256 mismatch".into(),
        ));
    }

    Ok(header)
}

/// Splits a 32-byte recovery key into two XOR shares `(share_a, share_b)` so no single person
/// holds the full recovery key (P4-15).
pub fn split_recovery_key_2of2(
    key: &RecoveryKey,
) -> Result<(RecoveryKey, RecoveryKey), SecurityError> {
    let mut share_a = [0u8; 32];
    getrandom::fill(&mut share_a)
        .map_err(|e| SecurityError::Crypto(format!("OS RNG failed: {e}")))?;
    let mut share_b = [0u8; 32];
    for (i, b) in share_b.iter_mut().enumerate() {
        *b = key.0[i] ^ share_a[i];
    }
    Ok((RecoveryKey(share_a), RecoveryKey(share_b)))
}

/// Reconstructs a 32-byte recovery key from its two XOR shares.
pub fn combine_recovery_key_2of2(share_a: &RecoveryKey, share_b: &RecoveryKey) -> RecoveryKey {
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = share_a.0[i] ^ share_b.0[i];
    }
    RecoveryKey(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("chronobase_sec_{label}_{nanos}"));
        fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn envelope_encrypt_compress_and_decrypt_round_trip() {
        let dir = temp_dir("enc");
        let src = dir.join("dump.sql");
        let enc = dir.join("dump.sql.cbenc");
        let dec = dir.join("restored.sql");
        let payload = "-- SQL dump\n".repeat(500);
        fs::write(&src, &payload).expect("write");

        let kek = generate_master_key().expect("kek");
        let (_sha, size) = encrypt_file_to_cbenc(&src, &enc, &kek, true).expect("encrypt");
        assert_eq!(size, payload.len() as u64);
        assert!(enc.exists());

        decrypt_cbenc_to_file(&enc, &dec, &kek).expect("decrypt");
        assert_eq!(fs::read_to_string(&dec).expect("read"), payload);

        // Wrong KEK must fail authentication
        let wrong_kek = generate_master_key().expect("wrong kek");
        assert!(decrypt_cbenc_to_file(&enc, &dir.join("bad.sql"), &wrong_kek).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn recovery_key_format_parse_and_wrap_round_trip() {
        let kek = generate_master_key().expect("kek");
        let rec_raw = generate_master_key().expect("rec");
        let rec = RecoveryKey(rec_raw.0);
        let formatted = format_recovery_key(&rec);
        assert!(formatted.starts_with(RECOVERY_PREFIX));
        let parsed = parse_recovery_key(&formatted).expect("parse");
        let wrapped = wrap_master_key_with_recovery(&kek, &parsed).expect("wrap");
        let unwrapped = unwrap_master_key_with_recovery(&wrapped, &parsed).expect("unwrap");
        assert_eq!(unwrapped.0, kek.0);
    }
}
