use reqwest::StatusCode;
use reqwest::header::InvalidHeaderValue;
use thiserror::Error;
use time::OffsetDateTime;
use web_api_types::{GroupId, OperationId};

/// Sync server API client error.
#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid sync server URL")]
    Url(#[from] url::ParseError),

    #[error("HTTP request failed")]
    Http(#[from] reqwest::Error),

    #[error("invalid authentication token: {0}")]
    InvalidAuthToken(&'static str),

    #[error("authentication token cannot be used as a header value")]
    InvalidAuthTokenHeader(#[from] InvalidHeaderValue),

    /// The Cloudflare Access token has expired.
    ///
    /// The user must sign in again to obtain a new one.
    #[error("authentication token expired at {0}")]
    AuthTokenExpired(OffsetDateTime),

    /// The sync server responded with an unsuccessful status code.
    #[error("sync server responded with {status}: {message}")]
    Api { status: StatusCode, message: String },

    /// The group credentials belong to another group.
    ///
    /// It happens when the group was deleted and another group was registered with the same name and password.
    /// Encryption or decryption failed.
    ///
    /// Decryption fails when the data is altered or encrypted with another key.
    #[error("cryptography error")]
    Crypto(#[from] dataans_crypto::CryptoError),

    /// The decrypted operation does not match its checksum.
    #[error("operation {0:?} checksum mismatch")]
    ChecksumMismatch(OperationId),

    #[error("group credentials belong to group {actual:?} instead of {expected:?}")]
    GroupMismatch { expected: GroupId, actual: GroupId },
}

impl Error {
    /// Returns the status code of the unsuccessful sync server response.
    pub fn status(&self) -> Option<StatusCode> {
        match self {
            Error::Api { status, .. } => Some(*status),
            Error::Http(err) => err.status(),
            _ => None,
        }
    }
}

pub type ClientResult<T> = Result<T, Error>;
