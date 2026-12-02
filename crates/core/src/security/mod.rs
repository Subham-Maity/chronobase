//! Encryption at rest (`XChaCha20-Poly1305` + envelope KEK/DEK), recovery keys, and OS secret vault.

pub mod envelope;
pub mod error;
pub mod vault;

pub use envelope::{
    CBENC_MAGIC, MasterKey, RecoveryKey, WrappedDek, decrypt_cbenc_to_file, encrypt_file_to_cbenc,
    format_recovery_key, generate_master_key, pack_dir_to_cbenc, parse_recovery_key,
    rewrap_master_key_with_recovery, unpack_cbenc_to_dir, unwrap_master_key_with_recovery,
    wrap_master_key_with_recovery,
};
pub use error::SecurityError;
pub use vault::{
    LocalSealedVault, OsKeyringVault, SecretVault, default_secret_vault, get_or_init_master_key,
};
