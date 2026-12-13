//! Dataans cryptography.
//!
//! Read more: [Sync Device Groups][1], section "Encryption key derivation".
//!
//! # Key derivation
//!
//! ```text
//! master_key         = pbkdf2::<Sha256>(sha256(group_password), sha256(group_name), 1_200_000)
//! authentication_key = hkdf::<Sha256>(master_key, "dataans-auth")
//! encryption_key     = hkdf::<Sha256>(master_key, "dataans-encryption")
//! checksum_key       = hkdf::<Sha256>(master_key, "dataans-checksum")
//! ```
//!
//! The sync server receives only `sha256(group_name)` and the authentication key.
//!
//! # Encryption
//!
//! The data is encrypted with AES-256-GCM using a random nonce:
//!
//! ```text
//! nonce (12 bytes) | cipher text | AES-GCM tag (16 bytes)
//! ```
//!
//! The encryption key is used only for encryption.
//!
//! # Operation checksum
//!
//! The checksum is computed over the unencrypted operation body during the operation encryption and verified after decryption:
//!
//! ```text
//! checksum = HMAC-SHA256(checksum_key, operation)
//! ```
//!
//! # Secrets
//!
//! Every key is wrapped in a [secrecy] type: it is zeroized on drop and redacted in `Debug` output.
//!
//! [1]: ../../../doc/sync_groups.md#encryption-key-derivation

mod error;
mod keys;

pub use error::{CryptoError, CryptoResult};
pub use keys::{
    AuthenticationKey, ChecksumKey, EncryptedOperation, EncryptionKey, GroupKeys, GroupNameHash, KEY_LEN, MasterKey,
    OperationChecksum,
};
pub use secrecy;
