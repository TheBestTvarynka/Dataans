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
    /// Encrypts the data with AES-256-GCM.
    ///
    /// Returns `nonce | cipher text | tag`.
    /// The key is used only for encryption: checksums are computed with the [ChecksumKey].
    pub fn encrypt(&self, data: &[u8]) -> CryptoResult<Vec<u8>> {
        let nonce = Nonce::try_generate().map_err(|_| CryptoError::Encryption("failed to generate nonce"))?;

        let cipher_text = self
            .cipher()
            .encrypt(&nonce, data)
            .map_err(|_| CryptoError::Encryption("AES-GCM encryption failed"))?;

        let mut result = Vec::with_capacity(NONCE_LEN + cipher_text.len());
        result.extend_from_slice(&nonce);
        result.extend_from_slice(&cipher_text);

        Ok(result)
    }

    /// Decrypts the data encrypted with [EncryptionKey::encrypt].
    ///
    /// AES-GCM authenticates the data, so altered data or another key fails the decryption.
    pub fn decrypt(&self, data: &[u8]) -> CryptoResult<Vec<u8>> {
        if data.len() < NONCE_LEN {
            return Err(CryptoError::Decryption("encrypted data is too short"));
        }

        let (nonce, cipher_text) = data.split_at(NONCE_LEN);
        let nonce = Nonce::try_from(nonce).expect("nonce length is checked above");

        self.cipher()
            .decrypt(&nonce, cipher_text)
            .map_err(|_| CryptoError::Decryption("AES-GCM decryption failed"))
    }

    fn cipher(&self) -> Aes256Gcm {
        Aes256Gcm::new_from_slice(self.expose_secret()).expect("AES-256 key length is always correct")
    }
}

impl ChecksumKey {
    /// Computes the operation checksum.
    ///
    /// `operation` is the unencrypted operation body.
    pub fn checksum(&self, operation: &[u8]) -> OperationChecksum {
        let mut mac = hmac(self.expose_secret());
        mac.update(operation);

        OperationChecksum(mac.finalize().into_bytes().into())
    }

    /// Verifies the operation checksum in constant time.
    pub fn verify(&self, operation: &[u8], checksum: &[u8]) -> CryptoResult<()> {
        let mut mac = hmac(self.expose_secret());
        mac.update(operation);

        mac.verify_slice(checksum).map_err(|_| CryptoError::ChecksumMismatch)
    }
}

/// SHA-256 hash of the group name.
///
/// The sync server never sees the group name, only its hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GroupNameHash([u8; 32]);

impl GroupNameHash {
    pub fn new(group_name: &str) -> Self {
        Self(Sha256::digest(group_name.as_bytes()).into())
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// Operation checksum: HMAC-SHA256 of the unencrypted operation body with the [ChecksumKey].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OperationChecksum([u8; HMAC_LEN]);

impl OperationChecksum {
    pub fn as_bytes(&self) -> &[u8; HMAC_LEN] {
        &self.0
    }
}

impl TryFrom<&[u8]> for OperationChecksum {
    type Error = CryptoError;

    fn try_from(checksum: &[u8]) -> CryptoResult<Self> {
        checksum
            .try_into()
            .map(Self)
            .map_err(|_| CryptoError::InvalidChecksumLength(checksum.len()))
    }
}

/// Encrypted operation body with its checksum.
#[derive(Debug, Clone)]
pub struct EncryptedOperation {
    /// Operation body encrypted with the [EncryptionKey].
    pub data: Vec<u8>,
    /// Checksum of the unencrypted operation body.
    pub checksum: OperationChecksum,
}

/// Group keys derived from the group master key.
///
/// The keys do not need a sync server, so the device can compute operation checksums offline.
#[derive(Debug, Clone)]
pub struct GroupKeys {
    name_hash: GroupNameHash,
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
            name_hash: GroupNameHash::new(group_name),
            authentication_key: AuthenticationKey::init_with(|key| expand(AUTHENTICATION_KEY_INFO, key)),
            encryption_key: EncryptionKey::init_with(|key| expand(ENCRYPTION_KEY_INFO, key)),
            checksum_key: ChecksumKey::init_with(|key| expand(CHECKSUM_KEY_INFO, key)),
        }
    }

    pub fn name_hash(&self) -> &GroupNameHash {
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

    /// Encrypts the operation body and computes its checksum.
    ///
    /// The encryption key encrypts the body, and the checksum key computes the checksum of the unencrypted body.
    pub fn encrypt_operation(&self, operation: &[u8]) -> CryptoResult<EncryptedOperation> {
        Ok(EncryptedOperation {
            data: self.encryption_key.encrypt(operation)?,
            checksum: self.checksum_key.checksum(operation),
        })
    }

    /// Decrypts the operation body and verifies its checksum.
    pub fn decrypt_operation(&self, data: &[u8], checksum: &[u8]) -> CryptoResult<Vec<u8>> {
        let operation = self.encryption_key.decrypt(data)?;
        self.checksum_key.verify(&operation, checksum)?;

        Ok(operation)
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
        assert_eq!(
            keys.name_hash().as_bytes().as_slice(),
            Sha256::digest(b"work").as_slice()
        );
    }

    #[test]
    fn checksum_depends_on_key() {
        let checksum = |seed| keys(seed).checksum_key().checksum(b"data");

        assert_eq!(checksum(1), checksum(1));
        assert_ne!(checksum(1), checksum(2));
        assert_ne!(checksum(1).as_bytes().as_slice(), Sha256::digest(b"data").as_slice());
    }

    #[test]
    fn operation_encryption_round_trip() {
        let keys = keys(1);
        let operation = b"operation data";

        let encrypted = keys.encrypt_operation(operation).unwrap();

        assert_eq!(encrypted.checksum, keys.checksum_key().checksum(operation));
        assert_eq!(
            keys.decrypt_operation(&encrypted.data, encrypted.checksum.as_bytes())
                .unwrap(),
            operation
        );
    }

    #[test]
    fn operation_with_invalid_checksum_fails() {
        let group_keys = keys(1);
        let encrypted = group_keys.encrypt_operation(b"operation data").unwrap();
        let checksum = group_keys.checksum_key().checksum(b"another operation");

        assert!(matches!(
            group_keys.decrypt_operation(&encrypted.data, checksum.as_bytes()),
            Err(CryptoError::ChecksumMismatch)
        ));
        // The checksum is computed with the checksum key, not the encryption key.
        let checksum = keys(2).checksum_key().checksum(b"operation data");
        assert!(matches!(
            group_keys.decrypt_operation(&encrypted.data, checksum.as_bytes()),
            Err(CryptoError::ChecksumMismatch)
        ));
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
