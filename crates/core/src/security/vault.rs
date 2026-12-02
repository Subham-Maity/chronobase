//! OS keyring secret storage (`Win32 CredWriteW`, macOS Keychain, Linux Secret Service)
//! with an encrypted local vault fallback (`0600` `.chronobase.vault`) for headless servers.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::platform;
use crate::security::envelope::{
    MasterKey, RecoveryKey, WrappedDek, format_recovery_key, generate_master_key,
    wrap_master_key_with_recovery,
};
use crate::security::error::SecurityError;

const VAULT_FILE: &str = ".chronobase.vault";
const KEY_MASTER_KEK: &str = "master_kek_b64";
const KEY_RECOVERY_WRAPPED: &str = "recovery_wrapped_kek_json";

/// Storage abstraction for sensitive secrets (Master KEK, S3 keys, DB URLs, pairing keys).
pub trait SecretVault: Send + Sync {
    /// Retrieves a secret by logical key name.
    fn get_secret(&self, key: &str) -> Result<Option<String>, SecurityError>;

    /// Stores or updates a secret by logical key name.
    fn set_secret(&self, key: &str, value: &str) -> Result<(), SecurityError>;

    /// Deletes a secret by logical key name (no-op if absent).
    fn delete_secret(&self, key: &str) -> Result<(), SecurityError>;
}

/// Returns the best available [`SecretVault`] for this platform/build (`OsKeyringVault` when
/// `keyring` feature is enabled, falling back to `LocalSealedVault` on headless Linux).
pub fn default_secret_vault(data_dir: &Path) -> Box<dyn SecretVault> {
    #[cfg(feature = "keyring")]
    {
        Box::new(OsKeyringVault::new(data_dir.to_path_buf()))
    }
    #[cfg(not(feature = "keyring"))]
    {
        Box::new(LocalSealedVault::new(data_dir.to_path_buf()))
    }
}

/// Ensures a Master KEK exists in the vault. On first initialization, generates a 256-bit
/// Master KEK + printable [`RecoveryKey`], stores the KEK and recovery-wrapped copy, and
/// returns `(master_kek, Some(printable_recovery_key))`.
pub fn get_or_init_master_key(
    vault: &dyn SecretVault,
) -> Result<(MasterKey, Option<String>), SecurityError> {
    if let Some(b64) = vault.get_secret(KEY_MASTER_KEK)? {
        let raw = B64
            .decode(b64.trim())
            .map_err(|_| SecurityError::Vault("Corrupt master KEK in vault".into()))?;
        if raw.len() != 32 {
            return Err(SecurityError::Vault("Invalid master KEK length".into()));
        }
        let mut arr = [0u8; 32];
        arr.copy_from_slice(&raw);
        return Ok((MasterKey(arr), None));
    }

    let kek = generate_master_key()?;
    let rec_raw = generate_master_key()?;
    let rec = RecoveryKey(rec_raw.0);
    let printable = format_recovery_key(&rec);
    let wrapped: WrappedDek = wrap_master_key_with_recovery(&kek, &rec)?;
    let wrapped_json =
        serde_json::to_string(&wrapped).map_err(|e| SecurityError::Vault(e.to_string()))?;

    vault.set_secret(KEY_MASTER_KEK, &B64.encode(kek.0))?;
    vault.set_secret(KEY_RECOVERY_WRAPPED, &wrapped_json)?;
    Ok((kek, Some(printable)))
}

/// Encrypted `0600` local fallback vault for headless servers or non-keyring builds.
pub struct LocalSealedVault {
    data_dir: PathBuf,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SealedPayload {
    nonce_b64: String,
    ciphertext_b64: String,
}

impl LocalSealedVault {
    /// Creates a new [`LocalSealedVault`] rooted at `data_dir`.
    pub fn new(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }

    fn vault_path(&self) -> PathBuf {
        self.data_dir.join(VAULT_FILE)
    }

    fn sealing_key(&self) -> [u8; 32] {
        // Domain-separated machine+dir sealing key for headless fallback.
        let mut h = Sha256::new();
        h.update(b"CHRONOBASE-SEALED-VAULT-V1:");
        h.update(self.data_dir.to_string_lossy().as_bytes());
        h.finalize().into()
    }

