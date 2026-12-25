use aes_gcm::aead::{Aead, Generate};
use aes_gcm::{AeadCore, Aes256Gcm, KeyInit, KeySizeUser, Nonce};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use secrecy::{ExposeSecret, SecretBox, SecretString};
use sha2::digest::OutputSizeUser;
use sha2::digest::typenum::Unsigned;
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, Zeroizing};

use crate::{CryptoError, CryptoResult};

/// Length of the master key and the authentication key in bytes.
pub const KEY_LEN: usize = 32;

/// AES-256-GCM key.
type CipherKey = aes_gcm::Key<Aes256Gcm>;

/// HMAC-SHA256 key.
///
/// INVARIANT: The key has the SHA-256 block size (64 bytes), so HMAC uses it as is, without hashing or padding.
type MacKey = hmac::digest::Key<Hmac<Sha256>>;

/// PBKDF2 iteration count for the master key derivation.
const PBKDF2_ITERATIONS: u32 = 1_200_000;

/// AES-GCM 96-bit (12-byte) nonce length.
pub(crate) const NONCE_LEN: usize = <Aes256Gcm as AeadCore>::NonceSize::USIZE;

/// AES-GCM 128-bit (16-byte) authentication tag length.
pub(crate) const TAG_LEN: usize = <Aes256Gcm as AeadCore>::TagSize::USIZE;

/// HMAC-SHA256 output length.
pub(crate) const HMAC_LEN: usize = <Hmac<Sha256> as OutputSizeUser>::OutputSize::USIZE;

/// SHA-256 hash value.
pub type Sha256Hash = sha2::digest::Output<Sha256>;

/// HMAC-SHA256 value.
pub type HmacSha256 = sha2::digest::Output<Hmac<Sha256>>;

const AUTHENTICATION_KEY_INFO: &[u8] = b"dataans-auth";
const ENCRYPTION_KEY_INFO: &[u8] = b"dataans-encryption";
const CHECKSUM_KEY_INFO: &[u8] = b"dataans-checksum";
const ENCRYPTION_CIPHER_KEY_INFO: &[u8] = b"dataans-encryption-aes-256-gcm";
const ENCRYPTION_MAC_KEY_INFO: &[u8] = b"dataans-encryption-hmac-sha256";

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

pub(crate) use secret_key;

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

impl MasterKey {
    /// Derives the master key from the group name and password.
    ///
    /// The derivation is intentionally slow (PBKDF2 with 1 200 000 iterations).
    /// Run it outside of the async runtime threads.
    pub fn derive(group_name: &str, group_password: &SecretString) -> Self {
        let password: Zeroizing<Sha256Hash> = Zeroizing::new(Sha256::digest(group_password.expose_secret().as_bytes()));
        let salt = Sha256::digest(group_name.as_bytes());

        Self::init_with(|key| pbkdf2::pbkdf2_hmac::<Sha256>(password.as_ref(), &salt, PBKDF2_ITERATIONS, key))
    }
}

/// Group data encryption key.
///
/// Under the hood, it consists of two keys derived from the encryption key material on creation:
///
/// * The AES-256-GCM key encrypts the data.
/// * The HMAC-SHA256 key authenticates the encrypted data (encrypt-then-MAC).
///
/// ```text
/// cipher_key  = hkdf::<Sha256>(encryption_key, "dataans-encryption-aes-256-gcm") (32 bytes)
/// mac_key     = hkdf::<Sha256>(encryption_key, "dataans-encryption-hmac-sha256") (64 bytes)
///
/// encrypted   = nonce (12 bytes) | AES-256-GCM(cipher_key, nonce, data) | tag (16 bytes)
/// cipher_text = encrypted | HMAC-SHA256(mac_key, encrypted) (32 bytes)
/// ```
///
/// The key never leaves the device.
#[derive(Debug)]
pub struct EncryptionKey {
    cipher_key: SecretBox<CipherKey>,
    mac_key: SecretBox<MacKey>,
}

