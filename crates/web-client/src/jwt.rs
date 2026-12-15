use base64ct::{Base64Unpadded, Encoding};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use time::OffsetDateTime;
use web_api_types::GroupTokenClaims;

use crate::{ClientResult, Error};

/// Cloudflare Access token claims needed by the client.
///
/// The token is issued by Cloudflare, so its claims are not defined in `web-api-types`.
#[derive(Deserialize)]
struct CloudflareClaims {
    exp: i64,
}

/// Extracts the expiration time from the Cloudflare Access token without verifying it.
///
/// Only Cloudflare Access can verify the token.
/// The client needs the expiration time to avoid requests with expired tokens.
pub fn expiration_time(token: &str) -> ClientResult<OffsetDateTime> {
    let claims: CloudflareClaims = payload(token)?;

    OffsetDateTime::from_unix_timestamp(claims.exp)
        .map_err(|_| Error::InvalidAuthToken("JWT exp claim is out of range"))
}

/// Extracts the group token claims without verifying them.
///
/// Only the sync server can verify the token.
pub fn group_token_claims(token: &str) -> ClientResult<GroupTokenClaims> {
    payload(token)
}

fn payload<T: DeserializeOwned>(token: &str) -> ClientResult<T> {
    let body = token
        .split('.')
        .nth(1)
        .ok_or(Error::InvalidAuthToken("JWT body is missing"))?;

    // JWTs use the URL-safe alphabet without padding, but development tokens are encoded with the standard one.
    let body = body.trim_end_matches('=').replace('-', "+").replace('_', "/");
    let payload = Base64Unpadded::decode_vec(&body).map_err(|_| Error::InvalidAuthToken("JWT body is not base64"))?;

    serde_json::from_slice(&payload).map_err(|_| Error::InvalidAuthToken("JWT body has invalid claims"))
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
    fn group_token() {
        // {"groupId":"67e55044-10b1-426f-9247-bb680e5fe0c8","iat":1700000000,"exp":1700000001}
        let token = "e30.eyJncm91cElkIjoiNjdlNTUwNDQtMTBiMS00MjZmLTkyNDctYmI2ODBlNWZlMGM4IiwiaWF0IjoxNzAwMDAwMDAwLCJleHAiOjE3MDAwMDAwMDF9.sig";

        let claims = group_token_claims(token).unwrap();

        assert_eq!(OffsetDateTime::from(claims.exp).unix_timestamp(), 1_700_000_001);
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
