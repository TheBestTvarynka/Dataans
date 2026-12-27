//! User's operations logging and applying.
//!
//! Alongside user's data, the app also tracks all user operations like note creation,
//! updating, space deletion, etc. During the sync process all these operations are
//! synchronized.
//!
//! Every operation belongs to a sync device group and is linked to all entities (spaces, notes, files) it involves.
//! Operations are _atomic_: every operation changes as few entities as possible.
//! It allows purging (wiping out) any entity together with all its operations.
//!
//! Read more: [Sync Device Groups][1], sections "Atomic operations" and "Purging".
//!
//! This module provides operations reading, writing, and applying.
//!
//! [1]: ../../../../../../doc/sync_groups.md#atomic-operations

use std::borrow::Cow;
use std::ops::{Deref, DerefMut};
use std::path::Path;
use std::sync::Arc;

use common::event::DataEvent;
use common::group::{Color, Id as GroupId};
use common::note::{File as EventFile, FileId, FileStatus, Id as NoteId, MdText, Note as EventNote};
use common::space::{Avatar, Id as SpaceId, Name as SpaceName, Space as EventSpace};
use common::{CreationDate, DEFAULT_SPACE_AVATAR_ID, DEFAULT_SPACE_AVATAR_PATH, UpdateDate};
use dataans_crypto::PlaintextChecksum;
use serde::{Deserialize, Serialize};
use sqlx::pool::PoolConnection;
use sqlx::{FromRow, Sqlite, SqliteConnection, SqlitePool, SqliteTransaction, Transaction};
use time::OffsetDateTime;
use time::serde::rfc3339;
use uuid::Uuid;

use crate::dataans::db::sqlite::SqliteDb;
use crate::dataans::db::{DbError, File, Note, OperationDb, Space};
use crate::dataans::keyring::Keyring;

