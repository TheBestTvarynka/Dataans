use std::fs::File;
use std::path::{Path, PathBuf};

use common::DEFAULT_SPACE_AVATAR_ID;
use common::event::{DATA_EVENT, DataEvent};
use common::export::{Schema, SchemaV1};
use common::group::Id as GroupId;
use common::note::{CreateNoteOwned, FileStatus, Note, UpdateNote};
use common::space::{Avatar, CreateSpaceOwned, Id as SpaceId, Space, UpdateSpace};
use futures::future::try_join_all;
use serde_json;
use tauri::{Emitter, Runtime};

use crate::dataans::db::Db;
use crate::dataans::service::note::{NoteService, NoteServiceError};
use crate::dataans::service::space::{SpaceService, SpaceServiceError};
use crate::dataans::{DataansError, FileService};

fn emit_data_event<R: Runtime, E: Emitter<R>>(emitter: &E, event: DataEvent) -> Result<(), DataansError> {
    emitter.emit(DATA_EVENT, event)?;

    Ok(())
}

/// Imports exported spaces and notes into the sync device group.
///
/// Imported spaces keep their ids, so a space that already exists locally is updated (last write wins).
pub async fn import_v1<D: Db, R: Runtime, E: Emitter<R>>(
    schema_v1: SchemaV1,
    emitter: &E,
    group_id: GroupId,
    file_service: &FileService<D>,
    space_service: &SpaceService<D>,
    note_service: &NoteService<D>,
) -> Result<(), DataansError> {
    let space_futures = schema_v1.data.into_iter().map(|space_data| async move {
        let space = space_data.space;
        let notes = space_data.notes;

        let Space {
            id,
            group_id: _,
            name,
            created_at: _,
            updated_at,
            avatar,
            newest_note: _,
        } = space;

        match space_service.space_by_id(space.id).await {
            Err(SpaceServiceError::NotFound) => {
                // Every space is created with the default avatar. The avatar file can be registered only when the space exists.
                space_service
                    .create_space(CreateSpaceOwned {
                        id,
                        name: name.clone(),
                        group_id,
                    })
                    .await?;

                if avatar.id() != DEFAULT_SPACE_AVATAR_ID {
                    register_file(emitter, file_service, id, avatar_file(&avatar)).await?;
                    space_service.set_space_avatar(id, Some(avatar.id().into())).await?;
                }

                emit_data_event(
                    emitter,
                    DataEvent::SpaceAdded(space_service.space_by_id(space.id).await?),
                )?;
            }
            Ok(space) => {
                if space.updated_at < updated_at {
                    space_service.update_space(UpdateSpace { id, name }).await?;

                    let avatar_id = if avatar.id() == DEFAULT_SPACE_AVATAR_ID {
                        None
                    } else {
                        register_file(emitter, file_service, id, avatar_file(&avatar)).await?;
                        Some(avatar.id().into())
                    };
                    space_service.set_space_avatar(id, avatar_id).await?;

                    emit_data_event(
                        emitter,
                        DataEvent::SpaceAdded(space_service.space_by_id(space.id).await?),
                    )?;
                }
            }
            Err(err) => return Err(DataansError::from(err)),
        }

        let note_futures = notes.into_iter().map(|note| async move {
            let Note {
                id,
                text,
                created_at: _,
                updated_at,
                files,
                space_id,
            } = note;

            let files_futures = files
                .clone()
                .into_iter()
                .map(|file| register_file(emitter, file_service, space_id, file));

            try_join_all(files_futures).await?;

            match note_service.note_by_id(note.id).await {
                Err(NoteServiceError::NotFound) => {
                    note_service
                        .create_note(CreateNoteOwned {
                            id,
                            text,
                            space_id,
                            files,
                        })
                        .await?;

                    emit_data_event(emitter, DataEvent::NoteAdded(note_service.note_by_id(note.id).await?))?;
                }
                Ok(note) => {
                    if note.updated_at < updated_at {
                        note_service.update_note(UpdateNote { id, text }).await?;

                        // Imported files are attached to the note. Files that are not in the imported note are kept.
                        for file in files {
                            if !note.files.iter().any(|note_file| note_file.id == file.id) {
                                note_service.add_note_file(id, file.id).await?;
                            }
                        }

                        emit_data_event(emitter, DataEvent::NoteUpdated(note_service.note_by_id(note.id).await?))?;
                    }
                }
                Err(err) => return Err(DataansError::from(err)),
            }

            Ok::<(), DataansError>(())
        });

        try_join_all(note_futures).await?;

        Ok::<(), DataansError>(())
    });

    try_join_all(space_futures).await?;

    Ok(())
}

/// Converts the space avatar into the file.
fn avatar_file(avatar: &Avatar<'_>) -> common::note::File {
    let path = PathBuf::from(avatar.path());

    common::note::File {
        id: avatar.id().into(),
        name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        status: FileStatus::status_for_file(&path, false),
        path,
    }
}

/// Registers the file in the local database if it is not registered yet.
async fn register_file<D: Db, R: Runtime, E: Emitter<R>>(
    emitter: &E,
    file_service: &FileService<D>,
    space_id: SpaceId,
    file: common::note::File,
) -> Result<(), DataansError> {
    if file_service.file_by_id(file.id).await.is_err() {
        let file_id = file.id;
        file_service.register_file(space_id, file).await?;

        emit_data_event(emitter, DataEvent::FileAdded(file_service.file_by_id(file_id).await?))?;
    }

    Ok(())
}

pub async fn import<D: Db, R: Runtime, E: Emitter<R>>(
    emitter: &E,
    file_path: &Path,
    group_id: GroupId,
    file_service: &FileService<D>,
    space_service: &SpaceService<D>,
    note_service: &NoteService<D>,
) -> Result<(), DataansError> {
    let file = File::open(file_path)?;
    let schema: Schema = serde_json::from_reader(file)?;

    match schema {
        Schema::V1(schema_v1) => {
            import_v1(schema_v1, emitter, group_id, file_service, space_service, note_service).await
        }
    }
}
