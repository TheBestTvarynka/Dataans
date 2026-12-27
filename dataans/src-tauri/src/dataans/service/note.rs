use std::cmp::Reverse;
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use common::error::CommandError;
use common::note::{
    CreateNoteOwned, File, FileId, Id as NoteId, Note, NoteFullOwned, NoteOperation, NoteOperationKind, NoteVersion,
    OwnedNote, UpdateNote,
};
use common::space::Id as SpaceId;
use futures::future::try_join_all;
use thiserror::Error;
use time::OffsetDateTime;

use crate::dataans::DataansError;
use crate::dataans::db::model::Note as NoteModel;
use crate::dataans::db::{Db, DbError, NoteFile, Operation};
use crate::dataans::service::space::SpaceService;
use crate::dataans::service::{map_file_model_to_file, remove_files};

#[derive(Debug, Error)]
pub enum NoteServiceError {
    #[error(transparent)]
    DbError(DbError),

    #[error("not found")]
    NotFound,

    #[error("file {0} does not belong to the note space")]
    FileFromAnotherSpace(FileId),

    #[error("file {0} is attached to another note")]
    FileAttachedToAnotherNote(FileId),

    #[error("file {0} was removed from the note and can not be attached again")]
    FileRemovedFromNote(FileId),

    #[error("file {0} is not attached to the note")]
    FileNotAttached(FileId),
}

impl From<DbError> for NoteServiceError {
    fn from(err: DbError) -> Self {
        if let DbError::SqlxError(sqlx::Error::RowNotFound) = err {
            Self::NotFound
        } else {
            Self::DbError(err)
        }
    }
}

impl From<NoteServiceError> for CommandError {
    fn from(error: NoteServiceError) -> Self {
        DataansError::NoteService(error).into()
    }
}

type NoteServiceResult<T> = Result<T, NoteServiceError>;

pub struct NoteService<D> {
    db: Arc<D>,
    space_service: Arc<SpaceService<D>>,
    files_path: Arc<Path>,
}

impl<D: Db> NoteService<D> {
    pub fn new(db: Arc<D>, space_service: Arc<SpaceService<D>>, files_path: Arc<Path>) -> Self {
        Self {
            db,
            space_service,
            files_path,
        }
    }

    pub async fn map_note_model_to_note(note: NoteModel, db: &D, files_path: &Path) -> NoteServiceResult<OwnedNote> {
        let NoteModel {
            id,
            text,
            space_id,
            created_at,
            updated_at,
            is_deleted,
        } = note;

        let files = if is_deleted {
            db.deleted_note_files(id.into()).await?
        } else {
            db.note_files(id.into()).await?
        };
        let files = files
            .into_iter()
            .map(|file| map_file_model_to_file(file, files_path))
            .collect();

        Ok(OwnedNote {
            id: id.into(),
            text: text.into(),
            space_id: space_id.into(),
            created_at: created_at.into(),
            updated_at: updated_at.into(),
            files,
        })
    }

    /// Returns all space notes.
    ///
    /// INVARIANT: Notes are sorted by creation time from the oldest to the newest.
    pub async fn space_notes(&self, space_id: SpaceId) -> NoteServiceResult<Vec<OwnedNote>> {
        let mut notes = self.db.space_notes(space_id).await?;
        // The database does not guarantee any rows order.
        notes.sort_by_key(|note| note.created_at);

        // `try_join_all` preserves the input order.
        let notes = try_join_all(
            notes
                .into_iter()
                .map(|note| Self::map_note_model_to_note(note, &self.db, &self.files_path)),
        )
        .await?;

        Ok(notes)
    }

    /// Returns deleted (but not purged) space notes.
    ///
    /// Notes have files that were attached to them when they were deleted.
    ///
    /// INVARIANT: Notes are sorted by creation time from the newest to the oldest.
    pub async fn deleted_space_notes(&self, space_id: SpaceId) -> NoteServiceResult<Vec<OwnedNote>> {
        // Fails with `NotFound` if the space does not exist or is deleted.
        self.db.space_by_id(space_id).await?;

        let mut notes = self.db.deleted_space_notes(space_id).await?;
        // The database does not guarantee any rows order.
        notes.sort_by_key(|note| Reverse(note.created_at));

        // `try_join_all` preserves the input order.
        try_join_all(
            notes
                .into_iter()
                .map(|note| Self::map_note_model_to_note(note, &self.db, &self.files_path)),
        )
        .await
    }

