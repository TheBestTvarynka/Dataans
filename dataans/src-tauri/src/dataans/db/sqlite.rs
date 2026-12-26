use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use common::group::{Color, Id as GroupId};
use common::note::{FileId, Id as NoteId};
use common::space::Id as SpaceId;
use sqlx::{Sqlite, SqliteConnection, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use super::*;

macro_rules! group_columns {
    () => {
        "id, name, master_key, color, created_at, updated_at"
    };
}
macro_rules! space_columns {
    () => {
        "id, group_id, name, avatar_id, created_at, updated_at, is_deleted"
    };
}
macro_rules! note_columns {
    () => {
        "id, text, created_at, updated_at, space_id, is_deleted"
    };
}
macro_rules! file_columns {
    () => {
        "id, space_id, name, path, created_at, updated_at, is_deleted, is_uploaded"
    };
}

/// Selects non-deleted files attached to the note.
const NOTE_FILES: &str = "SELECT files.id, files.space_id, files.name, files.path, files.created_at, files.updated_at, files.is_deleted, files.is_uploaded
    FROM files
        INNER JOIN notes_files ON files.id = notes_files.file_id
    WHERE notes_files.note_id = ?1 AND notes_files.is_removed = FALSE AND files.is_deleted = FALSE";

pub struct SqliteDb {
    pool: Arc<OperationLogger>,
}

impl SqliteDb {
    pub fn new(pool: Arc<OperationLogger>) -> Self {
        Self { pool }
    }
}

impl SqliteDb {
    pub async fn groups(connection: &mut SqliteConnection) -> Result<Vec<Group>, DbError> {
        let groups = sqlx::query_as(concat!("SELECT ", group_columns!(), " FROM groups"))
            .fetch_all(&mut *connection)
            .await?;

        Ok(groups)
    }

    pub async fn group_by_id(group_id: GroupId, connection: &mut SqliteConnection) -> Result<Group, DbError> {
        let group = sqlx::query_as(concat!("SELECT ", group_columns!(), " FROM groups WHERE id = ?1"))
            .bind(group_id.inner())
            .fetch_one(&mut *connection)
            .await?;

        Ok(group)
    }

    pub async fn add_group(group: &Group, transaction: &mut Transaction<'_, Sqlite>) -> Result<(), DbError> {
        use dataans_crypto::secrecy::ExposeSecret;

        let Group {
            id,
            name,
            master_key,
            color,
            created_at,
            updated_at,
        } = group;

        sqlx::query(
            "INSERT INTO groups (id, name, master_key, color, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )
        .bind(id)
        .bind(name)
        .bind(master_key.expose_secret().as_slice())
        .bind(color)
        .bind(created_at)
        .bind(updated_at)
        .execute(&mut **transaction)
        .await?;

        Ok(())
    }

    /// Sets the group color if the current color is older than `now` (last write wins).
    ///
    /// Returns `true` if the color was changed.
    pub async fn set_group_color(
        group_id: GroupId,
        color: &Color,
        now: OffsetDateTime,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<bool, DbError> {
        let group = SqliteDb::group_by_id(group_id, transaction).await?;

        if now <= group.updated_at {
            return Ok(false);
        }

        sqlx::query("UPDATE groups SET color = ?1, updated_at = ?2 WHERE id = ?3")
            .bind(color.as_ref())
            .bind(now)
            .bind(group_id.inner())
            .execute(&mut **transaction)
            .await?;

        Ok(true)
    }

    /// Removes the group and all its data from the local database.
    ///
    /// All group data (spaces, notes, files, operations, purged entities) is removed by foreign key cascades.
    /// Returns paths of all removed group files, so the caller can remove them from the file system.
    pub async fn remove_group(
        group_id: GroupId,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<Vec<String>, DbError> {
        let group_id = group_id.inner();

        let files: Vec<(String,)> = sqlx::query_as(
            "SELECT files.path FROM files INNER JOIN spaces ON files.space_id = spaces.id WHERE spaces.group_id = ?1",
        )
        .bind(group_id)
        .fetch_all(&mut **transaction)
        .await?;

        let result = sqlx::query("DELETE FROM groups WHERE id = ?1")
            .bind(group_id)
            .execute(&mut **transaction)
            .await?;

        if result.rows_affected() == 0 {
            return Err(DbError::SqlxError(sqlx::Error::RowNotFound));
        }

        Ok(files.into_iter().map(|(path,)| path).collect())
    }

    pub async fn remove_note_inner(
        note_id: NoteId,
        now: OffsetDateTime,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        let note_id = note_id.inner();

        let note_files: Vec<File> = sqlx::query_as(NOTE_FILES)
            .bind(note_id)
            .fetch_all(&mut **transaction)
            .await?;

        // We keep `notes_files` records, because we implement soft deletion.
        for file in note_files {
            sqlx::query!(
                "UPDATE files SET is_deleted = TRUE, updated_at = ?1 WHERE id = ?2",
                now,
                file.id
            )
            .execute(&mut **transaction)
            .await?;
        }

        sqlx::query!(
            "UPDATE notes SET is_deleted = TRUE, updated_at = ?1 WHERE id = ?2",
            now,
            note_id
        )
        .execute(&mut **transaction)
        .await?;

        Ok(())
    }

    /// Returns the space by its id.
    ///
    /// The same as [SqliteDb::space_by_id] but returns the space even if deleted.
    pub async fn absolute_space_by_id(space_id: SpaceId, connection: &mut SqliteConnection) -> Result<Space, DbError> {
        let space = sqlx::query_as(concat!("SELECT ", space_columns!(), " FROM spaces WHERE id = ?1"))
            .bind(space_id.inner())
            .fetch_one(&mut *connection)
            .await?;

        Ok(space)
    }

    /// Returns the space [newest note](common::space::Space::newest_note) date.
    ///
    /// Works for deleted spaces too, because a note deletion can be synced after its space deletion.
    pub async fn space_newest_note(
        space_id: SpaceId,
        connection: &mut SqliteConnection,
    ) -> Result<OffsetDateTime, DbError> {
        // The maximum is computed on decoded dates rather than with SQL `MAX`.
        // Dates are stored as text with a variable number of fractional digits, so their text order can differ from their time order.
        let dates: Vec<(OffsetDateTime,)> = sqlx::query_as(
            "SELECT created_at FROM spaces WHERE id = ?1
            UNION ALL
            SELECT created_at FROM notes WHERE space_id = ?1 AND is_deleted = FALSE",
        )
        .bind(space_id.inner())
        .fetch_all(&mut *connection)
        .await?;

        // The space row is always selected if the space exists.
        dates
            .into_iter()
            .map(|(created_at,)| created_at)
            .max()
            .ok_or(DbError::SqlxError(sqlx::Error::RowNotFound))
    }

    /// Returns the [newest note](common::space::Space::newest_note) date for every non-deleted space.
    ///
    /// It exists so that listing spaces costs one query instead of one query per space.
    pub async fn spaces_newest_note(
        connection: &mut SqliteConnection,
    ) -> Result<HashMap<SpaceId, OffsetDateTime>, DbError> {
        // See [SqliteDb::space_newest_note] for why the maximum is not computed with SQL `MAX`.
        let dates: Vec<(Uuid, OffsetDateTime)> = sqlx::query_as(
            "SELECT id, created_at FROM spaces WHERE is_deleted = FALSE
            UNION ALL
            SELECT space_id, created_at FROM notes WHERE is_deleted = FALSE",
        )
        .fetch_all(&mut *connection)
        .await?;

        let mut newest_notes = HashMap::new();
        for (space_id, created_at) in dates {
            newest_notes
                .entry(SpaceId::from(space_id))
                .and_modify(|newest_note: &mut OffsetDateTime| *newest_note = (*newest_note).max(created_at))
                .or_insert(created_at);
        }

        Ok(newest_notes)
    }

    /// Returns the space by its id. Returns an error if the space is deleted.
    pub async fn space_by_id(space_id: SpaceId, connection: &mut SqliteConnection) -> Result<Space, DbError> {
        let space = sqlx::query_as(concat!(
            "SELECT ",
            space_columns!(),
            " FROM spaces WHERE id = ?1 AND is_deleted = FALSE"
        ))
        .bind(space_id.inner())
        .fetch_one(&mut *connection)
        .await?;

        Ok(space)
    }

    /// Adds the space to the local database.
    ///
    /// The space is always created with the default avatar.
    pub async fn add_space(
        space: &Space,
        now: OffsetDateTime,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        let Space {
            id,
            group_id,
            name,
            avatar_id: _,
            created_at: _,
            updated_at: _,
            is_deleted: _,
        } = space;

        sqlx::query!(
            "INSERT INTO spaces (id, group_id, name, avatar_id, avatar_updated_at, created_at, updated_at) VALUES (?1, ?2, ?3, NULL, ?4, ?4, ?4)",
            id,
            group_id,
            name,
            now,
        )
        .execute(&mut **transaction)
        .await?;

        Ok(())
    }

    /// Updates the space name and deletion status.
    ///
    /// The space avatar is not changed. Use [SqliteDb::set_space_avatar] instead.
    pub async fn update_space(
        space: &Space,
        now: OffsetDateTime,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        let Space {
            id,
            group_id: _,
            name,
            avatar_id: _,
            created_at: _,
            updated_at: _,
            is_deleted,
        } = space;

        sqlx::query!(
            "UPDATE spaces SET name = ?1, updated_at = ?2, is_deleted = ?3 WHERE id = ?4",
            name,
            now,
            is_deleted,
            id,
        )
        .execute(&mut **transaction)
        .await?;

        Ok(())
    }

    /// Sets the space avatar if the current avatar is older than `now` (last write wins).
    ///
    /// `None` means the default avatar.
    /// Returns `true` if the avatar was changed.
    pub async fn set_space_avatar(
        space_id: SpaceId,
        avatar_id: Option<FileId>,
        now: OffsetDateTime,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<bool, DbError> {
        let space_id = space_id.inner();
        let avatar_id = avatar_id.map(|avatar_id| avatar_id.inner());

        let (avatar_updated_at,): (OffsetDateTime,) =
            sqlx::query_as("SELECT avatar_updated_at FROM spaces WHERE id = ?1")
                .bind(space_id)
                .fetch_one(&mut **transaction)
                .await?;

        if avatar_updated_at >= now {
            return Ok(false);
        }

        sqlx::query!(
            "UPDATE spaces SET avatar_id = ?1, avatar_updated_at = ?2 WHERE id = ?3",
            avatar_id,
            now,
            space_id,
        )
        .execute(&mut **transaction)
        .await?;

        Ok(true)
    }

    /// Soft-deletes the space, its notes, and its files.
    pub async fn remove_space(
        space_id: SpaceId,
        now: OffsetDateTime,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        // Fails with `RowNotFound` if the space does not exist or is already deleted.
        Self::space_by_id(space_id, &mut *transaction).await?;

        let space_id = space_id.inner();

        let notes: Vec<Note> = sqlx::query_as(concat!(
            "SELECT ",
            note_columns!(),
            " FROM notes WHERE space_id = ?1 AND is_deleted = FALSE"
        ))
        .bind(space_id)
        .fetch_all(&mut **transaction)
        .await?;

        for note in notes {
            SqliteDb::remove_note_inner(note.id.into(), now, transaction).await?;
        }

        sqlx::query!(
            "UPDATE spaces SET is_deleted = TRUE, updated_at = ?1 WHERE id = ?2",
            now,
            space_id
        )
        .execute(&mut **transaction)
        .await?;

        sqlx::query!(
            "UPDATE files SET is_deleted = TRUE, updated_at = ?1 WHERE space_id = ?2 AND is_deleted = FALSE",
            now,
            space_id
        )
        .execute(&mut **transaction)
        .await?;

        Ok(())
    }

    /// Returns the note by its id.
    ///
    /// The same as [SqliteDb::note_by_id] but returns the note even if deleted.
    pub async fn absolute_note_by_id(note_id: NoteId, connection: &mut SqliteConnection) -> Result<Note, DbError> {
        let note = sqlx::query_as(concat!("SELECT ", note_columns!(), " FROM notes WHERE id = ?1"))
            .bind(note_id.inner())
            .fetch_one(&mut *connection)
            .await?;

        Ok(note)
    }

    /// Returns the note by its id. Returns an error if the note is deleted.
    pub async fn note_by_id(note_id: NoteId, connection: &mut SqliteConnection) -> Result<Note, DbError> {
        let note = sqlx::query_as(concat!(
            "SELECT ",
            note_columns!(),
            " FROM notes WHERE id = ?1 AND is_deleted = FALSE"
        ))
        .bind(note_id.inner())
        .fetch_one(&mut *connection)
        .await?;

        Ok(note)
    }

    pub async fn add_note(
        note: &Note,
        now: OffsetDateTime,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        let Note {
            id,
            text,
            created_at: _,
            updated_at: _,
            space_id,
            is_deleted: _,
        } = note;

        sqlx::query!(
            "INSERT INTO notes (id, text, created_at, updated_at, space_id) VALUES (?1, ?2, ?3, ?4, ?5)",
            id,
            text,
            now,
            now,
            space_id,
        )
        .execute(&mut **transaction)
        .await?;

        Ok(())
    }

    pub async fn update_note(
        note: &Note,
        now: OffsetDateTime,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        let Note {
            id,
            text,
            created_at: _,
            updated_at: _,
            space_id: _,
            is_deleted,
        } = note;

        sqlx::query!(
            "UPDATE notes SET text = ?1, updated_at = ?2, is_deleted = ?3 WHERE id = ?4",
            text,
            now,
            is_deleted,
            id,
        )
        .execute(&mut **transaction)
        .await?;

        Ok(())
    }

    /// Returns the file by its id.
    ///
    /// The same as [SqliteDb::file_by_id] but returns the file even if deleted.
    pub async fn absolute_file_by_id(file_id: FileId, connection: &mut SqliteConnection) -> Result<File, DbError> {
        let file = sqlx::query_as(concat!("SELECT ", file_columns!(), " FROM files WHERE id = ?1"))
            .bind(file_id.inner())
            .fetch_one(&mut *connection)
            .await?;

        Ok(file)
    }

    /// Returns the file by its id. Returns an error if the file is deleted.
    pub async fn file_by_id(file_id: FileId, connection: &mut SqliteConnection) -> Result<File, DbError> {
        let file = sqlx::query_as(concat!(
            "SELECT ",
            file_columns!(),
            " FROM files WHERE id = ?1 AND is_deleted = FALSE"
        ))
        .bind(file_id.inner())
        .fetch_one(&mut *connection)
        .await?;

        Ok(file)
    }

    pub async fn mark_file_as_uploaded(
        file_id: FileId,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        let file_id = file_id.inner();

        sqlx::query!("UPDATE files SET is_uploaded = TRUE WHERE id = ?1", file_id)
            .execute(&mut **transaction)
            .await?;

        Ok(())
    }

    /// Returns non-deleted files attached to the note.
    pub async fn note_files(note_id: NoteId, connection: &mut SqliteConnection) -> Result<Vec<File>, DbError> {
        let files = sqlx::query_as(NOTE_FILES)
            .bind(note_id.inner())
            .fetch_all(&mut *connection)
            .await?;

        Ok(files)
    }

    /// Returns files that were attached to the deleted note when it was deleted.
    ///
    /// The note deletion marks note files as deleted too, but keeps their `notes_files` records.
    /// Files removed from the note before its deletion are not returned.
    pub async fn deleted_note_files(note_id: NoteId, connection: &mut SqliteConnection) -> Result<Vec<File>, DbError> {
        let files = sqlx::query_as(
            "SELECT files.id, files.space_id, files.name, files.path, files.created_at, files.updated_at, files.is_deleted, files.is_uploaded
            FROM files INNER JOIN notes_files ON files.id = notes_files.file_id
            WHERE notes_files.note_id = ?1 AND notes_files.is_removed = FALSE",
        )
        .bind(note_id.inner())
        .fetch_all(&mut *connection)
        .await?;

        Ok(files)
    }

    /// Returns non-deleted files attached to non-deleted space notes.
    ///
    /// Space avatars and files of draft notes are not attached to any note, so they are not returned.
    pub async fn space_files(
        space_id: SpaceId,
        connection: &mut SqliteConnection,
    ) -> Result<Vec<(File, NoteId)>, DbError> {
        #[derive(sqlx::FromRow)]
        struct SpaceFile {
            #[sqlx(flatten)]
            file: File,
            note_id: Uuid,
        }

        let files: Vec<SpaceFile> = sqlx::query_as(
            "SELECT files.id, files.space_id, files.name, files.path, files.created_at, files.updated_at, files.is_deleted, files.is_uploaded, notes.id AS note_id
            FROM files
                INNER JOIN notes_files ON files.id = notes_files.file_id
                INNER JOIN notes ON notes.id = notes_files.note_id
            WHERE notes.space_id = ?1 AND notes.is_deleted = FALSE AND notes_files.is_removed = FALSE AND files.is_deleted = FALSE",
        )
        .bind(space_id.inner())
        .fetch_all(&mut *connection)
        .await?;

        Ok(files.into_iter().map(|file| (file.file, file.note_id.into())).collect())
    }

    /// Returns the note the file is attached to (or was attached to).
    pub async fn file_note(file_id: FileId, connection: &mut SqliteConnection) -> Result<Option<NoteFile>, DbError> {
        let note_file = sqlx::query_as("SELECT note_id, file_id, is_removed FROM notes_files WHERE file_id = ?1")
            .bind(file_id.inner())
            .fetch_optional(&mut *connection)
            .await?;

        Ok(note_file)
    }

    pub async fn add_file(
        file: &File,
        now: OffsetDateTime,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        let File {
            id,
            space_id,
            name,
            path,
            created_at: _,
            updated_at: _,
            is_deleted: _,
            is_uploaded,
        } = file;

        sqlx::query!(
            "INSERT INTO files (id, space_id, name, path, created_at, updated_at, is_uploaded) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            id,
            space_id,
            name,
            path,
            now,
            now,
            is_uploaded,
        )
        .execute(&mut **transaction)
        .await?;

        Ok(())
    }

    pub async fn remove_file(
        file_id: FileId,
        now: OffsetDateTime,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        let file_id = file_id.inner();

        sqlx::query!(
            "UPDATE files SET is_deleted = TRUE, updated_at = ?1 WHERE id = ?2",
            now,
            file_id
        )
        .execute(&mut **transaction)
        .await?;

        Ok(())
    }

    /// Attaches the file to the note.
    ///
    /// The file is attached at most to one note, and a file removed from a note is never reattached.
    /// So, the file is not attached if it already has a record in the `notes_files` table.
    /// Returns `true` if the file was attached.
    pub async fn add_note_file(
        note_id: NoteId,
        file_id: FileId,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<bool, DbError> {
        let note_id = note_id.inner();
        let file_id = file_id.inner();

        let result = sqlx::query!(
            "INSERT OR IGNORE INTO notes_files (note_id, file_id, is_removed) VALUES (?1, ?2, FALSE)",
            note_id,
            file_id,
        )
        .execute(&mut **transaction)
        .await?;

        Ok(0 < result.rows_affected())
    }

    /// Removes the file from the note.
    ///
    /// The `notes_files` record is kept (with `is_removed = TRUE`), so the file is never reattached.
    /// If the file is not attached yet (the `RemoveNoteFile` operation is applied before the `AddNoteFile` one),
    /// the record is created, so the later `AddNoteFile` operation is ignored.
    pub async fn remove_note_file(
        note_id: NoteId,
        file_id: FileId,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        let note_id = note_id.inner();
        let file_id = file_id.inner();

        sqlx::query!(
            "INSERT INTO notes_files (note_id, file_id, is_removed) VALUES (?1, ?2, TRUE)
            ON CONFLICT(file_id) DO UPDATE SET is_removed = TRUE WHERE note_id = excluded.note_id",
            note_id,
            file_id,
        )
        .execute(&mut **transaction)
        .await?;

        Ok(())
    }

    pub async fn files(connection: &mut SqliteConnection) -> Result<Vec<File>, DbError> {
        let files = sqlx::query_as(concat!(
            "SELECT ",
            file_columns!(),
            " FROM files WHERE is_deleted = FALSE"
        ))
        .fetch_all(&mut *connection)
        .await?;

        Ok(files)
    }

    /// Returns non-deleted files of the group spaces.
    pub async fn group_files(group_id: GroupId, connection: &mut SqliteConnection) -> Result<Vec<File>, DbError> {
        let files = sqlx::query_as(
            "SELECT files.id, files.space_id, files.name, files.path, files.created_at, files.updated_at, files.is_deleted, files.is_uploaded
            FROM files INNER JOIN spaces ON files.space_id = spaces.id
            WHERE spaces.group_id = ?1 AND files.is_deleted = FALSE",
        )
        .bind(group_id.inner())
        .fetch_all(&mut *connection)
        .await?;

        Ok(files)
    }

    /// Returns `true` if at least one of the entities is purged.
    pub async fn is_any_purged(entity_ids: &[Uuid], connection: &mut SqliteConnection) -> Result<bool, DbError> {
        for entity_id in entity_ids {
            let (count,): (i64,) = sqlx::query_as("SELECT COUNT(id) FROM purged WHERE id = ?1")
                .bind(entity_id)
                .fetch_one(&mut *connection)
                .await?;

            if 0 < count {
                return Ok(true);
            }
        }

        Ok(false)
    }

    /// Purges the file: removes it from the local database.
    ///
    /// * Spaces that use the file as an avatar get the default avatar.
    /// * The file is detached from its note.
    /// * The file id is added to the `purged` table.
    /// * Bodies of all file operations are wiped out.
    ///
    /// Purging a missing file is not an error: it may be purged before it is created (e.g. during the sync).
    pub async fn purge_file(
        file_id: FileId,
        group_id: GroupId,
        now: OffsetDateTime,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<PurgedData, DbError> {
        let files: Vec<File> = sqlx::query_as(concat!("SELECT ", file_columns!(), " FROM files WHERE id = ?1"))
            .bind(file_id.inner())
            .fetch_all(&mut **transaction)
            .await?;
        let notes: Vec<(Uuid,)> = sqlx::query_as("SELECT note_id FROM notes_files WHERE file_id = ?1")
            .bind(file_id.inner())
            .fetch_all(&mut **transaction)
            .await?;

        let spaces = Self::purge_files(&files, transaction).await?;
        Self::purge_entities_operations(group_id, &[file_id.inner()], now, transaction).await?;
        // The file may not exist locally, but it may be uploaded by another device.
        Self::track_purged_files(group_id, &[file_id.inner()], transaction).await?;

        Ok(PurgedData {
            files,
            spaces_with_default_avatar: spaces,
            updated_notes: notes.into_iter().map(|(note_id,)| note_id.into()).collect(),
        })
    }

    /// Purges the note and all its files (including the removed ones).
    ///
    /// Purging a missing note is not an error: it may be purged before it is created (e.g. during the sync).
    pub async fn purge_note(
        note_id: NoteId,
        group_id: GroupId,
        now: OffsetDateTime,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<PurgedData, DbError> {
        let files: Vec<File> = sqlx::query_as(
            "SELECT files.id, files.space_id, files.name, files.path, files.created_at, files.updated_at, files.is_deleted, files.is_uploaded
            FROM files INNER JOIN notes_files ON files.id = notes_files.file_id
            WHERE notes_files.note_id = ?1",
        )
        .bind(note_id.inner())
        .fetch_all(&mut **transaction)
        .await?;

        let spaces = Self::purge_files(&files, transaction).await?;

        sqlx::query("DELETE FROM notes WHERE id = ?1")
            .bind(note_id.inner())
            .execute(&mut **transaction)
            .await?;

        let entities = files
            .iter()
            .map(|file| file.id)
            .chain([note_id.inner()])
            .collect::<Vec<_>>();
        Self::purge_entities_operations(group_id, &entities, now, transaction).await?;
        Self::track_purged_files(
            group_id,
            &files.iter().map(|file| file.id).collect::<Vec<_>>(),
            transaction,
        )
        .await?;

        Ok(PurgedData {
            files,
            spaces_with_default_avatar: spaces,
            updated_notes: Vec::new(),
        })
    }

    /// Purges the space and all its notes and files.
    ///
    /// Space notes, files, and their relations are removed by foreign key cascades.
    /// Purging a missing space is not an error: it may be purged before it is created (e.g. during the sync).
    pub async fn purge_space(
        space_id: SpaceId,
        group_id: GroupId,
        now: OffsetDateTime,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<PurgedData, DbError> {
        let files: Vec<File> = sqlx::query_as(concat!("SELECT ", file_columns!(), " FROM files WHERE space_id = ?1"))
            .bind(space_id.inner())
            .fetch_all(&mut **transaction)
            .await?;
        let notes: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM notes WHERE space_id = ?1")
            .bind(space_id.inner())
            .fetch_all(&mut **transaction)
            .await?;

        sqlx::query("DELETE FROM spaces WHERE id = ?1")
            .bind(space_id.inner())
            .execute(&mut **transaction)
            .await?;

        let entities = files
            .iter()
            .map(|file| file.id)
            .chain(notes.into_iter().map(|(note_id,)| note_id))
            .chain([space_id.inner()])
            .collect::<Vec<_>>();
        Self::purge_entities_operations(group_id, &entities, now, transaction).await?;
        Self::track_purged_files(
            group_id,
            &files.iter().map(|file| file.id).collect::<Vec<_>>(),
            transaction,
        )
        .await?;

        Ok(PurgedData {
            files,
            spaces_with_default_avatar: Vec::new(),
            updated_notes: Vec::new(),
        })
    }

    /// Removes files from the local database.
    ///
    /// Note file relations are removed and space avatars are reset to the default one by foreign key cascades.
    /// Returns ids of spaces that used one of the files as an avatar. They have the default avatar now.
    async fn purge_files(files: &[File], transaction: &mut Transaction<'_, Sqlite>) -> Result<Vec<SpaceId>, DbError> {
        let mut spaces = Vec::new();

        for file in files {
            let file_spaces: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM spaces WHERE avatar_id = ?1")
                .bind(file.id)
                .fetch_all(&mut **transaction)
                .await?;
            spaces.extend(file_spaces.into_iter().map(|(space_id,)| SpaceId::from(space_id)));

            sqlx::query("DELETE FROM files WHERE id = ?1")
                .bind(file.id)
                .execute(&mut **transaction)
                .await?;
        }

        Ok(spaces)
    }

    /// Adds entities to the `purged` table and wipes out bodies of all their operations.
    ///
    /// Operation rows, ids, and checksums are kept.
    ///
    /// INVARIANT: `Purge*` operations are linked only to the purged entity, which is already purged.
    /// So, this function never wipes out `Purge*` operations.
    pub async fn purge_entities_operations(
        group_id: GroupId,
        entity_ids: &[Uuid],
        now: OffsetDateTime,
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        for entity_id in entity_ids {
            sqlx::query("INSERT OR IGNORE INTO purged (id, group_id, purged_at) VALUES (?1, ?2, ?3)")
                .bind(entity_id)
                .bind(group_id.inner())
                .bind(now)
                .execute(&mut **transaction)
                .await?;

            sqlx::query(
                "UPDATE operations SET operation = NULL, is_purged = TRUE
                WHERE is_purged = FALSE AND id IN (SELECT operation_id FROM entities WHERE entity_id = ?1)",
            )
            .bind(entity_id)
            .execute(&mut **transaction)
            .await?;
        }

        Ok(())
    }

    /// Remembers purged files, so the sync process deletes them from the sync server.
    async fn track_purged_files(
        group_id: GroupId,
        file_ids: &[Uuid],
        transaction: &mut Transaction<'_, Sqlite>,
    ) -> Result<(), DbError> {
        for file_id in file_ids {
            sqlx::query("INSERT OR IGNORE INTO purged_files (id, group_id) VALUES (?1, ?2)")
                .bind(file_id)
                .bind(group_id.inner())
                .execute(&mut **transaction)
                .await?;
        }

        Ok(())
    }
}

impl Db for SqliteDb {
    #[instrument(skip(self))]
    async fn groups(&self) -> Result<Vec<Group>, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        SqliteDb::groups(&mut connection).await
    }

    #[instrument(skip(self))]
    async fn group_by_id(&self, group_id: GroupId) -> Result<Group, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        SqliteDb::group_by_id(group_id, &mut connection).await
    }

    #[instrument(skip(self))]
    async fn create_group(&self, group: &Group) -> Result<(), DbError> {
        let mut transaction = self.pool.begin_untracked().await?;

        SqliteDb::add_group(group, &mut transaction).await?;
        transaction.commit().await?;

        Ok(())
    }

    #[instrument(ret, skip(self))]
    async fn set_group_color(&self, group_id: GroupId, color: &Color) -> Result<(), DbError> {
        let mut transaction = self
            .pool
            .begin(Operation::SetGroupColor {
                group_id,
                color: Cow::Borrowed(color),
            })
            .await?;
        let now = transaction.now();

        SqliteDb::set_group_color(group_id, color, now, transaction.transaction()).await?;
        transaction.commit().await?;

        Ok(())
    }

    #[instrument(ret, skip(self))]
    async fn remove_group(&self, group_id: GroupId) -> Result<Vec<String>, DbError> {
        let mut transaction = self.pool.begin_untracked().await?;

        let files = SqliteDb::remove_group(group_id, &mut transaction).await?;
        transaction.commit().await?;

        Ok(files)
    }

    #[instrument(ret, skip(self))]
    async fn files(&self) -> Result<Vec<File>, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        let files = SqliteDb::files(&mut connection).await?;

        Ok(files)
    }

    #[instrument(ret, skip(self))]
    async fn file_by_id(&self, file_id: FileId) -> Result<File, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        SqliteDb::file_by_id(file_id, &mut connection).await
    }

    #[instrument(ret, skip(self))]
    async fn absolute_file_by_id(&self, file_id: FileId) -> Result<File, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        SqliteDb::absolute_file_by_id(file_id, &mut connection).await
    }

    #[instrument(ret, skip(self))]
    async fn file_note(&self, file_id: FileId) -> Result<Option<NoteFile>, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        SqliteDb::file_note(file_id, &mut connection).await
    }

    #[instrument(ret, skip(self))]
    async fn space_files(&self, space_id: SpaceId) -> Result<Vec<(File, NoteId)>, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        SqliteDb::space_files(space_id, &mut connection).await
    }

    #[instrument(ret, skip(self))]
    async fn add_file(&self, file: &File) -> Result<(), DbError> {
        let mut transaction = self.pool.begin(Operation::CreateFile(Cow::Borrowed(file))).await?;
        let now = transaction.now();

        Self::add_file(file, now, transaction.transaction()).await?;
        transaction.commit().await?;

        Ok(())
    }

    #[instrument(ret, skip(self))]
    async fn remove_file(&self, file_id: FileId) -> Result<(), DbError> {
        let mut transaction = self.pool.begin(Operation::DeleteFile(file_id)).await?;
        let now = transaction.now();

        SqliteDb::remove_file(file_id, now, transaction.transaction()).await?;
        transaction.commit().await?;

        Ok(())
    }

    #[instrument(ret, skip(self))]
    async fn purge_file(&self, file_id: FileId) -> Result<PurgedData, DbError> {
        let mut transaction = self.pool.begin(Operation::PurgeFile(file_id)).await?;
        let now = transaction.now();
        let group_id = transaction.group_id();

        let purged = SqliteDb::purge_file(file_id, group_id, now, transaction.transaction()).await?;
        transaction.commit().await?;

        Ok(purged)
    }

    #[instrument(ret, skip(self))]
    async fn spaces(&self) -> Result<Vec<Space>, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        let spaces = sqlx::query_as(concat!(
            "SELECT ",
            space_columns!(),
            " FROM spaces WHERE is_deleted = FALSE"
        ))
        .fetch_all(&mut *connection)
        .await?;

        Ok(spaces)
    }

    #[instrument(ret, skip(self))]
    async fn space_newest_note(&self, space_id: SpaceId) -> Result<OffsetDateTime, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        SqliteDb::space_newest_note(space_id, &mut connection).await
    }

    #[instrument(ret, skip(self))]
    async fn spaces_newest_note(&self) -> Result<HashMap<SpaceId, OffsetDateTime>, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        SqliteDb::spaces_newest_note(&mut connection).await
    }

    #[instrument(ret, skip(self))]
    async fn space_by_id(&self, space_id: SpaceId) -> Result<Space, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        SqliteDb::space_by_id(space_id, &mut connection).await
    }

    #[instrument(ret, skip(self))]
    async fn create_space(&self, space: &Space) -> Result<(), DbError> {
        let mut transaction = self.pool.begin(Operation::CreateSpace(Cow::Borrowed(space))).await?;
        let now = transaction.now();

        SqliteDb::add_space(space, now, transaction.transaction()).await?;
        transaction.commit().await?;

        Ok(())
    }

    #[instrument(ret, skip(self))]
    async fn remove_space(&self, space_id: SpaceId) -> Result<(), DbError> {
        let mut transaction = self.pool.begin(Operation::DeleteSpace(space_id)).await?;
        let now = transaction.now();

        SqliteDb::remove_space(space_id, now, transaction.transaction()).await?;
        transaction.commit().await?;

        Ok(())
    }

    #[instrument(ret, skip(self))]
    async fn update_space(&self, space: &Space) -> Result<(), DbError> {
        let mut transaction = self.pool.begin(Operation::UpdateSpace(Cow::Borrowed(space))).await?;
        let now = transaction.now();

        SqliteDb::update_space(space, now, transaction.transaction()).await?;
        transaction.commit().await?;

        Ok(())
    }

    #[instrument(ret, skip(self))]
    async fn set_space_avatar(&self, space_id: SpaceId, avatar_id: Option<FileId>) -> Result<(), DbError> {
        let mut transaction = self
            .pool
            .begin(Operation::SetSpaceAvatar { space_id, avatar_id })
            .await?;
        let now = transaction.now();

        SqliteDb::set_space_avatar(space_id, avatar_id, now, transaction.transaction()).await?;
        transaction.commit().await?;

        Ok(())
    }

    #[instrument(ret, skip(self))]
    async fn purge_space(&self, space_id: SpaceId) -> Result<PurgedData, DbError> {
        let mut transaction = self.pool.begin(Operation::PurgeSpace(space_id)).await?;
        let now = transaction.now();
        let group_id = transaction.group_id();

        let purged = SqliteDb::purge_space(space_id, group_id, now, transaction.transaction()).await?;
        transaction.commit().await?;

        Ok(purged)
    }

    #[instrument(ret, skip(self))]
    async fn notes(&self) -> Result<Vec<Note>, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        let notes = sqlx::query_as(concat!(
            "SELECT ",
            note_columns!(),
            " FROM notes WHERE is_deleted = FALSE"
        ))
        .fetch_all(&mut *connection)
        .await?;

        Ok(notes)
    }

    #[instrument(ret, skip(self))]
    async fn space_notes(&self, space_id: SpaceId) -> Result<Vec<Note>, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        let notes = sqlx::query_as(concat!(
            "SELECT ",
            note_columns!(),
            " FROM notes WHERE space_id = ?1 AND is_deleted = FALSE"
        ))
        .bind(space_id.inner())
        .fetch_all(&mut *connection)
        .await?;

        Ok(notes)
    }

    #[instrument(ret, skip(self))]
    async fn deleted_space_notes(&self, space_id: SpaceId) -> Result<Vec<Note>, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        let notes = sqlx::query_as(concat!(
            "SELECT ",
            note_columns!(),
            " FROM notes WHERE space_id = ?1 AND is_deleted = TRUE"
        ))
        .bind(space_id.inner())
        .fetch_all(&mut *connection)
        .await?;

        Ok(notes)
    }

    #[instrument(ret, skip(self))]
    async fn note_by_id(&self, note_id: NoteId) -> Result<Note, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        SqliteDb::note_by_id(note_id, &mut connection).await
    }

    #[instrument(ret, skip(self))]
    async fn create_note(&self, note: &Note) -> Result<(), DbError> {
        let mut transaction = self.pool.begin(Operation::CreateNote(Cow::Borrowed(note))).await?;
        let now = transaction.now();

        SqliteDb::add_note(note, now, transaction.transaction()).await?;
        transaction.commit().await?;

        Ok(())
    }

    #[instrument(ret, skip(self))]
    async fn remove_note(&self, note_id: NoteId) -> Result<(), DbError> {
        let mut transaction = self.pool.begin(Operation::DeleteNote(note_id)).await?;
        let now = transaction.now();

        SqliteDb::remove_note_inner(note_id, now, transaction.transaction()).await?;
        transaction.commit().await?;

        Ok(())
    }

    #[instrument(ret, skip(self))]
    async fn update_note(&self, note: &Note) -> Result<(), DbError> {
        let mut transaction = self.pool.begin(Operation::UpdateNote(Cow::Borrowed(note))).await?;
        let now = transaction.now();

        SqliteDb::update_note(note, now, transaction.transaction()).await?;
        transaction.commit().await?;

        Ok(())
    }

    #[instrument(ret, skip(self))]
    async fn add_note_file(&self, note_id: NoteId, file_id: FileId) -> Result<(), DbError> {
        let mut transaction = self.pool.begin(Operation::AddNoteFile { note_id, file_id }).await?;

        SqliteDb::add_note_file(note_id, file_id, transaction.transaction()).await?;
        transaction.commit().await?;

        Ok(())
    }

    #[instrument(ret, skip(self))]
    async fn remove_note_file(&self, note_id: NoteId, file_id: FileId) -> Result<(), DbError> {
        let mut transaction = self.pool.begin(Operation::RemoveNoteFile { note_id, file_id }).await?;

        SqliteDb::remove_note_file(note_id, file_id, transaction.transaction()).await?;
        transaction.commit().await?;

        Ok(())
    }

    #[instrument(ret, skip(self))]
    async fn purge_note(&self, note_id: NoteId) -> Result<PurgedData, DbError> {
        let mut transaction = self.pool.begin(Operation::PurgeNote(note_id)).await?;
        let now = transaction.now();
        let group_id = transaction.group_id();

        let purged = SqliteDb::purge_note(note_id, group_id, now, transaction.transaction()).await?;
        transaction.commit().await?;

        Ok(purged)
    }

    #[instrument(ret, skip(self))]
    async fn note_files(&self, note_id: NoteId) -> Result<Vec<File>, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        SqliteDb::note_files(note_id, &mut connection).await
    }

    #[instrument(ret, skip(self))]
    async fn deleted_note_files(&self, note_id: NoteId) -> Result<Vec<File>, DbError> {
        let mut connection = self.pool.read_only_connection().await?;

        SqliteDb::deleted_note_files(note_id, &mut connection).await
    }

    #[instrument(level = "trace", ret, skip(self))]
    async fn note_operations(&self, note_id: NoteId) -> Result<Vec<StoredOperation>, DbError> {
        self.pool.note_operations(note_id).await
    }
}
