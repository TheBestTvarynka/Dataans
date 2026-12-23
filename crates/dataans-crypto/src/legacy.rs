//! Cryptography used before sync device groups were introduced.
//!
//! Only the legacy data migration uses this module.
//! It is deprecated and will be deleted in a few major Dataans releases, when all users have migrated their data.

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use hmac::{Hmac, Mac};
use secrecy::{ExposeSecret, SecretBox};
use sha2::Sha256;

use crate::keys::{HMAC_LEN, KEY_LEN, NONCE_LEN, TAG_LEN, secret_key};
use crate::{CryptoError, CryptoResult};

secret_key!(
    /// The user's encryption key used before sync device groups were introduced.
    ///
    /// It only decrypts existing data: the data migration re-encrypts it with the group [EncryptionKey](crate::EncryptionKey).
    ///
    /// ```text
    /// cipher_text = nonce (12 bytes) | AES-256-GCM(key, nonce, data) | tag (16 bytes) | HMAC-SHA256(key, nonce | data) (32 bytes)
    /// ```
    LegacyEncryptionKey
);

impl LegacyEncryptionKey {
    /// Decrypts the data.
    pub fn decrypt(&self, data: &[u8]) -> CryptoResult<Vec<u8>> {
        if data.len() < NONCE_LEN + TAG_LEN + HMAC_LEN {
            return Err(CryptoError::Decryption("encrypted data is too short"));
        }

        let (encrypted, checksum) = data.split_at(data.len() - HMAC_LEN);
        let (nonce, cipher_text) = encrypted.split_at(NONCE_LEN);
        let nonce = Nonce::try_from(nonce).expect("nonce length is checked above");

        let key = self.0.expose_secret().as_slice();
        let data = Aes256Gcm::new_from_slice(key)
            .expect("key length is always valid")
            .decrypt(&nonce, cipher_text)
            .map_err(|_| CryptoError::Decryption("AES-GCM decryption failed"))?;

        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("HMAC accepts keys of any length");
        mac.update(&nonce);
        mac.update(&data);
        mac.verify_slice(checksum)
            .map_err(|_| CryptoError::Decryption("HMAC-SHA256 checksum mismatch"))?;

        Ok(data)
    }

    /// Encrypts the data as the app did before sync device groups.
    ///
    /// Only tests need it: new data is never encrypted with the legacy key.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn encrypt(&self, data: &[u8]) -> Vec<u8> {
        let nonce = Nonce::try_from([7; NONCE_LEN].as_slice()).expect("nonce length is valid");
        let key = self.0.expose_secret().as_slice();

        let mut result = nonce.to_vec();
        result.extend(
            Aes256Gcm::new_from_slice(key)
                .expect("key length is always valid")
                .encrypt(&nonce, data)
                .expect("test data should be encrypted"),
        );

        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("HMAC accepts keys of any length");
        mac.update(&nonce);
        mac.update(data);
        result.extend_from_slice(&mac.finalize().into_bytes());

        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decrypts_legacy_data() {
        let key = LegacyEncryptionKey::from_slice(&[1; KEY_LEN]).unwrap();
        let encrypted = key.encrypt(b"legacy data");

        assert_eq!(key.decrypt(&encrypted).unwrap(), b"legacy data");
    }

    #[test]
    fn rejects_invalid_data() {
        let key = LegacyEncryptionKey::from_slice(&[1; KEY_LEN]).unwrap();
        let mut encrypted = key.encrypt(b"legacy data");

        assert!(key.decrypt(&encrypted[..NONCE_LEN]).is_err());
        assert!(
            LegacyEncryptionKey::from_slice(&[2; KEY_LEN])
                .unwrap()
                .decrypt(&encrypted)
                .is_err()
        );
        *encrypted.last_mut().unwrap() ^= 1;
        assert!(key.decrypt(&encrypted).is_err());
        assert!(LegacyEncryptionKey::from_slice(&[1; 16]).is_err());
    }
}