/// The user's operation type (and its data).
///
/// This enumeration lists all possible user operation types.
///
/// The sync device group is the root entity, so its creation and removal are not operations.
/// But the group color is changed after the group creation, so it is changed by the operation.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize, Clone)]
pub enum Operation<'data> {
    /// Sets the group color.
    ///
    /// The group is created with the default color, so this operation always changes an existing group.
    SetGroupColor {
        group_id: GroupId,
        color: Cow<'data, Color>,
    },
    CreateNote(Cow<'data, Note>),
    UpdateNote(Cow<'data, Note>),
    DeleteNote(NoteId),
    CreateFile(Cow<'data, File>),
    DeleteFile(FileId),
    /// Creates the space with the default avatar.
    CreateSpace(Cow<'data, Space>),
    /// Updates the space name and deletion status. The space avatar is not changed.
    UpdateSpace(Cow<'data, Space>),
    DeleteSpace(SpaceId),
    /// Sets the space avatar.
    ///
    /// `None` avatar id means the default avatar.
    SetSpaceAvatar {
        space_id: SpaceId,
        avatar_id: Option<FileId>,
    },
    /// Attaches the file to the note.
    ///
    /// Ignored if the file was already removed from the note: a removed file is never reattached.
    AddNoteFile {
        note_id: NoteId,
        file_id: FileId,
    },
    /// Removes the file from the note.
    RemoveNoteFile {
        note_id: NoteId,
        file_id: FileId,
    },
    /// Wipes out the file and all its operations.
    PurgeFile(FileId),
    /// Wipes out the note, all its files, and all their operations.
    PurgeNote(NoteId),
    /// Wipes out the space, all its notes and files, and all their operations.
    PurgeSpace(SpaceId),
}

pub type OperationOwned = Operation<'static>;

/// The operation group and entities it involves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationScope {
    /// The sync device group the operation belongs to.
    pub group_id: GroupId,
    /// Ids of entities (spaces, notes, files) involved in the operation.
    pub entities: Vec<Uuid>,
}

/// The result of the remote operation applying.
#[derive(Debug, Default, Clone)]
pub struct AppliedOperation {
    /// Events that inform about local database changes.
    pub events: Vec<DataEvent>,
    /// Files removed by purging.
    ///
    /// The caller must remove them from the file system.
    pub purged_files: Vec<File>,
}

impl Operation<'_> {
    /// Returns operation name.
    pub fn name(&self) -> &str {
        match self {
            Operation::SetGroupColor { .. } => "SetGroupColor",
            Operation::CreateNote(_) => "CreateNote",
            Operation::UpdateNote(_) => "UpdateNote",
            Operation::DeleteNote(_) => "DeleteNote",
            Operation::CreateFile(_) => "CreateFile",
            Operation::DeleteFile(_) => "DeleteFile",
            Operation::CreateSpace(_) => "CreateSpace",
            Operation::UpdateSpace(_) => "UpdateSpace",
            Operation::DeleteSpace(_) => "DeleteSpace",
            Operation::SetSpaceAvatar { .. } => "SetSpaceAvatar",
            Operation::AddNoteFile { .. } => "AddNoteFile",
            Operation::RemoveNoteFile { .. } => "RemoveNoteFile",
            Operation::PurgeFile(_) => "PurgeFile",
            Operation::PurgeNote(_) => "PurgeNote",
            Operation::PurgeSpace(_) => "PurgeSpace",
        }
    }

    /// Returns `true` if the operation is a `Purge*` operation.
    pub fn is_purge(&self) -> bool {
        matches!(
            self,
            Operation::PurgeFile(_) | Operation::PurgeNote(_) | Operation::PurgeSpace(_)
        )
    }

    /// Returns ids of entities mentioned in the operation body.
    ///
    /// INVARIANT: `Purge*` operations mention only the purged entity.
    /// The purged entity is removed, so `Purge*` operations are never purged by a later purging.
    pub fn body_entities(&self) -> Vec<Uuid> {
        match self {
            // The group is not purgeable, so it is not an operation entity.
            Operation::SetGroupColor { .. } => Vec::new(),
            Operation::CreateNote(note) | Operation::UpdateNote(note) => vec![note.id, note.space_id],
            Operation::CreateFile(file) => vec![file.id, file.space_id],
            Operation::CreateSpace(space) | Operation::UpdateSpace(space) => vec![space.id],
            Operation::SetSpaceAvatar { space_id, avatar_id } => {
                [Some(space_id.inner()), avatar_id.map(|id| id.inner())]
                    .into_iter()
                    .flatten()
                    .collect()
            }
            Operation::AddNoteFile { note_id, file_id } | Operation::RemoveNoteFile { note_id, file_id } => {
                vec![note_id.inner(), file_id.inner()]
            }
            Operation::DeleteNote(id) | Operation::PurgeNote(id) => vec![id.inner()],
            Operation::DeleteFile(id) | Operation::PurgeFile(id) => vec![id.inner()],
            Operation::DeleteSpace(id) | Operation::PurgeSpace(id) => vec![id.inner()],
        }
    }

    /// Returns `(parent, child)` pairs of entities mentioned in the operation body.
    ///
    /// The child entity is purged together with its parent: space notes and files, and note files.
    /// The device may receive operations of a child entity it has never seen, because its parent was purged before the
    /// child creation reached the device.
    /// Such a child must be purged too, so its later operations are purged instead of failing to apply.
    pub fn child_entities(&self) -> Vec<(Uuid, Uuid)> {
        match self {
            Operation::CreateNote(note) | Operation::UpdateNote(note) => vec![(note.space_id, note.id)],
            Operation::CreateFile(file) => vec![(file.space_id, file.id)],
            Operation::AddNoteFile { note_id, file_id } | Operation::RemoveNoteFile { note_id, file_id } => {
                vec![(note_id.inner(), file_id.inner())]
            }
            // Every file belongs to a space, so the space avatar is a space file.
            Operation::SetSpaceAvatar {
                space_id,
                avatar_id: Some(avatar_id),
            } => vec![(space_id.inner(), avatar_id.inner())],
            Operation::SetSpaceAvatar { avatar_id: None, .. }
            | Operation::SetGroupColor { .. }
            | Operation::CreateSpace(_)
            | Operation::UpdateSpace(_)
            | Operation::DeleteSpace(_)
            | Operation::DeleteNote(_)
            | Operation::DeleteFile(_)
            | Operation::PurgeFile(_)
            | Operation::PurgeNote(_)
            | Operation::PurgeSpace(_) => Vec::new(),
        }
    }

    /// Resolves the operation group and all entities it involves.
    ///
    /// Every operation (except `Purge*` ones and group operations) is also linked to the space its entities belong to.
    /// So, space purging purges all space operations.
    /// Group operations (`SetGroupColor`) involve no entities: the group is not purgeable.
    ///
    /// The operation must be resolved before it is applied: the purged entity does not exist after applying.
    pub async fn scope(&self, connection: &mut SqliteConnection) -> Result<OperationScope, DbError> {
        let (space_id, group_id) = match self {
            Operation::SetGroupColor { group_id, .. } => {
                return Ok(OperationScope {
                    group_id: *group_id,
                    entities: Vec::new(),
                });
            }
            Operation::CreateSpace(space) => (SpaceId::from(space.id), GroupId::from(space.group_id)),
            Operation::UpdateSpace(space) => space_location(space.id.into(), connection).await?,
            Operation::DeleteSpace(id) | Operation::PurgeSpace(id) => space_location(*id, connection).await?,
            Operation::SetSpaceAvatar { space_id, .. } => space_location(*space_id, connection).await?,
            Operation::CreateNote(note) | Operation::UpdateNote(note) => {
                space_location(note.space_id.into(), connection).await?
            }
            Operation::DeleteNote(id)
            | Operation::PurgeNote(id)
            | Operation::AddNoteFile { note_id: id, .. }
            | Operation::RemoveNoteFile { note_id: id, .. } => note_location(*id, connection).await?,
            Operation::CreateFile(file) => space_location(file.space_id.into(), connection).await?,
            Operation::DeleteFile(id) | Operation::PurgeFile(id) => file_location(*id, connection).await?,
        };

        let mut entities = self.body_entities();
        if !self.is_purge() && !entities.contains(space_id.as_ref()) {
            entities.push(space_id.inner());
        }

        Ok(OperationScope { group_id, entities })
    }

    /// Applies the operation on the local database.
    ///
    /// Returns [DataEvent]s that can be optionally sent, for example, to the frontend
    /// to inform about new changes.
    ///
    /// There can be conflicts during the operation applying. The current strategy is
    /// last write wins.
    ///
    /// `files_path` is the files directory: event files have absolute paths, like files returned by the services.
    pub async fn apply(
        &self,
        group_id: GroupId,
        operation_time: OffsetDateTime,
        files_path: &Path,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<AppliedOperation, DbError> {
        let mut applied = AppliedOperation::default();

        match self {
            Operation::SetGroupColor {
                group_id: color_group_id,
                color,
            } => {
                if SqliteDb::set_group_color(*color_group_id, color, operation_time, transaction).await? {
                    let group = SqliteDb::group_by_id(*color_group_id, transaction).await?;

                    applied.events.push(DataEvent::GroupUpdated(group.into()));
                }
            }
            Operation::CreateNote(note) => {
                SqliteDb::add_note(note.as_ref(), operation_time, transaction).await?;

                applied.events.push(DataEvent::NoteAdded(
                    note_event(note.id.into(), files_path, transaction).await?,
                ));
            }
            Operation::UpdateNote(note) => {
                let local_note = SqliteDb::absolute_note_by_id(note.id.into(), transaction).await?;

                if local_note.updated_at < operation_time {
                    SqliteDb::update_note(note.as_ref(), operation_time, transaction).await?;

                    applied.events.push(DataEvent::NoteUpdated(
                        note_event(note.id.into(), files_path, transaction).await?,
                    ));
                }
            }
            Operation::DeleteNote(id) => {
                let local_note = SqliteDb::absolute_note_by_id(*id, transaction).await?;

                if local_note.updated_at < operation_time {
                    SqliteDb::remove_note_inner(*id, operation_time, transaction).await?;

                    applied.events.push(note_deleted_event(&local_note, transaction).await?);
                }
            }
            Operation::CreateFile(file) => {
                // The `CreateFile` operation does not mean that the file is uploaded. The operation can be synced with
                // the server before the actual file upload happens. For example, when the file uploading failed but the operations
                // uploading succeeded, or when two sync processes happened concurrently.
                SqliteDb::add_file(file, operation_time, transaction).await?;

                let File {
                    id,
                    space_id: _,
                    name,
                    path,
                    created_at: _,
                    updated_at: _,
                    is_deleted: _,
                    is_uploaded,
                } = file.as_ref();

                let path = files_path.join(path);
                let status = FileStatus::status_for_file(&path, *is_uploaded);

                applied.events.push(DataEvent::FileAdded(EventFile {
                    id: (*id).into(),
                    name: name.clone(),
                    path,
                    status,
                }));
            }
            Operation::DeleteFile(id) => {
                let local_file = SqliteDb::absolute_file_by_id(*id, transaction).await?;

                if local_file.updated_at < operation_time {
                    SqliteDb::remove_file(*id, operation_time, transaction).await?;
                }
            }
            Operation::CreateSpace(space) => {
                SqliteDb::add_space(space.as_ref(), operation_time, transaction).await?;

                applied
                    .events
                    .push(DataEvent::SpaceAdded(space_event(space.id.into(), transaction).await?));
            }
            Operation::UpdateSpace(space) => {
                let local_space = SqliteDb::absolute_space_by_id(space.id.into(), transaction).await?;

                if local_space.updated_at < operation_time {
                    SqliteDb::update_space(space.as_ref(), operation_time, transaction).await?;

                    applied.events.push(DataEvent::SpaceUpdated(
                        space_event(space.id.into(), transaction).await?,
                    ));
                }
            }
            Operation::DeleteSpace(id) => {
                let local_space = SqliteDb::absolute_space_by_id(*id, transaction).await?;

                if local_space.updated_at < operation_time {
                    SqliteDb::remove_space(*id, operation_time, transaction).await?;

                    applied.events.push(DataEvent::SpaceDeleted(*id));
                }
            }
            Operation::SetSpaceAvatar { space_id, avatar_id } => {
                if SqliteDb::set_space_avatar(*space_id, *avatar_id, operation_time, transaction).await? {
                    applied
                        .events
                        .extend(space_updated_event(*space_id, transaction).await?);
                }
            }
            Operation::AddNoteFile { note_id, file_id } => {
                if SqliteDb::add_note_file(*note_id, *file_id, transaction).await? {
                    applied
                        .events
                        .extend(note_updated_event(*note_id, files_path, transaction).await?);
                } else {
                    debug!(?note_id, ?file_id, "The file is already attached or removed, skipping");
                }
            }
            Operation::RemoveNoteFile { note_id, file_id } => {
                SqliteDb::remove_note_file(*note_id, *file_id, transaction).await?;

                applied
                    .events
                    .extend(note_updated_event(*note_id, files_path, transaction).await?);
            }
            Operation::PurgeFile(id) => {
                let purged = SqliteDb::purge_file(*id, group_id, operation_time, transaction).await?;

                for space_id in &purged.spaces_with_default_avatar {
                    applied
                        .events
                        .extend(space_updated_event(*space_id, transaction).await?);
                }
                for note_id in &purged.updated_notes {
                    applied
                        .events
                        .extend(note_updated_event(*note_id, files_path, transaction).await?);
                }
                applied.purged_files = purged.files;
            }
            Operation::PurgeNote(id) => {
                // The note may not exist locally: it may be purged before it is created.
                let local_note = optional(SqliteDb::absolute_note_by_id(*id, transaction).await)?;

                let purged = SqliteDb::purge_note(*id, group_id, operation_time, transaction).await?;

                // The event is needed even if the note is already deleted: the frontend shows deleted notes.
                if let Some(local_note) = local_note {
                    applied.events.push(note_deleted_event(&local_note, transaction).await?);
                }
                applied.purged_files = purged.files;
            }
            Operation::PurgeSpace(id) => {
                // The space may not exist locally: it may be purged before it is created.
                let local_space = optional(SqliteDb::absolute_space_by_id(*id, transaction).await)?;

                let purged = SqliteDb::purge_space(*id, group_id, operation_time, transaction).await?;

                if local_space.is_some_and(|space| !space.is_deleted) {
                    applied.events.push(DataEvent::SpaceDeleted(*id));
                }
                applied.purged_files = purged.files;
            }
        }

        Ok(applied)
    }
}

/// Returns the current time truncated to microseconds.
///
/// The sync server stores operation creation times with microsecond precision and sorts operations by them.
/// Local operations are truncated the same way, so the device and the sync server sort operations in the same order.
fn operation_time() -> OffsetDateTime {
    let now = OffsetDateTime::now_utc();

    now.replace_microsecond(now.microsecond())
        .expect("current microsecond is always valid")
}

/// Converts the [sqlx::Error::RowNotFound] error into `None`.
fn optional<T>(result: Result<T, DbError>) -> Result<Option<T>, DbError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(DbError::SqlxError(sqlx::Error::RowNotFound)) => Ok(None),
        Err(err) => Err(err),
    }
}

/// Returns the space id and its group id.
async fn space_location(space_id: SpaceId, connection: &mut SqliteConnection) -> Result<(SpaceId, GroupId), DbError> {
    let (space_id, group_id): (Uuid, Uuid) = sqlx::query_as("SELECT id, group_id FROM spaces WHERE id = ?1")
        .bind(space_id.inner())
        .fetch_one(connection)
        .await?;

    Ok((space_id.into(), group_id.into()))
}

/// Returns the note space id and its group id.
async fn note_location(note_id: NoteId, connection: &mut SqliteConnection) -> Result<(SpaceId, GroupId), DbError> {
    let (space_id, group_id): (Uuid, Uuid) = sqlx::query_as(
        "SELECT spaces.id, spaces.group_id FROM notes INNER JOIN spaces ON notes.space_id = spaces.id WHERE notes.id = ?1",
    )
    .bind(note_id.inner())
    .fetch_one(connection)
    .await?;

    Ok((space_id.into(), group_id.into()))
}

/// Returns the file space id and its group id.
async fn file_location(file_id: FileId, connection: &mut SqliteConnection) -> Result<(SpaceId, GroupId), DbError> {
    let (space_id, group_id): (Uuid, Uuid) = sqlx::query_as(
        "SELECT spaces.id, spaces.group_id FROM files INNER JOIN spaces ON files.space_id = spaces.id WHERE files.id = ?1",
    )
    .bind(file_id.inner())
    .fetch_one(connection)
    .await?;

    Ok((space_id.into(), group_id.into()))
}

/// Builds the space event data.
async fn space_event(
    space_id: SpaceId,
    connection: &mut SqliteConnection,
) -> Result<EventSpace<'static, 'static>, DbError> {
    let Space {
        id,
        group_id,
        name,
        avatar_id,
        created_at,
        updated_at,
        is_deleted: _,
    } = SqliteDb::absolute_space_by_id(space_id, connection).await?;

    let avatar = match avatar_id {
        Some(avatar_id) => Avatar::new(
            avatar_id.into(),
            SqliteDb::absolute_file_by_id(avatar_id.into(), connection).await?.path,
        ),
        None => Avatar::new(DEFAULT_SPACE_AVATAR_ID.into(), DEFAULT_SPACE_AVATAR_PATH),
    };
    let newest_note = SqliteDb::space_newest_note(id.into(), connection).await?;

    Ok(EventSpace {
        id: SpaceId::from(id),
        group_id: group_id.into(),
        name: SpaceName::from(name),
        created_at: CreationDate::from(created_at),
        updated_at: UpdateDate::from(updated_at),
        avatar,
        newest_note: CreationDate::from(newest_note),
    })
}

/// Returns the [DataEvent::SpaceUpdated] event if the space is not deleted.
async fn space_updated_event(
    space_id: SpaceId,
    connection: &mut SqliteConnection,
) -> Result<Option<DataEvent>, DbError> {
    let space = SqliteDb::absolute_space_by_id(space_id, connection).await?;

    if space.is_deleted {
        return Ok(None);
    }

    Ok(Some(DataEvent::SpaceUpdated(space_event(space_id, connection).await?)))
}

/// Builds the note event data.
async fn note_event(
    note_id: NoteId,
    files_path: &Path,
    connection: &mut SqliteConnection,
) -> Result<EventNote<'static>, DbError> {
    let Note {
        id,
        text,
        created_at,
        updated_at,
        space_id,
        is_deleted: _,
    } = SqliteDb::absolute_note_by_id(note_id, connection).await?;

    let files = SqliteDb::note_files(id.into(), connection)
        .await?
        .into_iter()
        .map(|file| {
            let File {
                id,
                space_id: _,
                name,
                path,
                created_at: _,
                updated_at: _,
                is_deleted: _,
                is_uploaded,
            } = file;

            let path = files_path.join(path);
            let status = FileStatus::status_for_file(&path, is_uploaded);

            EventFile {
                id: id.into(),
                name,
                path,
                status,
            }
        })
        .collect();

    Ok(EventNote {
        id: NoteId::from(id),
        text: MdText::from(text),
        created_at: CreationDate::from(created_at),
        updated_at: UpdateDate::from(updated_at),
        space_id: SpaceId::from(space_id),
        files,
    })
}

