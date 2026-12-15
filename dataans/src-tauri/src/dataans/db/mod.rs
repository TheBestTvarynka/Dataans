pub mod model;
pub mod sqlite;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use thiserror::Error;
use time::OffsetDateTime;
use uuid::Uuid;

pub use self::model::*;

#[derive(Error, Debug)]
pub enum DbError {
    #[error("sqlx error: {0:?}")]
    SqlxError(#[from] sqlx::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("sync device group {0} is not loaded")]
    UnknownGroup(Uuid),

    #[error("operation belongs to the group {actual}, but the group {expected} is expected")]
    GroupMismatch { expected: Uuid, actual: Uuid },
}

/// Space changes.
///
/// Every change is recorded as a separate operation.
#[derive(Debug, Default, Clone, Copy)]
pub struct SpaceUpdate<'a> {
    /// New space name and deletion status ([Operation::UpdateSpace]).
    pub space: Option<&'a Space>,
    /// Space id and a new space avatar id ([Operation::SetSpaceAvatar]).
    ///
    /// `None` avatar id means the default avatar.
    pub avatar: Option<(Uuid, Option<Uuid>)>,
}

/// Note changes.
///
/// Every change is recorded as a separate operation.
#[derive(Debug, Clone, Copy)]
pub struct NoteUpdate<'a> {
    pub note_id: Uuid,
    /// New note text and deletion status ([Operation::UpdateNote]).
    pub note: Option<&'a Note>,
    /// Files to attach to the note ([Operation::AddNoteFile]).
    pub added_files: &'a [Uuid],
    /// Files to remove from the note ([Operation::RemoveNoteFile]).
    pub removed_files: &'a [Uuid],
}

/// Note file relation.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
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
    pub spaces_with_default_avatar: Vec<Uuid>,
    /// Notes that had one of the purged files attached.
    pub updated_notes: Vec<Uuid>,
}

// TODO: split into separate traits (see the `web-server` crate).
pub trait Db: Send + Sync {
    async fn groups(&self) -> Result<Vec<Group>, DbError>;
    async fn group_by_id(&self, group_id: Uuid) -> Result<Group, DbError>;
    /// Creates the group.
    ///
    /// The group is the root entity, so its creation is not recorded as an operation.
    async fn create_group(&self, group: &Group) -> Result<(), DbError>;
    /// Removes the group and all its data (spaces, notes, files, operations) from the local database.
    ///
    /// The group removal is not recorded as an operation: the device simply leaves the group.
    /// Returns paths of all removed group files.
    async fn remove_group(&self, group_id: Uuid) -> Result<Vec<String>, DbError>;

    #[allow(dead_code)]
    async fn files(&self) -> Result<Vec<File>, DbError>;
    async fn file_by_id(&self, file_id: Uuid) -> Result<File, DbError>;
    /// Returns the note the file is attached to (or was attached to).
    async fn file_note(&self, file_id: Uuid) -> Result<Option<NoteFile>, DbError>;
    async fn add_file(&self, file: &File) -> Result<(), DbError>;
    async fn remove_file(&self, file_id: Uuid) -> Result<(), DbError>;
    async fn purge_file(&self, file_id: Uuid) -> Result<PurgedData, DbError>;

    async fn spaces(&self) -> Result<Vec<Space>, DbError>;
    async fn space_by_id(&self, space_id: Uuid) -> Result<Space, DbError>;
    /// Returns the space [newest note](common::space::Space::newest_note) date.
    async fn space_newest_note(&self, space_id: Uuid) -> Result<OffsetDateTime, DbError>;
    /// Returns the [newest note](common::space::Space::newest_note) date for every non-deleted space.
    async fn spaces_newest_note(&self) -> Result<HashMap<Uuid, OffsetDateTime>, DbError>;
    /// Creates the space with the default avatar.
    async fn create_space(&self, space: &Space) -> Result<(), DbError>;
    async fn remove_space(&self, space_id: Uuid) -> Result<(), DbError>;
    async fn update_space(&self, update: SpaceUpdate<'_>) -> Result<(), DbError>;
    async fn purge_space(&self, space_id: Uuid) -> Result<PurgedData, DbError>;

    async fn notes(&self) -> Result<Vec<Note>, DbError>;
    async fn space_notes(&self, space_id: Uuid) -> Result<Vec<Note>, DbError>;
    async fn note_by_id(&self, note_id: Uuid) -> Result<Note, DbError>;
    /// Creates the note and attaches files to it.
    async fn create_note(&self, note: &Note, files: &[Uuid]) -> Result<(), DbError>;
    async fn remove_note(&self, note_id: Uuid) -> Result<(), DbError>;
    async fn update_note(&self, update: NoteUpdate<'_>) -> Result<(), DbError>;
    async fn purge_note(&self, note_id: Uuid) -> Result<PurgedData, DbError>;
    async fn note_files(&self, note_id: Uuid) -> Result<Vec<File>, DbError>;
}

/// DB-layer abstraction for working with user operations.
///
/// The user operation is any local database change. Every such change is used for data synchronization
/// and should be recorded.
pub trait OperationDb: Send + Sync {
    /// Returns all group operations sorted by creation time.
    async fn operations(&self, group_id: Uuid) -> Result<Vec<StoredOperation>, DbError>;

    /// Applies the remote operation to the local database.
    ///
    /// If at least one of the operation entities is purged, the operation is not applied but stored as purged.
    ///
    /// The returned [AppliedOperation] contains [DataEvent](common::event::DataEvent)s that can be sent,
    /// for example, to the frontend to inform about new local changes. There are no events when the operation loses
    /// (local one has the latest update timestamp) to the local changes.
    async fn apply_operation(
        &self,
        group_id: Uuid,
        operation: &OperationRecord<'_>,
    ) -> Result<AppliedOperation, DbError>;

    /// Stores the remote purged operation (stub): an operation without a body.
    ///
    /// The sync server already knows that the operation is purged, so it is not reported again.
    // TODO(#225): it is used by the sync algorithm.
    #[allow(dead_code)]
    async fn store_purged_operation(
        &self,
        group_id: Uuid,
        operation_id: Uuid,
        created_at: OffsetDateTime,
        checksum: &[u8],
    ) -> Result<(), DbError>;

    /// Returns ids of purged group operations that are not reported to the sync server yet.
    // TODO(#225): it is used by the sync algorithm.
    #[allow(dead_code)]
    async fn unreported_purged_operations(&self, group_id: Uuid) -> Result<Vec<Uuid>, DbError>;

    /// Marks purged operations as reported to the sync server.
    // TODO(#225): it is used by the sync algorithm.
    #[allow(dead_code)]
    async fn mark_purges_reported(&self, operation_ids: &[Uuid]) -> Result<(), DbError>;

    /// Returns all registered files in the local database.
    ///
    /// Simply talking, returns all files recorded in the local database.
    async fn files(&self) -> Result<Vec<File>, DbError>;

    /// Returns file by its id.
    async fn file_by_id(&self, file_id: Uuid) -> Result<File, DbError>;

    /// Marks the file as uploaded in the local database.
    async fn mark_file_as_uploaded(&self, file_id: Uuid) -> Result<(), DbError>;
}
