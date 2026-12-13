//! Group key derivation and data encryption.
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
//! [1]: ../../../doc/sync_groups.md#encryption-key-derivation

use aes_gcm::aead::{Aead, Generate};
use aes_gcm::{AeadCore, Aes256Gcm, Key, KeyInit, Nonce};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::digest::typenum::Unsigned;
use sha2::{Digest, Sha256};
use web_api_types::{AuthenticationKey, GroupNameHash, OperationChecksumValue};

use crate::{ClientResult, Error};

/// PBKDF2 iteration count for the master key derivation.
const PBKDF2_ITERATIONS: u32 = 1_200_000;

/// Derived key length in bytes.
const KEY_LEN: usize = 32;

/// AES-GCM 96-bit (12-byte) nonce length.
const NONCE_LEN: usize = <Aes256Gcm as AeadCore>::NonceSize::USIZE;

/// HMAC-SHA256 output length.
const HMAC_LEN: usize = 32;

const AUTHENTICATION_KEY_INFO: &[u8] = b"dataans-auth";
const ENCRYPTION_KEY_INFO: &[u8] = b"dataans-encryption";
const CHECKSUM_KEY_INFO: &[u8] = b"dataans-checksum";

/// Group master key.
///
/// It is derived from the group name and password.
/// The device stores it locally, so the user does not need to type the group password again.
#[derive(Clone)]
pub struct MasterKey([u8; KEY_LEN]);

impl MasterKey {
    /// Derives the master key from the group name and password.
    ///
    /// The derivation is intentionally slow (PBKDF2 with 1 200 000 iterations).
    /// Run it outside of the async runtime threads.
    pub fn derive(group_name: &str, group_password: &str) -> Self {
        let password = Sha256::digest(group_password.as_bytes());
        let salt = Sha256::digest(group_name.as_bytes());

        let mut key = [0; KEY_LEN];
        pbkdf2::pbkdf2_hmac::<Sha256>(&password, &salt, PBKDF2_ITERATIONS, &mut key);

        Self(key)
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

impl From<[u8; KEY_LEN]> for MasterKey {
    fn from(key: [u8; KEY_LEN]) -> Self {
        Self(key)
    }
}

impl std::fmt::Debug for MasterKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MasterKey(<redacted>)")
    }
}

/// Group keys derived from the group master key.
///
/// The keys do not need a sync server, so the device can compute operation checksums offline.
#[derive(Clone)]
pub struct GroupKeys {
    name_hash: GroupNameHash,
    authentication_key: AuthenticationKey,
    encryption_key: Key<Aes256Gcm>,
    checksum_key: [u8; KEY_LEN],
}

impl GroupKeys {
    /// Derives group keys from the group name and the master key.
    pub fn new(group_name: &str, master_key: &MasterKey) -> Self {
        let hkdf = Hkdf::<Sha256>::new(None, master_key.as_bytes());
        let expand = |info: &[u8]| {
            let mut key = [0; KEY_LEN];
            hkdf.expand(info, &mut key)
                .expect("32 bytes is a valid HKDF-SHA256 output length");

            key
        };

        Self {
            name_hash: Sha256::digest(group_name.as_bytes()).to_vec().into(),
            authentication_key: expand(AUTHENTICATION_KEY_INFO).to_vec().into(),
            encryption_key: expand(ENCRYPTION_KEY_INFO).into(),
            checksum_key: expand(CHECKSUM_KEY_INFO),
        }
    }

    /// Hash of the group name.
    pub fn name_hash(&self) -> &GroupNameHash {
        &self.name_hash
    }

    /// Group authentication key.
    pub fn authentication_key(&self) -> &AuthenticationKey {
        &self.authentication_key
    }

    /// Computes the operation checksum.
    ///
    /// `operation` is the unencrypted operation body.
    pub fn checksum(&self, operation: &[u8]) -> OperationChecksumValue {
        let mut mac = hmac(&self.checksum_key);
        mac.update(operation);

        mac.finalize().into_bytes().to_vec().into()
    }

