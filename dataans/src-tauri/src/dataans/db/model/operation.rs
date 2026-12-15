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
use std::path::PathBuf;
use std::sync::Arc;

use common::event::DataEvent;
use common::note::{File as EventFile, FileStatus, Id as NoteId, MdText, Note as EventNote};
use common::space::{Avatar, Id as SpaceId, Name as SpaceName, Space as EventSpace};
use common::{CreationDate, DEFAULT_SPACE_AVATAR_ID, DEFAULT_SPACE_AVATAR_PATH, UpdateDate};
use serde::{Deserialize, Serialize};
use sqlx::pool::PoolConnection;
use sqlx::{FromRow, Sqlite, SqliteConnection, SqlitePool, SqliteTransaction, Transaction};
use time::serde::rfc3339;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::dataans::db::sqlite::SqliteDb;
use crate::dataans::db::{DbError, File, Note, OperationDb, Space};
use crate::dataans::keyring::Keyring;
use crate::dataans::sync::{Hash, Hasher};

/// The user's operation type (and its data).
///
/// This enumeration lists all possible user operation types.
///
/// The sync device group is the root entity, so its creation and removal are not operations.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize, Clone)]
pub enum Operation<'data> {
    CreateNote(Cow<'data, Note>),
    UpdateNote(Cow<'data, Note>),
    DeleteNote(Uuid),
    CreateFile(Cow<'data, File>),
    DeleteFile(Uuid),
    /// Creates the space with the default avatar.
    CreateSpace(Cow<'data, Space>),
    /// Updates the space name and deletion status. The space avatar is not changed.
    UpdateSpace(Cow<'data, Space>),
    DeleteSpace(Uuid),
    /// Sets the space avatar.
    ///
    /// `None` avatar id means the default avatar.
    SetSpaceAvatar {
        space_id: Uuid,
        avatar_id: Option<Uuid>,
    },
    /// Attaches the file to the note.
    ///
    /// Ignored if the file was already removed from the note: a removed file is never reattached.
    AddNoteFile {
        note_id: Uuid,
        file_id: Uuid,
    },
    /// Removes the file from the note.
    RemoveNoteFile {
        note_id: Uuid,
        file_id: Uuid,
    },
    /// Wipes out the file and all its operations.
    PurgeFile(Uuid),
    /// Wipes out the note, all its files, and all their operations.
    PurgeNote(Uuid),
    /// Wipes out the space, all its notes and files, and all their operations.
    PurgeSpace(Uuid),
}

pub type OperationOwned = Operation<'static>;

/// The operation group and entities it involves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationScope {
    /// The sync device group the operation belongs to.
    pub group_id: Uuid,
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
            Operation::CreateNote(note) | Operation::UpdateNote(note) => vec![note.id, note.space_id],
            Operation::CreateFile(file) => vec![file.id, file.space_id],
            Operation::CreateSpace(space) | Operation::UpdateSpace(space) => vec![space.id],
            Operation::SetSpaceAvatar { space_id, avatar_id } => {
                [Some(*space_id), *avatar_id].into_iter().flatten().collect()
            }
            Operation::AddNoteFile { note_id, file_id } | Operation::RemoveNoteFile { note_id, file_id } => {
                vec![*note_id, *file_id]
            }
            Operation::DeleteNote(id)
            | Operation::DeleteFile(id)
            | Operation::DeleteSpace(id)
            | Operation::PurgeFile(id)
            | Operation::PurgeNote(id)
            | Operation::PurgeSpace(id) => vec![*id],
        }
    }

    /// Resolves the operation group and all entities it involves.
    ///
    /// Every operation (except `Purge*` ones) is also linked to the space its entities belong to.
    /// So, space purging purges all space operations.
    ///
    /// The operation must be resolved before it is applied: the purged entity does not exist after applying.
    pub async fn scope(&self, connection: &mut SqliteConnection) -> Result<OperationScope, DbError> {
        let (space_id, group_id) = match self {
            Operation::CreateSpace(space) => (space.id, space.group_id),
            Operation::UpdateSpace(space) => space_location(space.id, connection).await?,
            Operation::DeleteSpace(id) | Operation::PurgeSpace(id) => space_location(*id, connection).await?,
            Operation::SetSpaceAvatar { space_id, .. } => space_location(*space_id, connection).await?,
            Operation::CreateNote(note) | Operation::UpdateNote(note) => {
                space_location(note.space_id, connection).await?
            }
            Operation::DeleteNote(id)
            | Operation::PurgeNote(id)
            | Operation::AddNoteFile { note_id: id, .. }
            | Operation::RemoveNoteFile { note_id: id, .. } => note_location(*id, connection).await?,
            Operation::CreateFile(file) => space_location(file.space_id, connection).await?,
            Operation::DeleteFile(id) | Operation::PurgeFile(id) => file_location(*id, connection).await?,
        };

        let mut entities = self.body_entities();
        if !self.is_purge() && !entities.contains(&space_id) {
            entities.push(space_id);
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
    pub async fn apply(
        &self,
        group_id: Uuid,
        operation_time: OffsetDateTime,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<AppliedOperation, DbError> {
        let mut applied = AppliedOperation::default();

        match self {
            Operation::CreateNote(note) => {
                SqliteDb::add_note(note.as_ref(), operation_time, transaction).await?;

                applied
                    .events
                    .push(DataEvent::NoteAdded(note_event(note.id, transaction).await?));
            }
            Operation::UpdateNote(note) => {
                let local_note = SqliteDb::absolute_note_by_id(note.id, transaction).await?;

                if local_note.updated_at < operation_time {
                    SqliteDb::update_note(note.as_ref(), operation_time, transaction).await?;

                    applied
                        .events
                        .push(DataEvent::NoteUpdated(note_event(note.id, transaction).await?));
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

                let path = PathBuf::from(path.clone());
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
                    .push(DataEvent::SpaceAdded(space_event(space.id, transaction).await?));
            }
            Operation::UpdateSpace(space) => {
                let local_space = SqliteDb::absolute_space_by_id(space.id, transaction).await?;

                if local_space.updated_at < operation_time {
                    SqliteDb::update_space(space.as_ref(), operation_time, transaction).await?;

                    applied
                        .events
                        .push(DataEvent::SpaceUpdated(space_event(space.id, transaction).await?));
                }
            }
            Operation::DeleteSpace(id) => {
                let local_space = SqliteDb::absolute_space_by_id(*id, transaction).await?;

                if local_space.updated_at < operation_time {
                    SqliteDb::remove_space(*id, operation_time, transaction).await?;

                    applied
                        .events
                        .push(DataEvent::SpaceDeleted(SpaceId::from(local_space.id)));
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
                    applied.events.extend(note_updated_event(*note_id, transaction).await?);
                } else {
                    debug!(?note_id, ?file_id, "The file is already attached or removed, skipping");
                }
            }
            Operation::RemoveNoteFile { note_id, file_id } => {
                SqliteDb::remove_note_file(*note_id, *file_id, transaction).await?;

                applied.events.extend(note_updated_event(*note_id, transaction).await?);
            }
            Operation::PurgeFile(id) => {
                let purged = SqliteDb::purge_file(*id, group_id, operation_time, transaction).await?;

                for space_id in &purged.spaces_with_default_avatar {
                    applied
                        .events
                        .extend(space_updated_event(*space_id, transaction).await?);
                }
                for note_id in &purged.updated_notes {
                    applied.events.extend(note_updated_event(*note_id, transaction).await?);
                }
                applied.purged_files = purged.files;
            }
            Operation::PurgeNote(id) => {
                let local_note: Option<Note> = sqlx::query_as(
                    "SELECT id, text, created_at, updated_at, space_id, is_deleted FROM notes WHERE id = ?1 AND is_deleted = FALSE",
                )
                .bind(id)
                .fetch_optional(&mut **transaction)
                .await?;

                let purged = SqliteDb::purge_note(*id, group_id, operation_time, transaction).await?;

                if let Some(local_note) = local_note {
                    applied.events.push(note_deleted_event(&local_note, transaction).await?);
                }
                applied.purged_files = purged.files;
            }
            Operation::PurgeSpace(id) => {
                let local_space: Option<(Uuid,)> =
                    sqlx::query_as("SELECT id FROM spaces WHERE id = ?1 AND is_deleted = FALSE")
                        .bind(id)
                        .fetch_optional(&mut **transaction)
                        .await?;

                let purged = SqliteDb::purge_space(*id, group_id, operation_time, transaction).await?;

                if local_space.is_some() {
                    applied.events.push(DataEvent::SpaceDeleted(SpaceId::from(*id)));
                }
                applied.purged_files = purged.files;
            }
        }

        Ok(applied)
    }
}

/// Returns the space id and its group id.
async fn space_location(space_id: Uuid, connection: &mut SqliteConnection) -> Result<(Uuid, Uuid), DbError> {
    let location = sqlx::query_as("SELECT id, group_id FROM spaces WHERE id = ?1")
        .bind(space_id)
        .fetch_one(connection)
        .await?;

    Ok(location)
}

/// Returns the note space id and its group id.
async fn note_location(note_id: Uuid, connection: &mut SqliteConnection) -> Result<(Uuid, Uuid), DbError> {
    let location = sqlx::query_as(
        "SELECT spaces.id, spaces.group_id FROM notes INNER JOIN spaces ON notes.space_id = spaces.id WHERE notes.id = ?1",
    )
    .bind(note_id)
    .fetch_one(connection)
    .await?;

    Ok(location)
}

/// Returns the file space id and its group id.
async fn file_location(file_id: Uuid, connection: &mut SqliteConnection) -> Result<(Uuid, Uuid), DbError> {
    let location = sqlx::query_as(
        "SELECT spaces.id, spaces.group_id FROM files INNER JOIN spaces ON files.space_id = spaces.id WHERE files.id = ?1",
    )
    .bind(file_id)
    .fetch_one(connection)
    .await?;

    Ok(location)
}

/// Builds the space event data.
async fn space_event(
    space_id: Uuid,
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
            SqliteDb::absolute_file_by_id(avatar_id, connection).await?.path,
        ),
        None => Avatar::new(DEFAULT_SPACE_AVATAR_ID.into(), DEFAULT_SPACE_AVATAR_PATH),
    };
    let newest_note = SqliteDb::space_newest_note(id, connection).await?;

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
async fn space_updated_event(space_id: Uuid, connection: &mut SqliteConnection) -> Result<Option<DataEvent>, DbError> {
    let space = SqliteDb::absolute_space_by_id(space_id, connection).await?;

    if space.is_deleted {
        return Ok(None);
    }

    Ok(Some(DataEvent::SpaceUpdated(space_event(space_id, connection).await?)))
}

/// Builds the note event data.
async fn note_event(note_id: Uuid, connection: &mut SqliteConnection) -> Result<EventNote<'static>, DbError> {
    let Note {
        id,
        text,
        created_at,
        updated_at,
        space_id,
        is_deleted: _,
    } = SqliteDb::absolute_note_by_id(note_id, connection).await?;

    let files = SqliteDb::note_files(id, connection)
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

            let path = PathBuf::from(path);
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
async fn note_updated_event(note_id: Uuid, connection: &mut SqliteConnection) -> Result<Option<DataEvent>, DbError> {
    let note = SqliteDb::absolute_note_by_id(note_id, connection).await?;

    if note.is_deleted {
        return Ok(None);
    }

    Ok(Some(DataEvent::NoteUpdated(note_event(note_id, connection).await?)))
}

/// Builds the [DataEvent::NoteDeleted] event.
///
/// The note must be already deleted (or purged).
async fn note_deleted_event(note: &Note, connection: &mut SqliteConnection) -> Result<DataEvent, DbError> {
    let newest_note = SqliteDb::space_newest_note(note.space_id, connection).await?;

    Ok(DataEvent::NoteDeleted {
        space_id: SpaceId::from(note.space_id),
        note_id: NoteId::from(note.id),
        newest_note: CreationDate::from(newest_note),
    })
}

impl Hash for Operation<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.name().hash(state);

        match self {
            Operation::CreateNote(note) => note.hash(state),
            Operation::UpdateNote(note) => note.hash(state),
            Operation::CreateFile(file) => file.hash(state),
            Operation::CreateSpace(space) => space.hash(state),
            Operation::UpdateSpace(space) => space.hash(state),
            Operation::DeleteNote(id)
            | Operation::DeleteFile(id)
            | Operation::DeleteSpace(id)
            | Operation::PurgeFile(id)
            | Operation::PurgeNote(id)
            | Operation::PurgeSpace(id) => id.hash(state),
            Operation::SetSpaceAvatar { space_id, avatar_id } => {
                space_id.hash(state);
                avatar_id.unwrap_or_default().hash(state);
            }
            Operation::AddNoteFile { note_id, file_id } | Operation::RemoveNoteFile { note_id, file_id } => {
                note_id.hash(state);
                file_id.hash(state);
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize, Clone)]
pub struct OperationRecord<'data> {
    pub id: Uuid,
    #[serde(with = "rfc3339")]
    pub created_at: OffsetDateTime,
    pub operation: Operation<'data>,
}

pub type OperationRecordOwned = OperationRecord<'static>;

impl Hash for OperationRecord<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
        self.created_at.hash(state);
        self.operation.hash(state);
    }
}

/// Operation as it is stored in the local database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredOperation {
    pub id: Uuid,
    pub group_id: Uuid,
    pub created_at: OffsetDateTime,
    /// `None` if the operation is purged.
    pub operation: Option<OperationOwned>,
    /// HMAC-SHA256 of the serialized operation body computed with the group checksum key.
    ///
    /// The checksum is kept after the operation is purged.
    pub checksum: Vec<u8>,
    pub is_purged: bool,
    pub purge_reported: bool,
}