/// Returns the [DataEvent::NoteUpdated] event if the note is not deleted.
async fn note_updated_event(
    note_id: NoteId,
    files_path: &Path,
    connection: &mut SqliteConnection,
) -> Result<Option<DataEvent>, DbError> {
    let note = SqliteDb::absolute_note_by_id(note_id, connection).await?;

    if note.is_deleted {
        return Ok(None);
    }

    Ok(Some(DataEvent::NoteUpdated(
        note_event(note_id, files_path, connection).await?,
    )))
}

/// Builds the [DataEvent::NoteDeleted] event.
///
/// The note must be already deleted (or purged).
async fn note_deleted_event(note: &Note, connection: &mut SqliteConnection) -> Result<DataEvent, DbError> {
    let newest_note = SqliteDb::space_newest_note(note.space_id.into(), connection).await?;

    Ok(DataEvent::NoteDeleted {
        space_id: SpaceId::from(note.space_id),
        note_id: NoteId::from(note.id),
        newest_note: CreationDate::from(newest_note),
    })
}

/// Operation with its id and creation time.
///
/// The serialized record is the operation payload: the device computes the operation checksum over it,
/// and the sync server stores it encrypted.
/// So, the operation id and creation time are protected by the checksum too, and two different operations
/// with the same body (e.g., two devices delete the same note) have different checksums.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize, Clone)]
pub struct OperationRecord<'data> {
    pub id: Uuid,
    #[serde(with = "rfc3339")]
    pub created_at: OffsetDateTime,
    pub operation: Operation<'data>,
}

