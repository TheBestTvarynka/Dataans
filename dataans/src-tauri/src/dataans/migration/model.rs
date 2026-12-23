//! Data model used before sync device groups were introduced.
//!
//! The model is a copy of the old one: legacy operations are stored as serialized [Operation]s.

use std::collections::HashMap;

use serde::Deserialize;
use sqlx::{FromRow, SqliteConnection};
use time::OffsetDateTime;
use time::serde::rfc3339;
use uuid::Uuid;

use crate::dataans::db::DbError;

/// The file name of the default space avatar.
///
/// Every space with the default avatar had its own file record with this path, but there was no real file.
const DEFAULT_AVATAR_FILE_NAME: &str = "default_space_avatar.png";

#[derive(Debug, Clone, FromRow, Deserialize)]
pub struct Space {
    pub id: Uuid,
    pub name: String,
    pub avatar_id: Uuid,
    #[serde(with = "rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "rfc3339")]
    pub updated_at: OffsetDateTime,
    pub is_deleted: bool,
}

#[derive(Debug, Clone, Deserialize)]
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

#[derive(Debug, Clone, FromRow, Deserialize)]
pub struct File {
    pub id: Uuid,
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
    DeleteNote(Uuid),
    CreateFile(File),
    DeleteFile(Uuid),
    CreateSpace(Space),
    UpdateSpace(Space),
    DeleteSpace(Uuid),
    SetNoteFiles(Uuid, Vec<Uuid>),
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
    pub spaces: HashMap<Uuid, Space>,
    pub files: HashMap<Uuid, File>,
    /// INVARIANT: Operations are sorted by creation time and id.
    pub operations: Vec<OperationRecord>,
}

impl LegacyData {
    pub async fn load(connection: &mut SqliteConnection) -> Result<Self, DbError> {
        let spaces: Vec<Space> =
            sqlx::query_as("SELECT id, name, avatar_id, created_at, updated_at, is_deleted FROM legacy_spaces")
                .fetch_all(&mut *connection)
                .await?;
        let files: Vec<File> =
            sqlx::query_as("SELECT id, name, path, created_at, updated_at, is_deleted FROM legacy_files")
                .fetch_all(&mut *connection)
                .await?;
        let operations: Vec<(Uuid, OffsetDateTime, String)> =
            sqlx::query_as("SELECT id, created_at, operation FROM legacy_operations")
                .fetch_all(&mut *connection)
                .await?;

        let mut operations = operations
            .into_iter()
            .map(|(id, created_at, operation)| {
                Ok(OperationRecord {
                    id,
                    created_at,
                    operation: serde_json::from_str(&operation)?,
                })
            })
            .collect::<Result<Vec<_>, DbError>>()?;
        operations.sort_by_key(|operation| (operation.created_at, operation.id));

        Ok(Self {
            spaces: spaces.into_iter().map(|space| (space.id, space)).collect(),
            files: files.into_iter().map(|file| (file.id, file)).collect(),
            operations,
        })
    }
}
