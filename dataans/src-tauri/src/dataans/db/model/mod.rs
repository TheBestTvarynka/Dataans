mod operation;

use common::note::Id as NoteId;
use common::space::Id as SpaceId;
use dataans_crypto::MasterKey;
pub use operation::{
    AppliedOperation, Operation, OperationLogger, OperationRecord, OperationRecordOwned, StoredOperation,
};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row};
use time::OffsetDateTime;
use time::serde::rfc3339;
use uuid::Uuid;

use crate::dataans::sync::{Hash, Hasher};

/// Sync device group.
///
/// Read more: [Sync Device Groups][1], section "Sync Device Group".
///
/// [1]: ../../../../../doc/sync_groups.md#sync-device-group
#[derive(Debug, Clone)]
pub struct Group {
    pub id: Uuid,
    pub name: String,
    /// The group master key derived from the group name and password.
    ///
    /// All other group keys are derived from it.
    pub master_key: MasterKey,
    pub created_at: OffsetDateTime,
}

impl FromRow<'_, SqliteRow> for Group {
    fn from_row(row: &SqliteRow) -> Result<Self, sqlx::Error> {
        let master_key: Vec<u8> = row.try_get("master_key")?;

        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            master_key: MasterKey::from_slice(&master_key).map_err(|error| sqlx::Error::ColumnDecode {
                index: "master_key".to_owned(),
                source: Box::new(error),
            })?,
            created_at: row.try_get("created_at")?,
        })
    }
}

/// Space.
///
/// The space avatar is not a part of the serialized space, because it is changed only by the
/// [Operation::SetSpaceAvatar] operation.
/// So, the [Operation::CreateSpace] operation always creates a space with the default avatar,
/// and the [Operation::UpdateSpace] operation never changes the space avatar.
#[derive(Debug, FromRow, PartialEq, Eq, Serialize, Deserialize, Clone)]
pub struct Space {
    pub id: Uuid,
    pub group_id: Uuid,
    pub name: String,
    /// Space avatar file id.
    ///
    /// `None` means the default avatar. The default avatar is not a file.
    #[serde(skip)]
    pub avatar_id: Option<Uuid>,
    #[serde(with = "rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "rfc3339")]
    pub updated_at: OffsetDateTime,
    pub is_deleted: bool,
}

impl Space {
    pub fn new(
        id: Uuid,
        group_id: Uuid,
        name: String,
        avatar_id: Option<Uuid>,
        created_at: OffsetDateTime,
        updated_at: OffsetDateTime,
    ) -> Self {
        Self {
            id,
            group_id,
            name,
            avatar_id,
            created_at,
            updated_at,
            is_deleted: false,
        }
    }
}

impl Hash for Space {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
        self.group_id.hash(state);
        self.name.hash(state);
        self.created_at.hash(state);
        self.updated_at.hash(state);
        self.is_deleted.hash(state);
    }
}

#[derive(Debug, FromRow, PartialEq, Eq, Serialize, Deserialize, Clone)]
pub struct Note {
    pub id: Uuid,
    pub text: String,
    #[serde(with = "rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "rfc3339")]
    pub updated_at: OffsetDateTime,
    pub space_id: Uuid,
    pub is_deleted: bool,
}

impl Hash for Note {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
        self.text.hash(state);
        self.created_at.hash(state);
        self.updated_at.hash(state);
        self.space_id.hash(state);
        self.is_deleted.hash(state);
    }
}

impl Note {
    pub fn new(id: Uuid, text: String, created_at: OffsetDateTime, updated_at: OffsetDateTime, space_id: Uuid) -> Self {
        Self {
            id,
            text,
            created_at,
            updated_at,
            space_id,
            is_deleted: false,
        }
    }
}

#[derive(Debug, FromRow, PartialEq, Eq, Serialize, Deserialize, Clone)]
pub struct File {
    pub id: Uuid,
    /// The space the file belongs to.
    pub space_id: Uuid,
    pub name: String,
    pub path: String,
    #[serde(with = "rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "rfc3339")]
    pub updated_at: OffsetDateTime,
    pub is_deleted: bool,
    #[serde(skip)]
    pub is_uploaded: bool,
}

impl Hash for File {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
        self.space_id.hash(state);
        self.name.hash(state);
        self.path.hash(state);
        self.created_at.hash(state);
        self.updated_at.hash(state);
        self.is_deleted.hash(state);
    }
}

impl File {
    pub fn new(
        id: Uuid,
        space_id: Uuid,
        name: String,
        path: String,
        created_at: OffsetDateTime,
        updated_at: OffsetDateTime,
    ) -> Self {
        Self {
            id,
            space_id,
            name,
            path,
            created_at,
            updated_at,
            is_deleted: false,
            is_uploaded: false,
        }
    }
}

/// Note file relation.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct NoteFile {
    pub note_id: Uuid,
    pub file_id: Uuid,
    /// The file was removed from the note. Such a file is never reattached.
    pub is_removed: bool,
}

/// Data removed from the local database by purging.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PurgedData {
    /// Removed files.
    ///
    /// The caller must remove them from the file system.
    pub files: Vec<File>,
    /// Spaces that used one of the purged files as an avatar. They have the default avatar now.
    pub spaces_with_default_avatar: Vec<SpaceId>,
    /// Notes that had one of the purged files attached.
    pub updated_notes: Vec<NoteId>,
}