pub type OperationRecordOwned = OperationRecord<'static>;

/// Operation received from the sync server.
#[derive(Debug, Clone)]
pub struct RemoteOperation {
    /// Deserialized [RemoteOperation::payload].
    pub record: OperationRecordOwned,
    /// Serialized [OperationRecord] exactly as the device that created the operation checksummed it.
    ///
    /// The payload is stored as is, so the stored checksum always matches it.
    pub payload: String,
    pub checksum: PlaintextChecksum,
}

/// Operation as it is stored in the local database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredOperation {
    pub id: Uuid,
    pub group_id: GroupId,
    pub created_at: OffsetDateTime,
    /// `None` if the operation is purged.
    pub operation: Option<OperationOwned>,
    /// Serialized [OperationRecord]: the operation data uploaded to the sync server.
    ///
    /// `None` if the operation is purged.
    pub payload: Option<String>,
    /// HMAC-SHA256 of the [StoredOperation::payload] computed with the group checksum key.
    ///
    /// The checksum is kept after the operation is purged.
    pub checksum: PlaintextChecksum,
    pub is_purged: bool,
    pub purge_reported: bool,
}

/// Operation record used to read [StoredOperation] from the local DB.
#[derive(FromRow)]
struct PlainOperationRecord {
    id: Uuid,
    group_id: Uuid,
    created_at: OffsetDateTime,
    /// JSON string: serialized [OperationRecord].
    operation: Option<String>,
    checksum: Vec<u8>,
    is_purged: bool,
    purge_reported: bool,
}