impl EncryptionKey {
    /// Derives the internal keys from the encryption key material.
    fn derive(key: &[u8; KEY_LEN]) -> Self {
        let hkdf = Hkdf::<Sha256>::new(None, key);

        Self {
            cipher_key: expand(&hkdf, ENCRYPTION_CIPHER_KEY_INFO),
            mac_key: expand(&hkdf, ENCRYPTION_MAC_KEY_INFO),
        }
    }

    /// Creates the key from the encryption key material.
    pub fn from_slice(key: &[u8]) -> CryptoResult<Self> {
        let key: &[u8; KEY_LEN] = key.try_into().map_err(|_| CryptoError::InvalidKeyLength {
            expected: KEY_LEN,
            actual: key.len(),
        })?;

        Ok(Self::derive(key))
    }

    /// Encrypts the data: AES-256-GCM, then HMAC-SHA256 over the encrypted data.
    ///
    /// Returns `nonce | cipher text | tag | HMAC`.
    pub fn encrypt(&self, data: &[u8]) -> CryptoResult<Vec<u8>> {
        let nonce = Nonce::try_generate().map_err(|_| CryptoError::Encryption("failed to generate nonce"))?;

        let encrypted = self
            .cipher()
            .encrypt(&nonce, data)
            .map_err(|_| CryptoError::Encryption("AES-GCM encryption failed"))?;

        let mut result = Vec::with_capacity(NONCE_LEN + encrypted.len() + HMAC_LEN);
        result.extend_from_slice(&nonce);
        result.extend_from_slice(&encrypted);

        let mut mac = hmac(self.mac_key.expose_secret());
        mac.update(&result);
        result.extend_from_slice(&mac.finalize().into_bytes());

        Ok(result)
    }

    /// Decrypts the data encrypted with [EncryptionKey::encrypt].
    ///
    /// The HMAC is verified (in constant time) before the decryption.
    pub fn decrypt(&self, data: &[u8]) -> CryptoResult<Vec<u8>> {
        if data.len() < NONCE_LEN + TAG_LEN + HMAC_LEN {
            return Err(CryptoError::Decryption("encrypted data is too short"));
        }

        let (encrypted, checksum) = data.split_at(data.len() - HMAC_LEN);

        let mut mac = hmac(self.mac_key.expose_secret());
        mac.update(encrypted);
        mac.verify_slice(checksum)
            .map_err(|_| CryptoError::Decryption("HMAC-SHA256 checksum mismatch"))?;

        let (nonce, cipher_text) = encrypted.split_at(NONCE_LEN);
        let nonce = Nonce::try_from(nonce).expect("nonce length is checked above");

        self.cipher()
            .decrypt(&nonce, cipher_text)
            .map_err(|_| CryptoError::Decryption("AES-GCM decryption failed"))
    }

    fn cipher(&self) -> Aes256Gcm {
        Aes256Gcm::new(self.cipher_key.expose_secret())
    }
}

impl Clone for EncryptionKey {
    fn clone(&self) -> Self {
        Self {
            cipher_key: copy(&self.cipher_key),
            mac_key: copy(&self.mac_key),
        }
    }
}

/// Operation checksum key (HMAC-SHA256 key).
#[derive(Debug)]
pub struct ChecksumKey(SecretBox<MacKey>);

impl ChecksumKey {
    /// Creates the key from its bytes.
    pub fn from_slice(key: &[u8]) -> CryptoResult<Self> {
        let key: &MacKey = key.try_into().map_err(|_| CryptoError::InvalidKeyLength {
            expected: <Hmac<Sha256> as KeySizeUser>::KeySize::USIZE,
            actual: key.len(),
        })?;

        Ok(Self(SecretBox::init_with_mut(|bytes: &mut MacKey| {
            bytes.copy_from_slice(key)
        })))
    }

