use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use common::error::CommandError;
use common::note::{CreateNoteOwned, File, FileStatus, Id as NoteId, Note, NoteFullOwned, OwnedNote, UpdateNote};
use common::space::Id as SpaceId;
use futures::future::try_join_all;
use thiserror::Error;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::dataans::DataansError;
use crate::dataans::db::model::{File as FileModel, Note as NoteModel};
use crate::dataans::db::{Db, DbError, NoteFile, NoteUpdate};
use crate::dataans::service::remove_files;
use crate::dataans::service::space::SpaceService;

#[derive(Debug, Error)]
pub enum NoteServiceError {
    #[error(transparent)]
    DbError(DbError),

    #[error("not found")]
    NotFound,

    #[error("file {0} does not belong to the note space")]
    FileFromAnotherSpace(Uuid),

    #[error("file {0} is attached to another note")]
    FileAttachedToAnotherNote(Uuid),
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
            is_deleted: _,
        } = note;

        let files = db
            .note_files(id)
            .await?
            .into_iter()
            .map(|file| {
                let FileModel {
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

                File {
                    id: id.into(),
                    name,
                    path,
                    status,
                }
            })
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
        let mut notes = self.db.space_notes(space_id.inner()).await?;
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
        let note_model = self.db.note_by_id(id.inner()).await?;

        Self::map_note_model_to_note(note_model, &self.db, &self.files_path).await
    }

    /// Creates the note and attaches files to it.
    ///
    /// Every file must belong to the note space and must not be attached to another note (now or before).
    pub async fn create_note(&self, note: CreateNoteOwned) -> NoteServiceResult<OwnedNote> {
        let CreateNoteOwned {
            id,
            text,
            files,
            space_id,
        } = note;

        let created_at = OffsetDateTime::now_utc();
        let files = files.iter().map(|file| *file.id.as_ref()).collect::<Vec<_>>();
        let files = self.files_to_attach(id.inner(), space_id.inner(), &files).await?;

        self.db
            .create_note(
                &NoteModel::new(id.inner(), text.into(), created_at, created_at, space_id.inner()),
                &files,
            )
            .await?;

        self.note_by_id(id).await
    }

    /// Updates the note text and its files.
    ///
    /// The text change, every attached file, and every removed file are recorded as separate operations.
    /// Files removed from the note before are silently skipped: a removed file is never reattached.
    pub async fn update_note(&self, note: UpdateNote<'static>) -> NoteServiceResult<OwnedNote> {
        let UpdateNote {
            id: note_id,
            text,
            files,
        } = note;

        let note = self.db.note_by_id(note_id.inner()).await?;

        let current_files = self
            .db
            .note_files(note.id)
            .await?
            .into_iter()
            .map(|file| file.id)
            .collect::<HashSet<_>>();
        let new_files = files.iter().map(|file| *file.id.as_ref()).collect::<HashSet<_>>();

        let added_files = new_files.difference(&current_files).copied().collect::<Vec<_>>();
        let added_files = self.files_to_attach(note.id, note.space_id, &added_files).await?;
        let removed_files = current_files.difference(&new_files).copied().collect::<Vec<_>>();

        let text = String::from(text);
        let new_note = (note.text != text).then(|| NoteModel {
            text,
            updated_at: OffsetDateTime::now_utc(),
            ..note.clone()
        });

        self.db
            .update_note(NoteUpdate {
                note_id: note.id,
                note: new_note.as_ref(),
                added_files: &added_files,
                removed_files: &removed_files,
            })
            .await?;

        self.note_by_id(note_id).await
    }

    /// Returns files that can be attached to the note.
    ///
    /// Every file must belong to the note space and must not be attached to another note.
    /// Files removed from the note or already attached to it are skipped.
    async fn files_to_attach(&self, note_id: Uuid, space_id: Uuid, files: &[Uuid]) -> NoteServiceResult<Vec<Uuid>> {
        let mut files_to_attach = Vec::new();

        for &file_id in files {
            let file = self.db.file_by_id(file_id).await?;

            if file.space_id != space_id {
                return Err(NoteServiceError::FileFromAnotherSpace(file_id));
            }

            match self.db.file_note(file_id).await? {
                None => files_to_attach.push(file_id),
                Some(NoteFile {
                    note_id: file_note_id, ..
                }) if file_note_id == note_id => {
                    debug!(
                        ?note_id,
                        ?file_id,
                        "The file is already attached to the note or removed from it"
                    );
                }
                Some(_) => return Err(NoteServiceError::FileAttachedToAnotherNote(file_id)),
            }
        }

        Ok(files_to_attach)
    }

    pub async fn delete_note(&self, note_id: NoteId) -> NoteServiceResult<()> {
        self.db.remove_note(note_id.inner()).await?;

        Ok(())
    }

    /// Purges the note: wipes out the note, all its files, and all their operations.
    ///
    /// Read more: [Sync Device Groups][1], section "Purging".
    ///
    /// [1]: ../../../../../doc/sync_groups.md#purging
    pub async fn purge_note(&self, note_id: NoteId) -> NoteServiceResult<()> {
        let purged = self.db.purge_note(note_id.inner()).await?;

        remove_files(&self.files_path, purged.files.iter().map(|file| file.path.as_str()));

        Ok(())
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