    /// Returns all notes.
    ///
    /// INVARIANT: Notes are sorted by creation time from the oldest to the newest.
    pub async fn notes(&self) -> NoteServiceResult<Vec<OwnedNote>> {
        let mut notes = self.db.notes().await?;
        // The database does not guarantee any rows order.
        notes.sort_by_key(|note| note.created_at);

        // `try_join_all` preserves the input order.
        let notes = try_join_all(
            notes
                .into_iter()
                .map(|note| Self::map_note_model_to_note(note, &self.db, &self.files_path)),
        )
        .await?;

        Ok(notes)
    }

    pub async fn note_by_id(&self, id: NoteId) -> NoteServiceResult<OwnedNote> {
        let note_model = self.db.note_by_id(id).await?;

        Self::map_note_model_to_note(note_model, &self.db, &self.files_path).await
    }

    /// Creates the note and attaches files to it.
    ///
    /// Every file must belong to the note space and must not be attached to another note (now or before).
    /// The note creation and every file attachment are separate operations.
    pub async fn create_note(&self, note: CreateNoteOwned) -> NoteServiceResult<OwnedNote> {
        let CreateNoteOwned {
            id,
            text,
            files,
            space_id,
        } = note;

        // All files are checked before the note creation, so the note is not created with invalid files.
        for file in &files {
            self.check_file_space(file.id, space_id).await?;

            if self.db.file_note(file.id).await?.is_some() {
                return Err(NoteServiceError::FileAttachedToAnotherNote(file.id));
            }
        }

        let created_at = OffsetDateTime::now_utc();
        self.db
            .create_note(&NoteModel::new(
                id.inner(),
                text.into(),
                created_at,
                created_at,
                space_id.inner(),
            ))
            .await?;

        for file in files {
            self.db.add_note_file(id, file.id).await?;
        }

        self.note_by_id(id).await
    }

    /// Updates the note text.
    ///
    /// Note files are attached and removed by [NoteService::add_note_file] and [NoteService::remove_note_file].
    /// Nothing is changed if the text is the same.
    pub async fn update_note(&self, note: UpdateNote<'static>) -> NoteServiceResult<OwnedNote> {
        let UpdateNote { id: note_id, text } = note;

        let note = self.db.note_by_id(note_id).await?;

        let text = String::from(text);
        if note.text != text {
            self.db
                .update_note(&NoteModel {
                    text,
                    updated_at: OffsetDateTime::now_utc(),
                    ..note
                })
                .await?;
        }

        self.note_by_id(note_id).await
    }

    /// Attaches the file to the note.
    ///
    /// The file must belong to the note space and must not be attached to another note.
    /// A file removed from the note can not be attached again.
    /// Nothing is changed if the file is already attached to the note.
    pub async fn add_note_file(&self, note_id: NoteId, file_id: FileId) -> NoteServiceResult<OwnedNote> {
        let note = self.db.note_by_id(note_id).await?;
        self.check_file_space(file_id, note.space_id.into()).await?;

        match self.db.file_note(file_id).await? {
            None => self.db.add_note_file(note_id, file_id).await?,
            Some(NoteFile {
                note_id: file_note_id,
                is_removed,
                ..
            }) if file_note_id == note_id.inner() => {
                if is_removed {
                    return Err(NoteServiceError::FileRemovedFromNote(file_id));
                }

                debug!(?note_id, ?file_id, "The file is already attached to the note");
            }
            Some(_) => return Err(NoteServiceError::FileAttachedToAnotherNote(file_id)),
        }

        self.note_by_id(note_id).await
    }

    /// Removes the file from the note.
    ///
    /// The file itself is not deleted.
    pub async fn remove_note_file(&self, note_id: NoteId, file_id: FileId) -> NoteServiceResult<OwnedNote> {
        // Fails with `NotFound` if the note does not exist or is deleted.
        self.db.note_by_id(note_id).await?;

        match self.db.file_note(file_id).await? {
            Some(NoteFile {
                note_id: file_note_id,
                is_removed: false,
                ..
            }) if file_note_id == note_id.inner() => {
                self.db.remove_note_file(note_id, file_id).await?;
            }
            _ => return Err(NoteServiceError::FileNotAttached(file_id)),
        }

        self.note_by_id(note_id).await
    }

    /// Checks that the file exists and belongs to the space.
    async fn check_file_space(&self, file_id: FileId, space_id: SpaceId) -> NoteServiceResult<()> {
        let file = self.db.file_by_id(file_id).await?;

        if file.space_id != space_id.inner() {
            return Err(NoteServiceError::FileFromAnotherSpace(file_id));
        }

        Ok(())
    }