    /// Computes the operation checksum.
    ///
    /// `operation` is the unencrypted operation body.
    pub fn checksum(&self, operation: &[u8]) -> PlaintextChecksum {
        let mut mac = hmac(self.0.expose_secret());
        mac.update(operation);

        PlaintextChecksum(mac.finalize().into_bytes())
    }

    /// Verifies the operation checksum in constant time.
    pub fn verify(&self, operation: &[u8], checksum: &[u8]) -> CryptoResult<()> {
        let mut mac = hmac(self.0.expose_secret());
        mac.update(operation);

        mac.verify_slice(checksum).map_err(|_| CryptoError::ChecksumMismatch)
    }
}

impl Clone for ChecksumKey {
    fn clone(&self) -> Self {
        Self(copy(&self.0))
    }
}

impl ExposeSecret<MacKey> for ChecksumKey {
    fn expose_secret(&self) -> &MacKey {
        self.0.expose_secret()
    }
}

/// SHA-256 hash of the group name.
///
/// The sync server never sees the group name, only its hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GroupNameHash(Sha256Hash);

impl GroupNameHash {
    pub fn new(group_name: &str) -> Self {
        Self(Sha256::digest(group_name.as_bytes()))
    }

    pub fn as_bytes(&self) -> &Sha256Hash {
        &self.0
    }
}

/// Operation checksum: HMAC-SHA256 of the unencrypted operation body with the [ChecksumKey].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlaintextChecksum(HmacSha256);

impl PlaintextChecksum {
    pub fn as_bytes(&self) -> &HmacSha256 {
        &self.0
    }
}

impl TryFrom<&[u8]> for PlaintextChecksum {
    type Error = CryptoError;

    fn try_from(checksum: &[u8]) -> CryptoResult<Self> {
        checksum
            .try_into()
            .map(Self)
            .map_err(|_| CryptoError::InvalidChecksumLength(checksum.len()))
    }
}

