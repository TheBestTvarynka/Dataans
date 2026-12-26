use std::fmt;

use derive_more::{AsRef, From, Into};
use secrecy::{ExposeSecret, SecretSlice, SecretString};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use time::OffsetDateTime;

/// HTTP header that carries the group access token.
///
/// Every request that reads or changes group data must contain this header.
pub const GROUP_TOKEN_HEADER: &str = "dataans_group_token";

#[derive(Debug, Serialize, Deserialize, AsRef, From, Copy, Clone, Into, PartialEq, Eq, Hash)]
pub struct GroupId(uuid::Uuid);

impl fmt::Display for GroupId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Hash of the group name.
///
/// The sync server never sees the group name.
#[derive(Debug, Serialize, Deserialize, AsRef, From, Clone, Into)]
pub struct GroupNameHash(Vec<u8>);

/// Group authentication key.
///
/// The key is derived from the group master key on the client side.
/// The sync server stores only its Argon2 hash.
/// The key is zeroized on drop and redacted in `Debug` output.
#[derive(Debug, Clone)]
pub struct AuthenticationKey(SecretSlice<u8>);

impl From<Vec<u8>> for AuthenticationKey {
    fn from(key: Vec<u8>) -> Self {
        Self(key.into())
    }
}

impl From<SecretSlice<u8>> for AuthenticationKey {
    fn from(key: SecretSlice<u8>) -> Self {
        Self(key)
    }
}

impl ExposeSecret<[u8]> for AuthenticationKey {
    fn expose_secret(&self) -> &[u8] {
        self.0.expose_secret()
    }
}

impl Serialize for AuthenticationKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.expose_secret().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for AuthenticationKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::<u8>::deserialize(deserializer).map(Self::from)
    }
}

/// Group access token.
///
/// The client sends it in the [GROUP_TOKEN_HEADER] header.
/// The token is zeroized on drop and redacted in `Debug` output.
#[derive(Debug, Clone)]
pub struct GroupToken(SecretString);

impl From<String> for GroupToken {
    fn from(token: String) -> Self {
        Self(token.into())
    }
}

impl ExposeSecret<str> for GroupToken {
    fn expose_secret(&self) -> &str {
        self.0.expose_secret()
    }
}

impl Serialize for GroupToken {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.expose_secret().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for GroupToken {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::from)
    }
}

/// JWT timestamp (`NumericDate`): seconds since the Unix epoch.
///
/// JWT claims must use the numeric format instead of RFC 3339 ([RFC 7519][1], section "NumericDate").
///
/// [1]: https://www.rfc-editor.org/rfc/rfc7519#section-2
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, AsRef, From, Into)]
pub struct TokenTimestamp(#[serde(with = "time::serde::timestamp")] OffsetDateTime);

/// Group access token claims.
///
/// The sync server signs them with HMAC-SHA256.
/// The client reads them without verification to know when the token expires.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupTokenClaims {
    pub group_id: GroupId,
    /// Issued at.
    pub iat: TokenTimestamp,
    /// Expiration time.
    pub exp: TokenTimestamp,
}

/// Group registration request.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateGroup {
    pub id: GroupId,
    pub name_hash: GroupNameHash,
    pub authentication_key: AuthenticationKey,
}

/// Group access token request.
///
/// The device knows only the group name and password when it joins the group, so the group is looked up by its name hash.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthenticateGroup {
    pub name_hash: GroupNameHash,
    pub authentication_key: AuthenticationKey,
}

/// Group access info returned after group creation or authentication.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupAccess {
    pub id: GroupId,
    pub token: GroupToken,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_serialization() {
        let key = AuthenticationKey::from(vec![1, 2, 3]);
        let token = GroupToken::from(String::from("token"));

        assert_eq!(serde_json::to_string(&key).unwrap(), "[1,2,3]");
        assert_eq!(serde_json::to_string(&token).unwrap(), r#""token""#);
        assert_eq!(
            serde_json::from_str::<AuthenticationKey>("[1,2,3]")
                .unwrap()
                .expose_secret(),
            [1, 2, 3]
        );
        assert_eq!(
            serde_json::from_str::<GroupToken>(r#""token""#)
                .unwrap()
                .expose_secret(),
            "token"
        );
    }

    #[test]
    fn secrets_are_not_printed() {
        let key = format!("{:?}", AuthenticationKey::from(vec![42, 43]));
        let token = format!("{:?}", GroupToken::from(String::from("secret-token")));

        assert!(!key.contains("42") && key.contains("REDACTED"));
        assert!(!token.contains("secret-token") && token.contains("REDACTED"));
    }
}
