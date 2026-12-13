use derive_more::{AsRef, From, Into};
use serde::{Deserialize, Serialize};

/// HTTP header that carries the group access token.
///
/// Every request that reads or changes group data must contain this header.
pub const GROUP_TOKEN_HEADER: &str = "dataans_group_token";

#[derive(Debug, Serialize, Deserialize, AsRef, From, Copy, Clone, Into, PartialEq, Eq, Hash)]
pub struct GroupId(uuid::Uuid);

/// Hash of the group name.
///
/// The sync server never sees the group name.
#[derive(Debug, Serialize, Deserialize, AsRef, From, Clone, Into)]
pub struct GroupNameHash(Vec<u8>);

/// Group authentication key.
///
/// The key is derived from the group master key on the client side.
/// The sync server stores only its Argon2 hash.
#[derive(Serialize, Deserialize, AsRef, From, Clone, Into)]
pub struct AuthenticationKey(Vec<u8>);

impl std::fmt::Debug for AuthenticationKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AuthenticationKey(<redacted>)")
    }
}

/// Group access token.
///
/// The client sends it in the [GROUP_TOKEN_HEADER] header.
#[derive(Serialize, Deserialize, AsRef, From, Clone, Into)]
pub struct GroupToken(String);

impl std::fmt::Debug for GroupToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GroupToken(<redacted>)")
    }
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