    /// Encrypts the data with the group encryption key.
    pub(crate) fn encrypt(&self, data: &[u8]) -> ClientResult<Vec<u8>> {
        let nonce = Nonce::try_generate().map_err(|_| Error::Encryption("failed to generate nonce"))?;

        let cipher_text = Aes256Gcm::new(&self.encryption_key)
            .encrypt(&nonce, data)
            .map_err(|_| Error::Encryption("AES-GCM encryption failed"))?;

        let mut mac = hmac(&self.encryption_key);
        mac.update(&nonce);
        mac.update(data);

        let mut result = Vec::with_capacity(NONCE_LEN + cipher_text.len() + HMAC_LEN);
        result.extend_from_slice(&nonce);
        result.extend_from_slice(&cipher_text);
        result.extend_from_slice(&mac.finalize().into_bytes());

        Ok(result)
    }

    /// Decrypts the data encrypted with [GroupKeys::encrypt].
    pub(crate) fn decrypt(&self, data: &[u8]) -> ClientResult<Vec<u8>> {
        if data.len() < NONCE_LEN + HMAC_LEN {
            return Err(Error::Decryption("encrypted data is too short"));
        }

        let (nonce, data) = data.split_at(NONCE_LEN);
        let (cipher_text, checksum) = data.split_at(data.len() - HMAC_LEN);
        let nonce = Nonce::try_from(nonce).expect("nonce length is checked above");

        let data = Aes256Gcm::new(&self.encryption_key)
            .decrypt(&nonce, cipher_text)
            .map_err(|_| Error::Decryption("AES-GCM decryption failed"))?;

        let mut mac = hmac(&self.encryption_key);
        mac.update(&nonce);
        mac.update(&data);
        mac.verify_slice(checksum)
            .map_err(|_| Error::Decryption("HMAC-SHA256 checksum mismatch"))?;

        Ok(data)
    }
}

impl std::fmt::Debug for GroupKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupKeys")
            .field("name_hash", &self.name_hash)
            .finish_non_exhaustive()
    }
}

fn hmac(key: &[u8]) -> Hmac<Sha256> {
    <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("HMAC-SHA256 accepts keys of any length")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(seed: u8) -> GroupKeys {
        GroupKeys::new("work", &MasterKey::from([seed; KEY_LEN]))
    }

    #[test]
    fn encryption_round_trip() {
        let keys = keys(1);
        let data = b"operation data";

        let encrypted = keys.encrypt(data).unwrap();

        assert_ne!(&encrypted[NONCE_LEN..NONCE_LEN + data.len()], data);
        assert_eq!(keys.decrypt(&encrypted).unwrap(), data);
    }

    #[test]
    fn decryption_with_another_key_fails() {
        let encrypted = keys(1).encrypt(b"operation data").unwrap();

        assert!(matches!(keys(2).decrypt(&encrypted), Err(Error::Decryption(_))));
    }

    #[test]
    fn altered_data_decryption_fails() {
        let keys = keys(1);
        let mut encrypted = keys.encrypt(b"operation data").unwrap();
        encrypted[NONCE_LEN] ^= 1;

        assert!(matches!(keys.decrypt(&encrypted), Err(Error::Decryption(_))));
        assert!(matches!(keys.decrypt(&[0; 10]), Err(Error::Decryption(_))));
    }

    #[test]
    fn derived_keys_are_different() {
        let keys = keys(1);

        assert_ne!(keys.authentication_key.as_ref(), keys.encryption_key.as_slice());
        assert_ne!(keys.authentication_key.as_ref(), &keys.checksum_key);
        assert_ne!(keys.encryption_key.as_slice(), &keys.checksum_key);
        assert_eq!(keys.name_hash.as_ref(), Sha256::digest(b"work").as_slice());
    }

    #[test]
    fn checksum_depends_on_key() {
        assert_eq!(keys(1).checksum(b"data").as_ref(), keys(1).checksum(b"data").as_ref());
        assert_ne!(keys(1).checksum(b"data").as_ref(), keys(2).checksum(b"data").as_ref());
        assert_ne!(keys(1).checksum(b"data").as_ref(), Sha256::digest(b"data").as_slice());
    }

    #[test]
    fn master_key_derivation() {
        let master_key = MasterKey::derive("work", "password");

        assert_eq!(master_key.as_bytes(), MasterKey::derive("work", "password").as_bytes());
        assert_ne!(master_key.as_bytes(), MasterKey::derive("home", "password").as_bytes());
    }
}