/// Operation record used to read [StoredOperation] from the local DB.
#[derive(FromRow)]
struct PlainOperationRecord {
    id: Uuid,
    group_id: Uuid,
    created_at: OffsetDateTime,
    /// JSON string: serialized [Operation].
    operation: Option<String>,
    checksum: Vec<u8>,
    is_purged: bool,
    purge_reported: bool,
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
    /// The returned guard automatically inserts the operation (and all operations added with [OperationLoggerGuard::push])
    /// during transaction committing.
    pub async fn begin<'a>(&self, operation: Operation<'a>) -> Result<OperationLoggerGuard<'a>, DbError> {
        let mut transaction = self.pool.begin().await?;

        // The scope must be resolved before any changes: the purged entity does not exist after purging.
        let OperationScope { group_id, entities } = operation.scope(&mut transaction).await?;

        Ok(OperationLoggerGuard {
            now: OffsetDateTime::now_utc(),
            group_id,
            operations: vec![(operation, entities)],
            transaction,
            keyring: Arc::clone(&self.keyring),
        })
    }

    /// Writes a new operation into a local database.
    ///
    /// This function should never be exported and should never be used outside of this module.
    async fn log(
        keyring: &Keyring,
        id: Uuid,
        group_id: Uuid,
        created_at: OffsetDateTime,
        operation: &Operation<'_>,
        entities: &[Uuid],
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        let operation = serde_json::to_string(operation)?;
        let checksum = keyring
            .checksum(group_id, operation.as_bytes())
            .ok_or(DbError::UnknownGroup(group_id))?;

        sqlx::query(
            "INSERT INTO operations (id, group_id, created_at, operation, checksum, is_purged, purge_reported)
            VALUES (?1, ?2, ?3, ?4, ?5, FALSE, FALSE)",
        )
        .bind(id)
        .bind(group_id)
        .bind(created_at)
        .bind(operation)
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
        group_id: Uuid,
        created_at: OffsetDateTime,
        checksum: &[u8],
        purge_reported: bool,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO operations (id, group_id, created_at, operation, checksum, is_purged, purge_reported)
            VALUES (?1, ?2, ?3, NULL, ?4, TRUE, ?5)",
        )
        .bind(id)
        .bind(group_id)
        .bind(created_at)
        .bind(checksum)
        .bind(purge_reported)
        .execute(&mut **transaction)
        .await?;

        Ok(())
    }
}

