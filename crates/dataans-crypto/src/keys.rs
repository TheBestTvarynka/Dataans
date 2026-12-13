use aes_gcm::aead::{Aead, Generate};
use aes_gcm::{AeadCore, Aes256Gcm, KeyInit, Nonce};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use secrecy::{ExposeSecret, SecretBox, SecretString};
use sha2::digest::typenum::Unsigned;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::{CryptoError, CryptoResult};

/// Length of every derived key in bytes.
pub const KEY_LEN: usize = 32;

/// PBKDF2 iteration count for the master key derivation.
const PBKDF2_ITERATIONS: u32 = 1_200_000;

/// AES-GCM 96-bit (12-byte) nonce length.
const NONCE_LEN: usize = <Aes256Gcm as AeadCore>::NonceSize::USIZE;

/// HMAC-SHA256 output length.
const HMAC_LEN: usize = 32;

const AUTHENTICATION_KEY_INFO: &[u8] = b"dataans-auth";
const ENCRYPTION_KEY_INFO: &[u8] = b"dataans-encryption";
const CHECKSUM_KEY_INFO: &[u8] = b"dataans-checksum";

/// Defines a new type for a 32-byte secret key.
///
/// The key is zeroized on drop and redacted in `Debug` output.
macro_rules! secret_key {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug)]
        pub struct $name(SecretBox<[u8; KEY_LEN]>);

        impl $name {
            /// Creates the key by filling its bytes in place, so the key is never copied outside of the secret box.
            fn init_with(init: impl FnOnce(&mut [u8; KEY_LEN])) -> Self {
                Self(SecretBox::init_with_mut(init))
            }

            /// Creates the key from its bytes.
            pub fn from_slice(key: &[u8]) -> CryptoResult<Self> {
                if key.len() != KEY_LEN {
                    return Err(CryptoError::InvalidKeyLength {
                        expected: KEY_LEN,
                        actual: key.len(),
                    });
                }

                Ok(Self::init_with(|bytes| bytes.copy_from_slice(key)))
            }
        }

        impl Clone for $name {
            fn clone(&self) -> Self {
                Self::init_with(|bytes| bytes.copy_from_slice(self.0.expose_secret()))
            }
        }

        impl ExposeSecret<[u8; KEY_LEN]> for $name {
            fn expose_secret(&self) -> &[u8; KEY_LEN] {
                self.0.expose_secret()
            }
        }
    };
}

secret_key!(
    /// Group master key.
    ///
    /// It is derived from the group name and password.
    /// The device stores it locally, so the user does not need to type the group password again.
    MasterKey
);

secret_key!(
    /// Group authentication key.
    ///
    /// The sync server stores only its Argon2 hash.
    AuthenticationKey
);

secret_key!(
    /// Group data encryption key.
    ///
    /// It never leaves the device.
    EncryptionKey
);

secret_key!(
    /// Operation checksum key (HMAC-SHA256 key).
    ///
    /// The `hmac` crate key type (`Key<Hmac<Sha256>>`) has the SHA-256 block size (64 bytes),
    /// but the derived key has 32 bytes, so the checksum key has its own type.
    ChecksumKey
);

impl MasterKey {
    /// Derives the master key from the group name and password.
    ///
    /// The derivation is intentionally slow (PBKDF2 with 1 200 000 iterations).
    /// Run it outside of the async runtime threads.
    pub fn derive(group_name: &str, group_password: &SecretString) -> Self {
        let password = Zeroizing::new(<[u8; 32]>::from(Sha256::digest(
            group_password.expose_secret().as_bytes(),
        )));
        let salt = Sha256::digest(group_name.as_bytes());

        Self::init_with(|key| pbkdf2::pbkdf2_hmac::<Sha256>(password.as_ref(), &salt, PBKDF2_ITERATIONS, key))
    }
}

impl EncryptionKey {
    /// Encrypts the data.
    pub fn encrypt(&self, data: &[u8]) -> CryptoResult<Vec<u8>> {
        let nonce = Nonce::try_generate().map_err(|_| CryptoError::Encryption("failed to generate nonce"))?;

        let cipher_text = self
            .cipher()
            .encrypt(&nonce, data)
            .map_err(|_| CryptoError::Encryption("AES-GCM encryption failed"))?;

        let mut mac = hmac(self.expose_secret());
        mac.update(&nonce);
        mac.update(data);

        let mut result = Vec::with_capacity(NONCE_LEN + cipher_text.len() + HMAC_LEN);
        result.extend_from_slice(&nonce);
        result.extend_from_slice(&cipher_text);
        result.extend_from_slice(&mac.finalize().into_bytes());

        Ok(result)
    }

    /// Decrypts the data encrypted with [EncryptionKey::encrypt].
    pub fn decrypt(&self, data: &[u8]) -> CryptoResult<Vec<u8>> {
        if data.len() < NONCE_LEN + HMAC_LEN {
            return Err(CryptoError::Decryption("encrypted data is too short"));
        }

        let (nonce, data) = data.split_at(NONCE_LEN);
        let (cipher_text, checksum) = data.split_at(data.len() - HMAC_LEN);
        let nonce = Nonce::try_from(nonce).expect("nonce length is checked above");

        let data = self
            .cipher()
            .decrypt(&nonce, cipher_text)
            .map_err(|_| CryptoError::Decryption("AES-GCM decryption failed"))?;

        let mut mac = hmac(self.expose_secret());
        mac.update(&nonce);
        mac.update(&data);
        mac.verify_slice(checksum)
            .map_err(|_| CryptoError::Decryption("HMAC-SHA256 checksum mismatch"))?;

        Ok(data)
    }

