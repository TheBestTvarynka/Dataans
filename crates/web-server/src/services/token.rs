use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use secrecy::{ExposeSecret, SecretSlice, SecretString};
use time::{Duration, OffsetDateTime};
use web_api_types::{GroupId, GroupToken, GroupTokenClaims};

use crate::{Error, Result};

/// Group access token validity period.
///
/// The client requests a new token automatically when the old one is about to expire.
const GROUP_TOKEN_VALIDITY: Duration = Duration::days(7);

/// Minimal allowed group token signing key length in bytes.
const MIN_KEY_LEN: usize = 32;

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
    /// Creates the service from the hex-encoded signing key.
    pub fn from_hex(key: &SecretString) -> Result<Self> {
        // The decoding error is dropped because it contains a character of the key.
        let key = SecretSlice::from(
            hex::decode(key.expose_secret()).map_err(|_| Error::InvalidData("group token signing key hex encoding"))?,
        );

        Self::new(key.expose_secret())
    }

    /// Creates the service from the raw signing key bytes.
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
    pub fn issue(&self, group_id: GroupId) -> Result<GroupToken> {
        let now = OffsetDateTime::now_utc();
        let claims = GroupTokenClaims {
            group_id,
            iat: now.into(),
            exp: (now + GROUP_TOKEN_VALIDITY).into(),
        };

        Ok(encode(&Header::new(Algorithm::HS256), &claims, &self.encoding_key)?.into())
    }

    /// Verifies the group access token and returns the group id from it.
    ///
    /// Invalid and expired tokens are rejected.
    pub fn verify(&self, token: &GroupToken) -> Result<GroupId> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.set_required_spec_claims(&["exp", "iat"]);
        validation.leeway = 0;

        let token_data =
            decode::<GroupTokenClaims>(token.expose_secret(), &self.decoding_key, &validation).map_err(|err| {
                debug!(error = ?err, "Invalid group token");

                Error::Unauthorized("invalid or expired group token")
            })?;

        Ok(token_data.claims.group_id)
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    const KEY: &[u8] = b"0123456789abcdef0123456789abcdef";

    #[test]
    fn issued_token_is_valid() {
        let service = TokenService::new(KEY).unwrap();
        let group_id = GroupId::from(Uuid::new_v4());

        let token = service.issue(group_id).unwrap();

        assert_eq!(service.verify(&token).unwrap(), group_id);
    }

    #[test]
    fn token_signed_with_another_key_is_rejected() {
        let service = TokenService::new(KEY).unwrap();
        let another_service = TokenService::new(b"another key another key another key").unwrap();

        let token = another_service.issue(Uuid::new_v4().into()).unwrap();

        assert!(matches!(service.verify(&token), Err(Error::Unauthorized(_))));
    }

    #[test]
    fn expired_token_is_rejected() {
        let service = TokenService::new(KEY).unwrap();
        let now = OffsetDateTime::now_utc();
        let claims = GroupTokenClaims {
            group_id: Uuid::new_v4().into(),
            iat: (now - Duration::hours(2)).into(),
            exp: (now - Duration::hours(1)).into(),
        };
        let token = encode(&Header::new(Algorithm::HS256), &claims, &service.encoding_key)
            .unwrap()
            .into();

        assert!(matches!(service.verify(&token), Err(Error::Unauthorized(_))));
    }

    #[test]
    fn short_key_is_rejected() {
        assert!(TokenService::new(b"short").is_err());
    }

    #[test]
    fn hex_key_is_decoded() {
        // The hex-encoded `KEY`.
        let hex_key = SecretString::from("3031323334353637383961626364656630313233343536373839616263646566");
        let group_id = GroupId::from(Uuid::new_v4());

        let token = TokenService::from_hex(&hex_key).unwrap().issue(group_id).unwrap();

        let service = TokenService::new(KEY).unwrap();
        assert_eq!(service.verify(&token).unwrap(), group_id);
    }

    #[test]
    fn non_hex_key_is_rejected() {
        let key = SecretString::from("not a hex key, but it is longer than 64 characters: 0123456789abcdef");

        assert!(matches!(
            TokenService::from_hex(&key),
            Err(Error::InvalidData("group token signing key hex encoding"))
        ));
    }

    #[test]
    fn short_hex_key_is_rejected() {
        // 62 characters are enough for the minimal length, but the 31 decoded bytes are not.
        let key = SecretString::from("30313233343536373839616263646566303132333435363738396162636465");

        assert!(matches!(
            TokenService::from_hex(&key),
            Err(Error::InvalidData("group token signing key length"))
        ));
    }
}