impl TryFrom<PlainOperationRecord> for StoredOperation {
    type Error = DbError;

    fn try_from(operation: PlainOperationRecord) -> Result<Self, Self::Error> {
        let PlainOperationRecord {
            id,
            group_id,
            created_at,
            operation,
            checksum,
            is_purged,
            purge_reported,
        } = operation;

        let record = operation
            .as_deref()
            .map(serde_json::from_str::<OperationRecordOwned>)
            .transpose()?;

        Ok(Self {
            id,
            group_id: group_id.into(),
            created_at,
            operation: record.map(|record| record.operation),
            payload: operation,
            checksum: PlaintextChecksum::try_from(checksum.as_slice())?,
            is_purged,
            purge_reported,
        })
    }
}

/// Parses operations and sorts them by creation time.
fn stored_operations(operations: Vec<PlainOperationRecord>) -> Result<Vec<StoredOperation>, DbError> {
    let mut operations = operations
        .into_iter()
        .map(StoredOperation::try_from)
        .collect::<Result<Vec<_>, _>>()?;
    // The database does not guarantee any rows order.
    operations.sort_by_key(|operation| (operation.created_at, operation.id));

    Ok(operations)
}

/// This is a spacial database pool wrapper used to write user's operations
/// automatically.
///
/// As already said, the app tracks all user operations. It needs to record
/// all database changes. If the developer did it manually, then it would be
/// super easy to forget to insert a new operation when making changes in the
/// local DB. We do not want it.
///
/// It is impossible to forget to do it because of the help of this wrapper.
/// The only way to change the local database is to request a transaction using
/// the [OperationLogger::begin] method. It returns the OperationLoggerGuard,
/// which encapsulates the sqlx transaction and will automatically insert
/// operations during transaction committing.
///
/// Unfortunately, it is possible to overcome this and use the [OperationLogger::read_only_connection]
/// method to modify the local database directly. It is the developer's responsibility
/// to use the connection returned from the [OperationLogger::read_only_connection] method
/// only for read-only purposes.
pub struct OperationLogger {
    pool: SqlitePool,
    keyring: Arc<Keyring>,
}