    fn load_map(&self) -> Result<HashMap<String, String>, SecurityError> {
        let p = self.vault_path();
        if !p.exists() {
            return Ok(HashMap::new());
        }
        let raw = fs::read_to_string(&p)?;
        let sealed: SealedPayload = serde_json::from_str(&raw)
            .map_err(|e| SecurityError::Vault(format!("Corrupt vault: {e}")))?;
        let nonce = B64
            .decode(&sealed.nonce_b64)
            .map_err(|_| SecurityError::Vault("Invalid vault nonce".into()))?;
        let xnonce = XNonce::try_from(nonce.as_slice())
            .map_err(|_| SecurityError::Vault("Invalid vault nonce length".into()))?;
        let ct = B64
            .decode(&sealed.ciphertext_b64)
            .map_err(|_| SecurityError::Vault("Invalid vault ciphertext".into()))?;
        let key = self.sealing_key();
        let cipher = XChaCha20Poly1305::new(&key.into());
        let pt = cipher
            .decrypt(&xnonce, ct.as_slice())
            .map_err(|_| SecurityError::Vault("Vault decryption failed".into()))?;
        serde_json::from_slice(&pt).map_err(|e| SecurityError::Vault(e.to_string()))
    }

    fn save_map(&self, map: &HashMap<String, String>) -> Result<(), SecurityError> {
        fs::create_dir_all(&self.data_dir)?;
        let pt = serde_json::to_vec(map).map_err(|e| SecurityError::Vault(e.to_string()))?;
        let mut nonce = [0u8; 24];
        getrandom::fill(&mut nonce)
            .map_err(|e| SecurityError::Vault(format!("CSPRNG failed: {e}")))?;
        let key = self.sealing_key();
        let cipher = XChaCha20Poly1305::new(&key.into());
        let ct = cipher
            .encrypt((&nonce).into(), pt.as_slice())
            .map_err(|e| SecurityError::Vault(format!("Vault encryption failed: {e}")))?;
        let sealed = SealedPayload {
            nonce_b64: B64.encode(nonce),
            ciphertext_b64: B64.encode(ct),
        };
        let json = serde_json::to_string_pretty(&sealed)
            .map_err(|e| SecurityError::Vault(e.to_string()))?;
        let tmp = self.data_dir.join(format!("{VAULT_FILE}.tmp"));
        let mut f = platform::create_private_file(&tmp)?;
        f.write_all(json.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, self.vault_path())?;
        Ok(())
    }
}

impl SecretVault for LocalSealedVault {
    fn get_secret(&self, key: &str) -> Result<Option<String>, SecurityError> {
        Ok(self.load_map()?.get(key).cloned())
    }

    fn set_secret(&self, key: &str, value: &str) -> Result<(), SecurityError> {
        let mut map = self.load_map()?;
        map.insert(key.to_string(), value.to_string());
        self.save_map(&map)
    }

    fn delete_secret(&self, key: &str) -> Result<(), SecurityError> {
        let mut map = self.load_map()?;
        if map.remove(key).is_some() {
            self.save_map(&map)?;
        }
        Ok(())
    }
}

/// Native OS keyring vault (`CredWriteW` on Windows, `security` on macOS, `secret-tool` / sealed fallback on Linux).
pub struct OsKeyringVault {
    fallback: LocalSealedVault,
}

impl OsKeyringVault {
    /// Creates a new [`OsKeyringVault`] with [`LocalSealedVault`] fallback for headless environments.
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            fallback: LocalSealedVault::new(data_dir),
        }
    }

    #[cfg(windows)]
    fn target_name(key: &str) -> String {
        format!("ChronoBase:{key}")
    }
}

impl SecretVault for OsKeyringVault {
    fn get_secret(&self, key: &str) -> Result<Option<String>, SecurityError> {
        #[cfg(windows)]
        {
            if let Ok(Some(v)) = win_cred_read(&Self::target_name(key)) {
                return Ok(Some(v));
            }
        }
        #[cfg(target_os = "macos")]
        {
            if let Ok(out) = std::process::Command::new("/usr/bin/security")
                .args(["find-generic-password", "-s", "ChronoBase", "-a", key, "-w"])
                .output()
                && out.status.success()
            {
                return Ok(Some(
                    String::from_utf8_lossy(&out.stdout).trim().to_string(),
                ));
            }
        }
        #[cfg(target_os = "linux")]
        {
            if let Ok(out) = std::process::Command::new("secret-tool")
                .args(["lookup", "service", "ChronoBase", "account", key])
                .output()
                && out.status.success()
            {
                return Ok(Some(
                    String::from_utf8_lossy(&out.stdout).trim().to_string(),
                ));
            }
        }
        self.fallback.get_secret(key)
    }

