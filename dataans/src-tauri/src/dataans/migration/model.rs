//! Data model used before sync device groups were introduced.
//!
//! The model is a copy of the old one: legacy operations are stored as serialized [Operation]s.

use std::collections::HashMap;

use common::note::{FileId, Id as NoteId};
use common::space::Id as SpaceId;
use serde::Deserialize;
use sqlx::FromRow;
use time::OffsetDateTime;
use time::serde::rfc3339;
use uuid::Uuid;

/// The file name of the default space avatar.
///
/// Every space with the default avatar had its own file record with this path, but there was no real file.
const DEFAULT_AVATAR_FILE_NAME: &str = "default_space_avatar.png";

#[derive(Debug, Clone, FromRow, Deserialize)]
pub struct Space {
    #[sqlx(try_from = "Uuid")]
    pub id: SpaceId,
    pub name: String,
    #[sqlx(try_from = "Uuid")]
    pub avatar_id: FileId,
    #[serde(with = "rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "rfc3339")]
    pub updated_at: OffsetDateTime,
    pub is_deleted: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Note {
    pub id: NoteId,
    pub text: String,
    #[serde(with = "rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "rfc3339")]
    pub updated_at: OffsetDateTime,
    pub space_id: SpaceId,
    pub is_deleted: bool,
}

#[derive(Debug, Clone, FromRow, Deserialize)]
pub struct File {
    #[sqlx(try_from = "Uuid")]
    pub id: FileId,
    pub name: String,
    pub path: String,
    #[serde(with = "rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "rfc3339")]
    pub updated_at: OffsetDateTime,
    pub is_deleted: bool,
}

impl File {
    /// Returns `true` if the file is the default space avatar.
    pub fn is_default_avatar(&self) -> bool {
        file_name(&self.path) == DEFAULT_AVATAR_FILE_NAME
    }
}

/// Returns the last segment of the file path.
///
/// Paths are synchronized between devices, so they can have separators of another platform.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

#[derive(Debug, Clone, Deserialize)]
pub enum Operation {
    CreateNote(Note),
    UpdateNote(Note),
    DeleteNote(NoteId),
    CreateFile(File),
    DeleteFile(FileId),
    CreateSpace(Space),
    UpdateSpace(Space),
    DeleteSpace(SpaceId),
    SetNoteFiles(NoteId, Vec<FileId>),
}

#[derive(Debug, Clone)]
pub struct OperationRecord {
    pub id: Uuid,
    pub created_at: OffsetDateTime,
    pub operation: Operation,
}

/// All legacy data needed for the migration.
#[derive(Debug, Default)]
pub struct LegacyData {
    pub spaces: HashMap<SpaceId, Space>,
    pub files: HashMap<FileId, File>,
    /// INVARIANT: Operations are sorted by creation time and id.
    pub operations: Vec<OperationRecord>,
}