impl OperationLogger {
    /// Creates a new [OperationLogger] instance.
    ///
    /// The `keyring` is used to compute operation checksums.
    pub fn new(pool: SqlitePool, keyring: Arc<Keyring>) -> Self {
        Self { pool, keyring }
    }

    /// Returns `true` if the operation with the given id already exists in the local database.
    async fn is_operation_exists(id: Uuid, connection: &mut SqliteConnection) -> Result<bool, DbError> {
        let record: (i64,) = sqlx::query_as("SELECT COUNT(id) FROM operations WHERE id = ?1")
            .bind(id)
            .fetch_one(connection)
            .await?;

        Ok(0 < record.0)
    }

    /// Returns the direct connection to the database.
    ///
    /// # Correctness
    ///
    /// It is the developer's responsibility to use the returned connection only for read-only purposes.
    /// Performing writes may result in broken data synchronization feature.
    pub async fn read_only_connection(&self) -> Result<PoolConnection<Sqlite>, DbError> {
        Ok(self.pool.acquire().await?)
    }

    /// Returns all operations that involve the note sorted by creation time.
    pub async fn note_operations(&self, note_id: NoteId) -> Result<Vec<StoredOperation>, DbError> {
        let mut connection = self.pool.acquire().await?;

        let operations = sqlx::query_as(
            "SELECT id, group_id, created_at, operation, checksum, is_purged, purge_reported FROM operations
            WHERE id IN (SELECT operation_id FROM entities WHERE entity_id = ?1)",
        )
        .bind(note_id.inner())
        .fetch_all(&mut *connection)
        .await?;

        stored_operations(operations)
    }

