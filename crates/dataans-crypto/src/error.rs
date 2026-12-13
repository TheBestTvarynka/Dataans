use thiserror::Error;

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("invalid key length: expected {expected} bytes but got {actual}")]
    InvalidKeyLength { expected: usize, actual: usize },

    #[error("failed to encrypt data: {0}")]
    Encryption(&'static str),

    /// The data is altered or encrypted with another key.
    #[error("failed to decrypt data: {0}")]
    Decryption(&'static str),
}

pub type CryptoResult<T> = Result<T, CryptoError>;
