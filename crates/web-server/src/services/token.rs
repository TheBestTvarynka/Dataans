use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;
use web_api_types::GroupToken;

use crate::{Error, Result};

/// Group access token validity period.
///
/// The client requests a new token automatically when the old one expires.
const GROUP_TOKEN_VALIDITY: Duration = Duration::hours(24);

/// Minimal allowed group token signing key length in bytes.
const MIN_KEY_LEN: usize = 32;

#[derive(Debug, Serialize, Deserialize)]
struct GroupTokenClaims {
    group_id: Uuid,
    iat: i64,
    exp: i64,
}

/// Issues and verifies group access tokens.
///
/// The group access token is a JWT signed with the server key using HMAC-SHA256.
/// Read more: [Sync Device Groups][1], section "Access model".
///
/// [1]: ../../../../doc/sync_groups.md#access-model
#[derive(Clone)]
pub struct TokenService {
    encoding_key: EncodingKey,
    decoding_key: DecodingKey,
}

impl TokenService {
    pub fn new(key: &[u8]) -> Result<Self> {
        if key.len() < MIN_KEY_LEN {
            return Err(Error::InvalidData("group token signing key length"));
        }

        Ok(Self {
            encoding_key: EncodingKey::from_secret(key)?,
            decoding_key: DecodingKey::from_secret(key)?,
        })
    }

    /// Issues a new group access token.
    pub fn issue(&self, group_id: Uuid) -> Result<GroupToken> {
        let now = OffsetDateTime::now_utc();
        let claims = GroupTokenClaims {
            group_id,
            iat: now.unix_timestamp(),
            exp: (now + GROUP_TOKEN_VALIDITY).unix_timestamp(),
        };

        Ok(encode(&Header::new(Algorithm::HS256), &claims, &self.encoding_key)?.into())
    }

    /// Verifies the group access token and returns the group id from it.
    ///
    /// Invalid and expired tokens are rejected.
    pub fn verify(&self, token: &str) -> Result<Uuid> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.set_required_spec_claims(&["exp", "iat"]);
        validation.leeway = 0;

        let token_data = decode::<GroupTokenClaims>(token, &self.decoding_key, &validation).map_err(|err| {
            debug!(error = ?err, "Invalid group token");

            Error::Unauthorized("invalid or expired group token")
        })?;

        Ok(token_data.claims.group_id)
    }
}

#[cfg(test)]
mod tests {
    use secrecy::ExposeSecret;

    use super::*;

    const KEY: &[u8] = b"0123456789abcdef0123456789abcdef";

    #[test]
    fn issued_token_is_valid() {
        let service = TokenService::new(KEY).unwrap();
        let group_id = Uuid::new_v4();

        let token = service.issue(group_id).unwrap();

        assert_eq!(service.verify(token.expose_secret()).unwrap(), group_id);
    }

    #[test]
    fn token_signed_with_another_key_is_rejected() {
        let service = TokenService::new(KEY).unwrap();
        let another_service = TokenService::new(b"another key another key another key").unwrap();

        let token = another_service.issue(Uuid::new_v4()).unwrap();

        assert!(matches!(
            service.verify(token.expose_secret()),
            Err(Error::Unauthorized(_))
        ));
    }

    #[test]
    fn expired_token_is_rejected() {
        let service = TokenService::new(KEY).unwrap();
        let now = OffsetDateTime::now_utc();
        let claims = GroupTokenClaims {
            group_id: Uuid::new_v4(),
            iat: (now - Duration::hours(2)).unix_timestamp(),
            exp: (now - Duration::hours(1)).unix_timestamp(),
        };
        let token = encode(&Header::new(Algorithm::HS256), &claims, &service.encoding_key).unwrap();

        assert!(matches!(service.verify(&token), Err(Error::Unauthorized(_))));
    }

    #[test]
    fn short_key_is_rejected() {
        assert!(TokenService::new(b"short").is_err());
    }
}
