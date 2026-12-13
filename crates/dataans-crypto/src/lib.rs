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
//! The data is encrypted with AES-256-GCM using a random nonce.
//! The HMAC-SHA256 of the nonce and the unencrypted data is appended to the result:
//!
//! ```text
//! nonce (12 bytes) | cipher text | HMAC-SHA256(encryption_key, nonce | data) (32 bytes)
//! ```
//!
//! # Operation checksum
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
pub use keys::{AuthenticationKey, ChecksumKey, EncryptionKey, GroupKeys, KEY_LEN, MasterKey};
pub use secrecy;