/// Encrypted data with its checksum.
#[derive(Debug, Clone)]
pub struct EncryptedData {
    /// Data encrypted with the [EncryptionKey] (see [EncryptionKey::encrypt]).
    pub cipher_text: Vec<u8>,
    /// Checksum over the **unencrypted** data computed with the [ChecksumKey].
    ///
    /// Every encryption produces different bytes (the nonce is random), but the checksum stays the same for the same data.
    pub checksum: PlaintextChecksum,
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
    /// Derives group keys from the master key.
    ///
    /// The group name is needed for the group name hash: the master key cannot be converted back to the group name.
    pub fn from_master_key(group_name: &str, master_key: &MasterKey) -> Self {
        let hkdf = Hkdf::<Sha256>::new(None, master_key.expose_secret());
        let expand_into = |info: &[u8], key: &mut [u8; KEY_LEN]| {
            hkdf.expand(info, key)
                .expect("32 bytes is a valid HKDF-SHA256 output length");
        };

        Self {
            name_hash: GroupNameHash::new(group_name),
            authentication_key: AuthenticationKey::init_with(|key| expand_into(AUTHENTICATION_KEY_INFO, key)),
            encryption_key: {
                let mut key = Zeroizing::new([0; KEY_LEN]);
                expand_into(ENCRYPTION_KEY_INFO, &mut key);

                EncryptionKey::derive(&key)
            },
            checksum_key: ChecksumKey(expand(&hkdf, CHECKSUM_KEY_INFO)),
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

    /// Encrypts the data and computes the checksum over the unencrypted data.
    ///
    /// The encryption key encrypts the data, and the checksum key computes the checksum.
    pub fn encrypt(&self, data: &[u8]) -> CryptoResult<EncryptedData> {
        Ok(EncryptedData {
            cipher_text: self.encryption_key.encrypt(data)?,
            checksum: self.checksum_key.checksum(data),
        })
    }

    /// Decrypts the data and verifies the checksum over the unencrypted data.
    pub fn decrypt(&self, cipher_text: &[u8], checksum: &[u8]) -> CryptoResult<Vec<u8>> {
        let data = self.encryption_key.decrypt(cipher_text)?;
        self.checksum_key.verify(&data, checksum)?;

        Ok(data)
    }
}

fn hmac(key: &MacKey) -> Hmac<Sha256> {
    <Hmac<Sha256> as KeyInit>::new(key)
}

/// Derives a key with HKDF and puts it into the secret box in place.
fn expand<K: Zeroize + Default + AsMut<[u8]>>(hkdf: &Hkdf<Sha256>, info: &[u8]) -> SecretBox<K> {
    SecretBox::init_with_mut(|key: &mut K| {
        hkdf.expand(info, key.as_mut())
            .expect("key length is a valid HKDF-SHA256 output length");
    })
}

/// Copies the secret into a new secret box in place.
fn copy<K: Zeroize + Default + AsRef<[u8]> + AsMut<[u8]>>(secret: &SecretBox<K>) -> SecretBox<K> {
    SecretBox::init_with_mut(|key: &mut K| key.as_mut().copy_from_slice(secret.expose_secret().as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(seed: u8) -> GroupKeys {
        GroupKeys::from_master_key("work", &MasterKey::from_slice(&[seed; KEY_LEN]).unwrap())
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

        // Altered HMAC.
        let mut encrypted = key.encrypt(b"operation data").unwrap();
        let last = encrypted.len() - 1;
        encrypted[last] ^= 1;
        assert!(matches!(key.decrypt(&encrypted), Err(CryptoError::Decryption(_))));
    }

    #[test]
    fn encrypt_then_mac_format() {
        let key = keys(1).encryption_key().clone();
        let data = b"operation data";

        let encrypted = key.encrypt(data).unwrap();

        assert_eq!(encrypted.len(), NONCE_LEN + data.len() + TAG_LEN + HMAC_LEN);
        let (encrypted_data, checksum) = encrypted.split_at(encrypted.len() - HMAC_LEN);
        let mut mac = hmac(key.mac_key.expose_secret());
        mac.update(encrypted_data);
        mac.verify_slice(checksum).unwrap();
    }

    #[test]
    fn derived_keys_are_different() {
        let keys = keys(1);
        let authentication_key = keys.authentication_key().expose_secret().as_slice();
        let cipher_key = keys.encryption_key().cipher_key.expose_secret().as_slice();
        let mac_key = &keys.encryption_key().mac_key.expose_secret()[..KEY_LEN];
        let checksum_key = &keys.checksum_key().expose_secret()[..KEY_LEN];

        let all = [authentication_key, cipher_key, mac_key, checksum_key];
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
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

        let encrypted = keys.encrypt(operation).unwrap();

        assert_eq!(encrypted.checksum, keys.checksum_key().checksum(operation));
        assert_eq!(
            keys.decrypt(&encrypted.cipher_text, encrypted.checksum.as_bytes())
                .unwrap(),
            operation
        );
    }

    #[test]
    fn operation_with_invalid_checksum_fails() {
        let group_keys = keys(1);
        let encrypted = group_keys.encrypt(b"operation data").unwrap();
        let checksum = group_keys.checksum_key().checksum(b"another operation");

        assert!(matches!(
            group_keys.decrypt(&encrypted.cipher_text, checksum.as_bytes()),
            Err(CryptoError::ChecksumMismatch)
        ));
        // The checksum is computed with the checksum key, not the encryption key.
        let checksum = keys(2).checksum_key().checksum(b"operation data");
        assert!(matches!(
            group_keys.decrypt(&encrypted.cipher_text, checksum.as_bytes()),
            Err(CryptoError::ChecksumMismatch)
        ));
    }

    #[test]
    fn secrets_are_not_printed() {
        let keys = keys(1);
        let debug = format!("{keys:?}");

        for key in [
            keys.authentication_key().expose_secret().as_slice(),
            keys.encryption_key().cipher_key.expose_secret().as_slice(),
            keys.encryption_key().mac_key.expose_secret().as_slice(),
            keys.checksum_key().expose_secret().as_slice(),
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
