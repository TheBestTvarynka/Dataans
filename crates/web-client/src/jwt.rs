use base64ct::{Base64Unpadded, Encoding};
use serde::Deserialize;
use time::OffsetDateTime;

use crate::{ClientResult, Error};

#[derive(Deserialize)]
struct Claims {
    exp: i64,
}

/// Extracts the expiration time from the JWT without verifying it.
///
/// Only the sync server can verify the token.
/// The client needs the expiration time to avoid requests with expired tokens.
pub fn expiration_time(token: &str) -> ClientResult<OffsetDateTime> {
    let body = token
        .split('.')
        .nth(1)
        .ok_or(Error::InvalidAuthToken("JWT body is missing"))?;

    // JWTs use the URL-safe alphabet without padding, but development tokens are encoded with the standard one.
    let body = body.trim_end_matches('=').replace('-', "+").replace('_', "/");
    let payload = Base64Unpadded::decode_vec(&body).map_err(|_| Error::InvalidAuthToken("JWT body is not base64"))?;

    let claims: Claims =
        serde_json::from_slice(&payload).map_err(|_| Error::InvalidAuthToken("JWT body has no valid exp claim"))?;

    OffsetDateTime::from_unix_timestamp(claims.exp)
        .map_err(|_| Error::InvalidAuthToken("JWT exp claim is out of range"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_safe_token() {
        // {"exp":1700000000,"sub":"??>"}
        let token = "eyJhbGciOiJIUzI1NiJ9.eyJleHAiOjE3MDAwMDAwMDAsInN1YiI6Ij8_PiJ9.sig";

        assert_eq!(expiration_time(token).unwrap().unix_timestamp(), 1_700_000_000);
    }

    #[test]
    fn padded_standard_token() {
        // The `dev` authorization page encodes tokens using `btoa`.
        // {"exp":1700000000,"sub":"??>"}
        let token = "eyJhbGciOiJub25lIn0=.eyJleHAiOjE3MDAwMDAwMDAsInN1YiI6Ij8/PiJ9.dev";

        assert_eq!(expiration_time(token).unwrap().unix_timestamp(), 1_700_000_000);
    }

    #[test]
    fn malformed_tokens() {
        for token in ["", "header", "header.!!!.sig", "eyJ9.eyJzdWIiOiIxIn0.sig"] {
            assert!(
                matches!(expiration_time(token), Err(Error::InvalidAuthToken(_))),
                "{token}"
            );
        }
    }
}
