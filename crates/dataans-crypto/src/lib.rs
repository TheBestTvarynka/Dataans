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
//! checksum_key       = hkdf::<Sha256>(master_key, "dataans-checksum") (64 bytes, the HMAC-SHA256 block size)
//! ```
//!
//! The sync server receives only `sha256(group_name)` and the authentication key.
//!
//! # Encryption
//!
//! The data is encrypted using the encrypt-then-MAC approach.
//! The encryption key consists of two internal keys derived from it: the AES-256-GCM key and the HMAC-SHA256 key.
//!
//! ```text
//! encrypted   = nonce (12 bytes) | AES-256-GCM(cipher_key, nonce, data) | tag (16 bytes)
//! cipher_text = encrypted | HMAC-SHA256(mac_key, encrypted) (32 bytes)
//! ```
//!
//! Read more: [EncryptionKey].
//!
//! # Operation checksum
//!
//! The checksum is computed over the unencrypted operation body during the operation encryption and verified after decryption:
//!
//! ```text
//! checksum = HMAC-SHA256(checksum_key, operation)
//! ```
//!
//! # Sync blocks
//!
//! The device and the sync server split group operations into blocks and compare block checksums to skip shared operations:
//!
//! ```text
//! block_checksum = SHA-256(checksum[0] | checksum[1] | ... | checksum[N - 1])
//! ```
//!
//! Read more: [BlockHasher].
//!
//! # Secrets
//!
//! Every key is wrapped in a [secrecy] type: it is zeroized on drop and redacted in `Debug` output.
//!
//! [1]: ../../../doc/sync_groups.md#encryption-key-derivation

// The test harness uses deprecated tests of the `legacy` module.
#![cfg_attr(test, allow(deprecated))]

mod block;
mod error;
mod keys;
// TODO(#222): remove when all clients have migrated their data to groups.
#[deprecated = "only the legacy data migration can use it: use group keys instead"]
pub mod legacy;

pub use block::BlockHasher;
pub use error::{CryptoError, CryptoResult};
pub use keys::{
    AuthenticationKey, ChecksumKey, EncryptedData, EncryptionKey, GroupKeys, GroupNameHash, HmacSha256, KEY_LEN,
    MasterKey, PlaintextChecksum, Sha256Hash,
};
pub use secrecy;
