pub mod model;
pub mod sqlite;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::Path;

use common::group::{Color, Id as GroupId};
use common::note::{FileId, Id as NoteId};
use common::space::Id as SpaceId;
use dataans_crypto::PlaintextChecksum;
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
    UnknownGroup(GroupId),

    #[error("operation belongs to the group {actual}, but the group {expected} is expected")]
    GroupMismatch { expected: GroupId, actual: GroupId },

    #[error("invalid operation checksum")]
    Checksum(#[from] dataans_crypto::CryptoError),
}

// TODO: split into separate traits (see the `web-server` crate).
//
// INVARIANT: every method that changes the local database records exactly one operation (one operation per transaction).
pub trait Db: Send + Sync {
    async fn groups(&self) -> Result<Vec<Group>, DbError>;
    async fn group_by_id(&self, group_id: GroupId) -> Result<Group, DbError>;
    /// Creates the group.
    ///
    /// The group is the root entity, so its creation is not recorded as an operation.
    async fn create_group(&self, group: &Group) -> Result<(), DbError>;
    /// Sets the group color.
    async fn set_group_color(&self, group_id: GroupId, color: &Color) -> Result<(), DbError>;
    /// Removes the group and all its data (spaces, notes, files, operations) from the local database.
    ///
    /// The group removal is not recorded as an operation: the device simply leaves the group.
    /// Returns paths of all removed group files.
    async fn remove_group(&self, group_id: GroupId) -> Result<Vec<String>, DbError>;

    #[allow(dead_code)]
    async fn files(&self) -> Result<Vec<File>, DbError>;
    async fn file_by_id(&self, file_id: FileId) -> Result<File, DbError>;
    /// Returns the file even if it is deleted.
    async fn absolute_file_by_id(&self, file_id: FileId) -> Result<File, DbError>;
    /// Returns the note the file is attached to (or was attached to).
    async fn file_note(&self, file_id: FileId) -> Result<Option<NoteFile>, DbError>;
    /// Returns non-deleted files attached to non-deleted space notes.
    async fn space_files(&self, space_id: SpaceId) -> Result<Vec<(File, NoteId)>, DbError>;
    async fn add_file(&self, file: &File) -> Result<(), DbError>;
    async fn remove_file(&self, file_id: FileId) -> Result<(), DbError>;
    async fn purge_file(&self, file_id: FileId) -> Result<PurgedData, DbError>;

    async fn spaces(&self) -> Result<Vec<Space>, DbError>;
    async fn space_by_id(&self, space_id: SpaceId) -> Result<Space, DbError>;
    /// Returns the space [newest note](common::space::Space::newest_note) date.
    async fn space_newest_note(&self, space_id: SpaceId) -> Result<OffsetDateTime, DbError>;
    /// Returns the [newest note](common::space::Space::newest_note) date for every non-deleted space.
    async fn spaces_newest_note(&self) -> Result<HashMap<SpaceId, OffsetDateTime>, DbError>;
    /// Creates the space with the default avatar.
    async fn create_space(&self, space: &Space) -> Result<(), DbError>;
    async fn remove_space(&self, space_id: SpaceId) -> Result<(), DbError>;
    /// Updates the space name. The space avatar is not changed.
    async fn update_space(&self, space: &Space) -> Result<(), DbError>;
    /// Sets the space avatar.
    ///
    /// `None` avatar id means the default avatar.
    async fn set_space_avatar(&self, space_id: SpaceId, avatar_id: Option<FileId>) -> Result<(), DbError>;
    async fn purge_space(&self, space_id: SpaceId) -> Result<PurgedData, DbError>;

    async fn notes(&self) -> Result<Vec<Note>, DbError>;
    async fn space_notes(&self, space_id: SpaceId) -> Result<Vec<Note>, DbError>;
    async fn deleted_space_notes(&self, space_id: SpaceId) -> Result<Vec<Note>, DbError>;
    async fn note_by_id(&self, note_id: NoteId) -> Result<Note, DbError>;
    /// Creates the note without files.
    async fn create_note(&self, note: &Note) -> Result<(), DbError>;
    async fn remove_note(&self, note_id: NoteId) -> Result<(), DbError>;
    /// Updates the note text. Note files are not changed.
    async fn update_note(&self, note: &Note) -> Result<(), DbError>;
    /// Attaches the file to the note.
    async fn add_note_file(&self, note_id: NoteId, file_id: FileId) -> Result<(), DbError>;
    /// Removes the file from the note.
    async fn remove_note_file(&self, note_id: NoteId, file_id: FileId) -> Result<(), DbError>;
    async fn purge_note(&self, note_id: NoteId) -> Result<PurgedData, DbError>;
    async fn note_files(&self, note_id: NoteId) -> Result<Vec<File>, DbError>;
    /// Returns files that were attached to the deleted note when it was deleted.
    async fn deleted_note_files(&self, note_id: NoteId) -> Result<Vec<File>, DbError>;
    /// Returns all operations that involve the note sorted by creation time.
    async fn note_operations(&self, note_id: NoteId) -> Result<Vec<StoredOperation>, DbError>;
}

/// DB-layer abstraction for working with user operations.
///
/// The user operation is any local database change. Every such change is used for data synchronization
/// and should be recorded.
pub trait OperationDb: Send + Sync {
    /// Returns all group operations sorted by creation time.
    async fn operations(&self, group_id: GroupId) -> Result<Vec<StoredOperation>, DbError>;

    /// Applies the remote operation to the local database.
    ///
    /// The operation payload and checksum are stored as received from the sync server.
    /// If at least one of the operation entities is purged, the operation is not applied but stored as purged.
    ///
    /// The returned [AppliedOperation] contains [DataEvent](common::event::DataEvent)s that can be sent,
    /// for example, to the frontend to inform about new local changes. There are no events when the operation loses
    /// (local one has the latest update timestamp) to the local changes.
    /// Event files have absolute paths in the `files_path` directory.
    async fn apply_operation(
        &self,
        group_id: GroupId,
        operation: &RemoteOperation,
        files_path: &Path,
    ) -> Result<AppliedOperation, DbError>;

    /// Stores the remote purged operation (stub): an operation without a body.
    ///
    /// If the operation exists locally, its body is wiped out.
    /// The sync server already knows that the operation is purged, so it is not reported again.
    async fn store_purged_operation(
        &self,
        group_id: GroupId,
        operation_id: Uuid,
        created_at: OffsetDateTime,
        checksum: &PlaintextChecksum,
    ) -> Result<(), DbError>;

    /// Marks purged operations as reported to the sync server.
    async fn mark_purges_reported(&self, operation_ids: &[Uuid]) -> Result<(), DbError>;

    /// Returns non-deleted files of the group spaces.
    async fn group_files(&self, group_id: GroupId) -> Result<Vec<File>, DbError>;

    /// Returns ids of purged group files that are not deleted from the sync server yet.
    async fn purged_files(&self, group_id: GroupId) -> Result<Vec<FileId>, DbError>;

    /// Forgets purged files: they are deleted from the sync server.
    async fn forget_purged_files(&self, file_ids: &[FileId]) -> Result<(), DbError>;

    /// Marks the file as uploaded in the local database.
    async fn mark_file_as_uploaded(&self, file_id: FileId) -> Result<(), DbError>;
}
