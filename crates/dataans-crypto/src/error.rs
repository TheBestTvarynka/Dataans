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

    #[error("invalid operation checksum length: {0} bytes")]
    InvalidChecksumLength(usize),

    /// The operation body does not match its checksum.
    #[error("operation checksum mismatch")]
    ChecksumMismatch,
}

pub type CryptoResult<T> = Result<T, CryptoError>;