impl OperationDb for OperationLogger {
    async fn operations(&self, group_id: Uuid) -> Result<Vec<StoredOperation>, DbError> {
        let mut connection = self.pool.acquire().await?;

        let operations: Vec<PlainOperationRecord> = sqlx::query_as(
            "SELECT id, group_id, created_at, operation, checksum, is_purged, purge_reported FROM operations WHERE group_id = ?1",
        )
        .bind(group_id)
        .fetch_all(&mut *connection)
        .await?;

        let mut operations = operations
            .into_iter()
            .map(|operation| {
                let PlainOperationRecord {
                    id,
                    group_id,
                    created_at,
                    operation,
                    checksum,
                    is_purged,
                    purge_reported,
                } = operation;

                Result::<_, DbError>::Ok(StoredOperation {
                    id,
                    group_id,
                    created_at,
                    operation: operation
                        .map(|operation| serde_json::from_str::<OperationOwned>(&operation))
                        .transpose()?,
                    checksum,
                    is_purged,
                    purge_reported,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        // The database does not guarantee any rows order.
        operations.sort_by_key(|operation| (operation.created_at, operation.id));

        Ok(operations)
    }

    async fn apply_operation(
        &self,
        group_id: Uuid,
        operation: &OperationRecord<'_>,
    ) -> Result<AppliedOperation, DbError> {
        let mut transaction = self.pool.begin().await?;

        let OperationRecord {
            id,
            created_at,
            operation,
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

            let body = serde_json::to_string(operation)?;
            let checksum = self
                .keyring
                .checksum(group_id, body.as_bytes())
                .ok_or(DbError::UnknownGroup(group_id))?;

            // The sync server must be informed about the purged operation.
            Self::insert_purged(*id, group_id, *created_at, checksum.as_bytes(), false, &mut transaction).await?;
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

        let applied = operation.apply(group_id, *created_at, &mut transaction).await?;
        OperationLogger::log(
            &self.keyring,
            *id,
            group_id,
            *created_at,
            operation,
            &entities,
            &mut transaction,
        )
        .await?;

        transaction.commit().await?;

        Ok(applied)
    }

    async fn store_purged_operation(
        &self,
        group_id: Uuid,
        operation_id: Uuid,
        created_at: OffsetDateTime,
        checksum: &[u8],
    ) -> Result<(), DbError> {
        let mut transaction = self.pool.begin().await?;

        if Self::is_operation_exists(operation_id, &mut transaction).await? {
            // The local operation is purged by the remote purging.
            sqlx::query(
                "UPDATE operations SET operation = NULL, is_purged = TRUE, purge_reported = TRUE WHERE id = ?1 AND group_id = ?2",
            )
            .bind(operation_id)
            .bind(group_id)
            .execute(&mut *transaction)
            .await?;
        } else {
            Self::insert_purged(operation_id, group_id, created_at, checksum, true, &mut transaction).await?;
        }

        transaction.commit().await?;

        Ok(())
    }

    async fn unreported_purged_operations(&self, group_id: Uuid) -> Result<Vec<Uuid>, DbError> {
        let mut connection = self.pool.acquire().await?;

        let operations: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM operations WHERE group_id = ?1 AND is_purged = TRUE AND purge_reported = FALSE",
        )
        .bind(group_id)
        .fetch_all(&mut *connection)
        .await?;

        Ok(operations.into_iter().map(|(id,)| id).collect())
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

    async fn files(&self) -> Result<Vec<File>, DbError> {
        let mut connection = self.pool.acquire().await?;

        let files = SqliteDb::files(&mut connection).await?;

        Ok(files)
    }

    async fn file_by_id(&self, file_id: Uuid) -> Result<File, DbError> {
        let mut connection = self.pool.acquire().await?;

        let file = SqliteDb::file_by_id(file_id, &mut connection).await?;

        Ok(file)
    }

    async fn mark_file_as_uploaded(&self, file_id: Uuid) -> Result<(), DbError> {
        let mut transaction = self.pool.begin().await?;

        SqliteDb::mark_file_as_uploaded(file_id, &mut transaction).await?;

        transaction.commit().await?;

        Ok(())
    }
}

/// sqlx transaction wrapper for automatic user operation logging.
///
/// This guard automatically inserts operations during transaction committing.
///
/// INVARIANT: All operations belong to the same sync device group.
pub struct OperationLoggerGuard<'a> {
    now: OffsetDateTime,
    group_id: Uuid,
    /// Operations and entities they involve.
    operations: Vec<(Operation<'a>, Vec<Uuid>)>,
    transaction: SqliteTransaction<'static>,
    keyring: Arc<Keyring>,
}

impl<'a> OperationLoggerGuard<'a> {
    /// Returns the inner sqlx transaction.
    pub fn transaction(&mut self) -> &mut SqliteTransaction<'static> {
        &mut self.transaction
    }

    /// Returns the [OffsetDateTime] of the first operation.
    ///
    /// Operation datetime is the [OperationLoggerGuard] creation datetime.
    pub fn now(&self) -> OffsetDateTime {
        self.now
    }

    /// Returns the sync device group id of the operations.
    pub fn group_id(&self) -> Uuid {
        self.group_id
    }

    /// Adds one more operation to the transaction.
    ///
    /// Every next operation is created one nanosecond after the previous one, so operations order is deterministic.
    /// Returns the operation datetime.
    pub async fn push(&mut self, operation: Operation<'a>) -> Result<OffsetDateTime, DbError> {
        let OperationScope { group_id, entities } = operation.scope(&mut self.transaction).await?;

        if group_id != self.group_id {
            return Err(DbError::GroupMismatch {
                expected: self.group_id,
                actual: group_id,
            });
        }

        self.operations.push((operation, entities));

        Ok(operation_time(self.now, self.operations.len() - 1))
    }

    /// Commits the transaction.
    ///
    /// All operations will be automatically inserted in the local database.
    pub async fn commit(self) -> Result<(), DbError> {
        let OperationLoggerGuard {
            now,
            group_id,
            operations,
            mut transaction,
            keyring,
        } = self;

        for (index, (operation, entities)) in operations.iter().enumerate() {
            OperationLogger::log(
                &keyring,
                Uuid::new_v4(),
                group_id,
                operation_time(now, index),
                operation,
                entities,
                &mut transaction,
            )
            .await?;
        }
        transaction.commit().await?;

        Ok(())
    }
}

/// Returns the datetime of the operation with the given index in the transaction.
fn operation_time(now: OffsetDateTime, index: usize) -> OffsetDateTime {
    now + Duration::nanoseconds(i64::try_from(index).expect("operations count fits into i64"))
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