    /// Begins a new transaction that does not record operations.
    ///
    /// # Correctness
    ///
    /// Use it only for changes that are not synchronized: sync device group creation and removal.
    /// The group is the root entity, so it is not a part of any operation.
    pub async fn begin_untracked(&self) -> Result<SqliteTransaction<'static>, DbError> {
        Ok(self.pool.begin().await?)
    }

    /// Begins a new transaction.
    ///
    /// The returned guard automatically inserts the operation during transaction committing.
    /// One transaction records exactly one operation.
    pub async fn begin<'a>(&self, operation: Operation<'a>) -> Result<OperationLoggerGuard<'a>, DbError> {
        let mut transaction = self.pool.begin().await?;

        // The scope must be resolved before any changes: the purged entity does not exist after purging.
        let OperationScope { group_id, entities } = operation.scope(&mut transaction).await?;

        Ok(OperationLoggerGuard {
            now: operation_time(),
            group_id,
            operation,
            entities,
            transaction,
            keyring: Arc::clone(&self.keyring),
        })
    }

    /// Writes a new local operation into the local database.
    ///
    /// The operation payload (serialized [OperationRecord]) is checksummed with the group checksum key.
    ///
    /// This function should never be exported and should never be used outside of this module.
    async fn log(
        keyring: &Keyring,
        id: Uuid,
        group_id: GroupId,
        created_at: OffsetDateTime,
        operation: &Operation<'_>,
        entities: &[Uuid],
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        let payload = serde_json::to_string(&OperationRecord {
            id,
            created_at,
            operation: operation.clone(),
        })?;
        let checksum = keyring
            .get(group_id)
            .ok_or(DbError::UnknownGroup(group_id))?
            .checksum_key()
            .checksum(payload.as_bytes());

        Self::insert(id, group_id, created_at, &payload, &checksum, entities, transaction).await
    }

    /// Inserts the operation with its payload and checksum.
    async fn insert(
        id: Uuid,
        group_id: GroupId,
        created_at: OffsetDateTime,
        payload: &str,
        checksum: &PlaintextChecksum,
        entities: &[Uuid],
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO operations (id, group_id, created_at, operation, checksum, is_purged, purge_reported)
            VALUES (?1, ?2, ?3, ?4, ?5, FALSE, FALSE)",
        )
        .bind(id)
        .bind(group_id.inner())
        .bind(created_at)
        .bind(payload)
        .bind(checksum.as_bytes().as_slice())
        .execute(&mut **transaction)
        .await?;

        Self::link_entities(id, entities, transaction).await
    }

    /// Links the operation to the entities it involves.
    async fn link_entities(
        operation_id: Uuid,
        entities: &[Uuid],
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        for entity_id in entities {
            sqlx::query("INSERT OR IGNORE INTO entities (operation_id, entity_id) VALUES (?1, ?2)")
                .bind(operation_id)
                .bind(entity_id)
                .execute(&mut **transaction)
                .await?;
        }

        Ok(())
    }

    /// Inserts the operation without a body (purged operation).
    async fn insert_purged(
        id: Uuid,
        group_id: GroupId,
        created_at: OffsetDateTime,
        checksum: &PlaintextChecksum,
        purge_reported: bool,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO operations (id, group_id, created_at, operation, checksum, is_purged, purge_reported)
            VALUES (?1, ?2, ?3, NULL, ?4, TRUE, ?5)",
        )
        .bind(id)
        .bind(group_id.inner())
        .bind(created_at)
        .bind(checksum.as_bytes().as_slice())
        .bind(purge_reported)
        .execute(&mut **transaction)
        .await?;

        Ok(())
    }
}

impl OperationDb for OperationLogger {
    async fn operations(&self, group_id: GroupId) -> Result<Vec<StoredOperation>, DbError> {
        let mut connection = self.pool.acquire().await?;

        let operations = sqlx::query_as(
            "SELECT id, group_id, created_at, operation, checksum, is_purged, purge_reported FROM operations WHERE group_id = ?1",
        )
        .bind(group_id.inner())
        .fetch_all(&mut *connection)
        .await?;

        stored_operations(operations)
    }

    async fn apply_operation(
        &self,
        group_id: GroupId,
        operation: &RemoteOperation,
        files_path: &Path,
    ) -> Result<AppliedOperation, DbError> {
        let mut transaction = self.pool.begin().await?;

        let RemoteOperation {
            record:
                OperationRecord {
                    id,
                    created_at,
                    operation,
                },
            payload,
            checksum,
        } = operation;

        // In theory, the following check is not needed. But in the past we has a bug in the synchronization
        // algorithm that caused the same operation to be applied multiple times. To be safe, we add this check.
        if Self::is_operation_exists(*id, &mut transaction).await? {
            warn!(
                ?id,
                "Operation already exists, skipping. This should not be possible and should not happen (but it is what it is)"
            );
            trace!(?operation, ?id, "Operation already exists, skipping");

            transaction.rollback().await?;

            return Ok(AppliedOperation::default());
        }

        let body_entities = operation.body_entities();

        // Operations of purged entities are not applied but purged. `Purge*` operations are always applied.
        if !operation.is_purge() && SqliteDb::is_any_purged(&body_entities, &mut transaction).await? {
            debug!(
                ?id,
                operation = operation.name(),
                "Operation entity is purged, purging the operation"
            );

            // Child entities of purged entities are purged too, even if they do not exist locally.
            let mut children = Vec::new();
            for (parent, child) in operation.child_entities() {
                if SqliteDb::is_any_purged(&[parent], &mut transaction).await? {
                    children.push(child);
                }
            }
            SqliteDb::purge_entities_operations(group_id, &children, operation_time(), &mut transaction).await?;

            // The sync server must be informed about the purged operation.
            Self::insert_purged(*id, group_id, *created_at, checksum, false, &mut transaction).await?;
            Self::link_entities(*id, &body_entities, &mut transaction).await?;

            transaction.commit().await?;

            return Ok(AppliedOperation::default());
        }

        let entities = if operation.is_purge() {
            // The purged entity may not exist locally, so the scope cannot be resolved.
            body_entities
        } else {
            let OperationScope {
                group_id: operation_group_id,
                entities,
            } = operation.scope(&mut transaction).await?;

            if operation_group_id != group_id {
                return Err(DbError::GroupMismatch {
                    expected: group_id,
                    actual: operation_group_id,
                });
            }

            entities
        };

        let applied = operation
            .apply(group_id, *created_at, files_path, &mut transaction)
            .await?;
        OperationLogger::insert(
            *id,
            group_id,
            *created_at,
            payload,
            checksum,
            &entities,
            &mut transaction,
        )
        .await?;

        transaction.commit().await?;

        Ok(applied)
    }

