use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, FromRow, Serialize, Deserialize)]
pub struct Operation {
    pub id: Uuid,
    pub group_id: Uuid,
    pub created_at: OffsetDateTime,
    /// Encrypted operation body.
    ///
    /// INVARIANT: `None` if and only if the operation is purged.
    pub data: Option<Vec<u8>>,
    pub checksum: Vec<u8>,
}

#[derive(Debug, FromRow)]
pub struct Group {
    pub id: Uuid,
    /// INVARIANT: `None` if and only if the group is deleted.
    pub name_hash: Option<Vec<u8>>,
    /// Argon2 hash of the group authentication key in the PHC string format.
    ///
    /// INVARIANT: `None` if and only if the group is deleted.
    pub key_hash: Option<Vec<u8>>,
    pub is_deleted: bool,
}

/// New group data.
#[derive(Debug)]
pub struct NewGroup {
    pub id: Uuid,
    pub name_hash: Vec<u8>,
    pub key_hash: Vec<u8>,
}