    fn cipher(&self) -> Aes256Gcm {
        Aes256Gcm::new_from_slice(self.expose_secret()).expect("AES-256 key length is always correct")
    }
}

impl ChecksumKey {
    /// Computes the operation checksum.
    ///
    /// `operation` is the unencrypted operation body.
    pub fn checksum(&self, operation: &[u8]) -> [u8; HMAC_LEN] {
        let mut mac = hmac(self.expose_secret());
        mac.update(operation);

        mac.finalize().into_bytes().into()
    }
}

/// Group keys derived from the group master key.
///
/// The keys do not need a sync server, so the device can compute operation checksums offline.
#[derive(Debug, Clone)]
pub struct GroupKeys {
    name_hash: [u8; 32],
    authentication_key: AuthenticationKey,
    encryption_key: EncryptionKey,
    checksum_key: ChecksumKey,
}

impl GroupKeys {
    /// Derives group keys from the group name and the master key.
    pub fn new(group_name: &str, master_key: &MasterKey) -> Self {
        let hkdf = Hkdf::<Sha256>::new(None, master_key.expose_secret());
        let expand = |info: &[u8], key: &mut [u8; KEY_LEN]| {
            hkdf.expand(info, key)
                .expect("32 bytes is a valid HKDF-SHA256 output length");
        };

        Self {
            name_hash: Sha256::digest(group_name.as_bytes()).into(),
            authentication_key: AuthenticationKey::init_with(|key| expand(AUTHENTICATION_KEY_INFO, key)),
            encryption_key: EncryptionKey::init_with(|key| expand(ENCRYPTION_KEY_INFO, key)),
            checksum_key: ChecksumKey::init_with(|key| expand(CHECKSUM_KEY_INFO, key)),
        }
    }

    /// SHA-256 hash of the group name.
    pub fn name_hash(&self) -> &[u8; 32] {
        &self.name_hash
    }

    pub fn authentication_key(&self) -> &AuthenticationKey {
        &self.authentication_key
    }

    pub fn encryption_key(&self) -> &EncryptionKey {
        &self.encryption_key
    }

    pub fn checksum_key(&self) -> &ChecksumKey {
        &self.checksum_key
    }
}

fn hmac(key: &[u8]) -> Hmac<Sha256> {
    <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("HMAC-SHA256 accepts keys of any length")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(seed: u8) -> GroupKeys {
        GroupKeys::new("work", &MasterKey::from_slice(&[seed; KEY_LEN]).unwrap())
    }

    #[test]
    fn encryption_round_trip() {
        let key = keys(1).encryption_key().clone();
        let data = b"operation data";

        let encrypted = key.encrypt(data).unwrap();

        assert_ne!(&encrypted[NONCE_LEN..NONCE_LEN + data.len()], data);
        assert_eq!(key.decrypt(&encrypted).unwrap(), data);
    }

    #[test]
    fn decryption_with_another_key_fails() {
        let encrypted = keys(1).encryption_key().encrypt(b"operation data").unwrap();

        assert!(matches!(
            keys(2).encryption_key().decrypt(&encrypted),
            Err(CryptoError::Decryption(_))
        ));
    }

    #[test]
    fn altered_data_decryption_fails() {
        let key = keys(1).encryption_key().clone();
        let mut encrypted = key.encrypt(b"operation data").unwrap();
        encrypted[NONCE_LEN] ^= 1;

        assert!(matches!(key.decrypt(&encrypted), Err(CryptoError::Decryption(_))));
        assert!(matches!(key.decrypt(&[0; 10]), Err(CryptoError::Decryption(_))));
    }

    #[test]
    fn derived_keys_are_different() {
        let keys = keys(1);
        let authentication_key = keys.authentication_key().expose_secret();
        let encryption_key = keys.encryption_key().expose_secret();
        let checksum_key = keys.checksum_key().expose_secret();

        assert_ne!(authentication_key, encryption_key);
        assert_ne!(authentication_key, checksum_key);
        assert_ne!(encryption_key, checksum_key);
        assert_eq!(keys.name_hash().as_slice(), Sha256::digest(b"work").as_slice());
    }

    #[test]
    fn checksum_depends_on_key() {
        let checksum = |seed| keys(seed).checksum_key().checksum(b"data");

        assert_eq!(checksum(1), checksum(1));
        assert_ne!(checksum(1), checksum(2));
        assert_ne!(checksum(1).as_slice(), Sha256::digest(b"data").as_slice());
    }

    #[test]
    fn secrets_are_not_printed() {
        let keys = keys(1);
        let debug = format!("{keys:?}");

        for key in [
            keys.authentication_key().expose_secret(),
            keys.encryption_key().expose_secret(),
            keys.checksum_key().expose_secret(),
        ] {
            assert!(!debug.contains(&format!("{key:?}")));
        }
        assert!(debug.contains("REDACTED"));
    }

    #[test]
    fn invalid_key_length() {
        assert!(matches!(
            MasterKey::from_slice(&[0; 31]),
            Err(CryptoError::InvalidKeyLength {
                expected: 32,
                actual: 31
            })
        ));
    }

    #[test]
    fn master_key_derivation() {
        let password = SecretString::from("password");
        let master_key = MasterKey::derive("work", &password);

        assert_eq!(
            master_key.expose_secret(),
            MasterKey::derive("work", &password).expose_secret()
        );
        assert_ne!(
            master_key.expose_secret(),
            MasterKey::derive("home", &password).expose_secret()
        );
    }
}