    async fn store_purged_operation(
        &self,
        group_id: GroupId,
        operation_id: Uuid,
        created_at: OffsetDateTime,
        checksum: &PlaintextChecksum,
    ) -> Result<(), DbError> {
        let mut transaction = self.pool.begin().await?;

        if Self::is_operation_exists(operation_id, &mut transaction).await? {
            // The local operation is purged by the remote purging.
            sqlx::query(
                "UPDATE operations SET operation = NULL, is_purged = TRUE, purge_reported = TRUE WHERE id = ?1 AND group_id = ?2",
            )
            .bind(operation_id)
            .bind(group_id.inner())
            .execute(&mut *transaction)
            .await?;
        } else {
            Self::insert_purged(operation_id, group_id, created_at, checksum, true, &mut transaction).await?;
        }

        transaction.commit().await?;

        Ok(())
    }

    async fn mark_purges_reported(&self, operation_ids: &[Uuid]) -> Result<(), DbError> {
        let mut transaction = self.pool.begin().await?;

        for operation_id in operation_ids {
            sqlx::query("UPDATE operations SET purge_reported = TRUE WHERE id = ?1 AND is_purged = TRUE")
                .bind(operation_id)
                .execute(&mut *transaction)
                .await?;
        }

        transaction.commit().await?;

        Ok(())
    }

    async fn group_files(&self, group_id: GroupId) -> Result<Vec<File>, DbError> {
        let mut connection = self.pool.acquire().await?;

        SqliteDb::group_files(group_id, &mut connection).await
    }

    async fn purged_files(&self, group_id: GroupId) -> Result<Vec<FileId>, DbError> {
        let mut connection = self.pool.acquire().await?;

        let files: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM purged_files WHERE group_id = ?1")
            .bind(group_id.inner())
            .fetch_all(&mut *connection)
            .await?;

        Ok(files.into_iter().map(|(id,)| id.into()).collect())
    }

    async fn forget_purged_files(&self, file_ids: &[FileId]) -> Result<(), DbError> {
        let mut transaction = self.pool.begin().await?;

        for file_id in file_ids {
            sqlx::query("DELETE FROM purged_files WHERE id = ?1")
                .bind(file_id.inner())
                .execute(&mut *transaction)
                .await?;
        }

        transaction.commit().await?;

        Ok(())
    }

    async fn mark_file_as_uploaded(&self, file_id: FileId) -> Result<(), DbError> {
        let mut transaction = self.pool.begin().await?;

        SqliteDb::mark_file_as_uploaded(file_id, &mut transaction).await?;

        transaction.commit().await?;

        Ok(())
    }
}

/// sqlx transaction wrapper for automatic user operation logging.
///
/// This guard automatically inserts the operation during transaction committing.
///
/// INVARIANT: One transaction records exactly one operation.
pub struct OperationLoggerGuard<'a> {
    now: OffsetDateTime,
    group_id: GroupId,
    operation: Operation<'a>,
    /// Entities the operation involves.
    entities: Vec<Uuid>,
    transaction: SqliteTransaction<'static>,
    keyring: Arc<Keyring>,
}

impl OperationLoggerGuard<'_> {
    /// Returns the inner sqlx transaction.
    pub fn transaction(&mut self) -> &mut SqliteTransaction<'static> {
        &mut self.transaction
    }

    /// Returns the operation [OffsetDateTime].
    ///
    /// Operation datetime is the [OperationLoggerGuard] creation datetime.
    pub fn now(&self) -> OffsetDateTime {
        self.now
    }

    /// Returns the sync device group id of the operation.
    pub fn group_id(&self) -> GroupId {
        self.group_id
    }

    /// Commits the transaction.
    ///
    /// The operation will be automatically inserted in the local database.
    pub async fn commit(self) -> Result<(), DbError> {
        let OperationLoggerGuard {
            now,
            group_id,
            operation,
            entities,
            mut transaction,
            keyring,
        } = self;

        OperationLogger::log(
            &keyring,
            Uuid::new_v4(),
            group_id,
            now,
            &operation,
            &entities,
            &mut transaction,
        )
        .await?;
        transaction.commit().await?;

        Ok(())
    }
}

impl Deref for OperationLoggerGuard<'_> {
    type Target = <Sqlite as sqlx::Database>::Connection;

    #[inline]
    fn deref(&self) -> &Self::Target {
        self.transaction.deref()
    }
}

impl DerefMut for OperationLoggerGuard<'_> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.transaction.deref_mut()
    }
}
