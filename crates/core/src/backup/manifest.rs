//! Sidecar `manifest.json` checksums and metadata verification for backup snapshots.

use std::fs::{self, File};
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::backup::BackupError;
use crate::bridge::crypto::hex_encode;
use crate::connection::DbKind;
use crate::platform;

/// Sidecar manifest written alongside every successful backup (`<artifact>.manifest.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    /// Manifest format version (`1`).
    pub version: u32,
    /// Database engine kind.
    pub db_type: DbKind,
    /// Backup format (`"plain_sql"`, `"custom"`, `"directory"`, `"bson"`).
    pub format: String,
    /// Lowercase hex SHA-256 digest of the stored artifact (file or sorted directory files).
    pub sha256: String,
    /// Stored artifact size in bytes.
    pub size_bytes: u64,
    /// Whether the stored artifact is `CBENC1` encrypted.
    pub encrypted: bool,
    /// Whether gzip compression was applied.
    pub compressed: bool,
    /// Tool version used to create the dump, if known.
    #[serde(default)]
    pub tool_version: Option<String>,
    /// Optional globals-only SQL sidecar filename (for Postgres).
    #[serde(default)]
    pub globals_file: Option<String>,
    /// Creation timestamp (`YYYY-MM-DD HH:MM:SS`).
    pub created_at: String,
    /// Whether post-backup structural verification succeeded.
    pub verified: bool,
}

/// Returns the sidecar manifest path for a snapshot file or directory.
pub fn manifest_path_for(artifact_path: &Path) -> PathBuf {
    let mut os = artifact_path.as_os_str().to_os_string();
    os.push(".manifest.json");
    PathBuf::from(os)
}

/// Computes a deterministic SHA-256 hex digest over a file or directory tree.
pub fn compute_path_sha256(path: &Path) -> Result<String, BackupError> {
    let mut hasher = Sha256::new();
    if path.is_file() {
        hash_file_into(path, &mut hasher)?;
    } else if path.is_dir() {
        let mut files = Vec::new();
        collect_sorted(path, path, &mut files)?;
        for (rel, full) in files {
            hasher.update(rel.as_bytes());
            hasher.update(b"\0");
            hash_file_into(&full, &mut hasher)?;
        }
    } else {
        return Err(BackupError::FileMissingOnDisk);
    }
    Ok(hex_encode(&hasher.finalize()))
}

fn hash_file_into(path: &Path, hasher: &mut Sha256) -> Result<(), BackupError> {
    let mut f = BufReader::new(File::open(path)?);
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(())
}

fn collect_sorted(
    root: &Path,
    dir: &Path,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), BackupError> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let p = entry.path();
        if p.is_dir() {
            collect_sorted(root, &p, out)?;
        } else {
            let rel = p
                .strip_prefix(root)
                .map_err(|e| BackupError::Validation(e.to_string()))?
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, p));
        }
    }
    Ok(())
}

/// Atomically writes `<artifact_path>.manifest.json`.
pub fn write_manifest(
    artifact_path: &Path,
    manifest: &BackupManifest,
) -> Result<PathBuf, BackupError> {
    let mpath = manifest_path_for(artifact_path);
    let tmp = mpath.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(manifest)
        .map_err(|e| BackupError::Validation(e.to_string()))?;
    let mut f = platform::create_private_file(&tmp)?;
    f.write_all(json.as_bytes())?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, &mpath)?;
    Ok(mpath)
}

/// Verifies `<artifact_path>.manifest.json` against the on-disk artifact if present.
/// Returns `Ok(Some(manifest))` when verified, `Ok(None)` if no manifest sidecar exists
/// (legacy snapshots), or `Err` on checksum mismatch.
pub fn verify_manifest_if_present(
    artifact_path: &Path,
) -> Result<Option<BackupManifest>, BackupError> {
    let mpath = manifest_path_for(artifact_path);
    if !mpath.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&mpath)?;
    let manifest: BackupManifest = serde_json::from_str(&raw)
        .map_err(|e| BackupError::Validation(format!("Corrupt backup manifest: {e}")))?;
    let actual_sha = compute_path_sha256(artifact_path)?;
    if actual_sha != manifest.sha256 {
        return Err(BackupError::Validation(format!(
            "Backup checksum mismatch (expected {}, got {actual_sha}) — file may be corrupted or tampered",
            manifest.sha256
        )));
    }
    Ok(Some(manifest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn manifest_write_and_detect_tampering() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("chronobase_manifest_{nanos}"));
        fs::create_dir_all(&dir).expect("mkdir");
        let file = dir.join("snap.sql");
        fs::write(&file, "-- hello world").expect("write");
        let sha = compute_path_sha256(&file).expect("sha");

        let m = BackupManifest {
            version: 1,
            db_type: DbKind::Postgres,
            format: "plain_sql".into(),
            sha256: sha,
            size_bytes: 14,
            encrypted: false,
            compressed: false,
            tool_version: Some("18.1".into()),
            globals_file: None,
            created_at: "2026-12-02 00:00:00".into(),
            verified: true,
        };
        write_manifest(&file, &m).expect("write manifest");
        assert!(verify_manifest_if_present(&file).expect("verify").is_some());

        // Corrupt 1 byte
        fs::write(&file, "-- hello worlX").expect("corrupt");
        assert!(verify_manifest_if_present(&file).is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