    fn set_secret(&self, key: &str, value: &str) -> Result<(), SecurityError> {
        #[cfg(windows)]
        {
            if win_cred_write(&Self::target_name(key), value).is_ok() {
                return Ok(());
            }
        }
        #[cfg(target_os = "macos")]
        {
            if let Ok(out) = std::process::Command::new("/usr/bin/security")
                .args([
                    "add-generic-password",
                    "-U",
                    "-s",
                    "ChronoBase",
                    "-a",
                    key,
                    "-w",
                    value,
                ])
                .output()
                && out.status.success()
            {
                return Ok(());
            }
        }
        #[cfg(target_os = "linux")]
        {
            if let Ok(mut child) = std::process::Command::new("secret-tool")
                .args([
                    "store",
                    "--label=ChronoBase",
                    "service",
                    "ChronoBase",
                    "account",
                    key,
                ])
                .stdin(std::process::Stdio::piped())
                .spawn()
                && let Some(mut stdin) = child.stdin.take()
            {
                let _ = stdin.write_all(value.as_bytes());
                drop(stdin);
                if let Ok(status) = child.wait()
                    && status.success()
                {
                    return Ok(());
                }
            }
        }
        self.fallback.set_secret(key, value)
    }

    fn delete_secret(&self, key: &str) -> Result<(), SecurityError> {
        #[cfg(windows)]
        {
            let _ = win_cred_delete(&Self::target_name(key));
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("/usr/bin/security")
                .args(["delete-generic-password", "-s", "ChronoBase", "-a", key])
                .output();
        }
        #[cfg(target_os = "linux")]
        {
            let _ = std::process::Command::new("secret-tool")
                .args(["clear", "service", "ChronoBase", "account", key])
                .output();
        }
        self.fallback.delete_secret(key)
    }
}

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn win_cred_read(target: &str) -> Result<Option<String>, SecurityError> {
    use windows_sys::Win32::Security::Credentials::{
        CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW,
    };
    let wide = to_wide_null(target);
    let mut ptr: *mut CREDENTIALW = std::ptr::null_mut();
    let ok = unsafe { CredReadW(wide.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) };
    if ok == 0 {
        return Ok(None);
    }
    let val = unsafe {
        let cred = &*ptr;
        let slice =
            std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize);
        String::from_utf8_lossy(slice).to_string()
    };
    unsafe {
        CredFree(ptr.cast());
    }
    Ok(Some(val))
}

#[cfg(windows)]
fn win_cred_write(target: &str, value: &str) -> Result<(), SecurityError> {
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredWriteW,
    };
    let mut wide_target = to_wide_null(target);
    let mut wide_user = to_wide_null("chronobase");
    let mut blob = value.as_bytes().to_vec();
    let cred = CREDENTIALW {
        Flags: 0,
        Type: CRED_TYPE_GENERIC,
        TargetName: wide_target.as_mut_ptr(),
        Comment: std::ptr::null_mut(),
        LastWritten: unsafe { std::mem::zeroed() },
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        AttributeCount: 0,
        Attributes: std::ptr::null_mut(),
        TargetAlias: std::ptr::null_mut(),
        UserName: wide_user.as_mut_ptr(),
    };
    let ok = unsafe { CredWriteW(&cred, 0) };
    if ok == 0 {
        return Err(SecurityError::Vault("CredWriteW failed".into()));
    }
    Ok(())
}

#[cfg(windows)]
fn win_cred_delete(target: &str) -> Result<(), SecurityError> {
    use windows_sys::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CredDeleteW};
    let wide = to_wide_null(target);
    unsafe {
        CredDeleteW(wide.as_ptr(), CRED_TYPE_GENERIC, 0);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("chronobase_vault_{label}_{nanos}"));
        fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn sealed_vault_and_master_key_round_trip() {
        let dir = temp_dir("sealed");
        let vault = LocalSealedVault::new(dir.clone());
        let (kek1, rec) = get_or_init_master_key(&vault).expect("init");
        assert!(rec.is_some());
        let (kek2, rec2) = get_or_init_master_key(&vault).expect("get");
        assert!(rec2.is_none());
        assert_eq!(kek1.0, kek2.0);
        let _ = fs::remove_dir_all(&dir);
    }
}