    pub async fn delete_note(&self, note_id: NoteId) -> NoteServiceResult<()> {
        self.db.remove_note(note_id).await?;

        Ok(())
    }

    /// Purges the note: wipes out the note, all its files, and all their operations.
    ///
    /// Read more: [Sync Device Groups][1], section "Purging".
    ///
    /// [1]: ../../../../../doc/sync_groups.md#purging
    pub async fn purge_note(&self, note_id: NoteId) -> NoteServiceResult<()> {
        let purged = self.db.purge_note(note_id).await?;

        remove_files(&self.files_path, purged.files.iter().map(|file| file.path.as_str()));

        Ok(())
    }

    /// Returns the note history: all operations that involve the note.
    ///
    /// Deleted notes have a history too. The history of a purged note has no texts and files.
    ///
    /// INVARIANT: Operations are sorted by creation time from the oldest to the newest.
    pub async fn note_history(&self, note_id: NoteId) -> NoteServiceResult<Vec<NoteOperation>> {
        let operations = self.db.note_operations(note_id).await?;
        // Every note has at least the creation operation.
        if operations.is_empty() {
            return Err(NoteServiceError::NotFound);
        }

        let mut history = Vec::with_capacity(operations.len());
        // Files attached to the note at the moment of the current operation.
        let mut files = Vec::<File>::new();
        let mut removed_files = HashSet::new();

        for operation in operations {
            let kind = match operation.operation {
                Some(Operation::CreateNote(note)) => NoteOperationKind::Create(NoteVersion {
                    text: note.into_owned().text.into(),
                    files: files.clone(),
                }),
                Some(Operation::UpdateNote(note)) => NoteOperationKind::Update(NoteVersion {
                    text: note.into_owned().text.into(),
                    files: files.clone(),
                }),
                Some(Operation::DeleteNote(_)) => NoteOperationKind::Delete,
                Some(Operation::AddNoteFile { file_id, .. }) => {
                    let file = self.history_file(file_id).await?;
                    // A removed file is never reattached.
                    // Device clocks may differ, so the file removal may be older than its attachment.
                    if !removed_files.contains(&file_id) {
                        files.push(file.clone());
                    }

                    NoteOperationKind::AddFile(file)
                }
                Some(Operation::RemoveNoteFile { file_id, .. }) => {
                    files.retain(|file| file.id != file_id);
                    removed_files.insert(file_id);

                    NoteOperationKind::RemoveFile(self.history_file(file_id).await?)
                }
                Some(Operation::PurgeNote(_)) => NoteOperationKind::Purge,
                None => NoteOperationKind::Purged,
                Some(operation) => {
                    warn!(operation = operation.name(), "Unexpected note operation");

                    continue;
                }
            };

            history.push(NoteOperation {
                created_at: operation.created_at.into(),
                kind,
            });
        }

        Ok(history)
    }

    /// Returns the file mentioned in the note history.
    ///
    /// The file may be already deleted or removed from the note.
    /// It always exists in the database: purging the file also purges operations that mention it.
    async fn history_file(&self, file_id: FileId) -> NoteServiceResult<File> {
        let file = self.db.absolute_file_by_id(file_id).await?;

        Ok(map_file_model_to_file(file, &self.files_path))
    }

    pub async fn search_notes_in_space(
        &self,
        query: &str,
        space_id: SpaceId,
    ) -> Result<Vec<NoteFullOwned>, DataansError> {
        try_join_all(
            self.space_notes(space_id)
                .await?
                .into_iter()
                .filter(|note| note.text.as_ref().contains(query))
                .map(|note| async move {
                    let Note {
                        id,
                        text,
                        created_at,
                        updated_at,
                        space_id,
                        files,
                    } = note;
                    Result::<NoteFullOwned, DataansError>::Ok(NoteFullOwned {
                        id,
                        text,
                        created_at,
                        updated_at,
                        files,
                        space: self.space_service.space_by_id(space_id).await?,
                    })
                }),
        )
        .await
    }

    pub async fn search_notes(&self, query: &str) -> Result<Vec<NoteFullOwned>, DataansError> {
        try_join_all(
            self.notes()
                .await?
                .into_iter()
                .filter(|note| note.text.as_ref().contains(query))
                .map(|note| async move {
                    let Note {
                        id,
                        text,
                        created_at,
                        updated_at,
                        space_id,
                        files,
                    } = note;
                    Result::<NoteFullOwned, DataansError>::Ok(NoteFullOwned {
                        id,
                        text,
                        created_at,
                        updated_at,
                        files,
                        space: self.space_service.space_by_id(space_id).await?,
                    })
                }),
        )
        .await
    }
}
