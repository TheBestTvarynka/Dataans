use common::error::{CommandResult, CommandResultEmpty};
use common::note::{CreateNoteOwned, FileId, Id as NoteId, NoteFullOwned, NoteOperation, OwnedNote, UpdateNote};
use common::space::Id as SpaceId;
use tauri::State;

use crate::dataans::DataansState;

#[instrument(ret, skip(state))]
#[tauri::command]
pub async fn list_notes(state: State<'_, DataansState>, space_id: SpaceId) -> CommandResult<Vec<OwnedNote>> {
    Ok(state.note_service.space_notes(space_id).await?)
}

/// Returns deleted (but not purged) space notes, from the newest to the oldest.
#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn list_deleted_notes(state: State<'_, DataansState>, space_id: SpaceId) -> CommandResult<Vec<OwnedNote>> {
    Ok(state.note_service.deleted_space_notes(space_id).await?)
}

#[instrument(ret, skip(state))]
#[tauri::command]
pub async fn create_note(state: State<'_, DataansState>, note: CreateNoteOwned) -> CommandResult<OwnedNote> {
    Ok(state.note_service.create_note(note).await?)
}

#[instrument(ret, skip(state))]
#[tauri::command]
pub async fn update_note(state: State<'_, DataansState>, note_data: UpdateNote<'static>) -> CommandResult<OwnedNote> {
    Ok(state.note_service.update_note(note_data).await?)
}

#[instrument(ret, skip(state))]
#[tauri::command]
pub async fn add_note_file(
    state: State<'_, DataansState>,
    note_id: NoteId,
    file_id: FileId,
) -> CommandResult<OwnedNote> {
    Ok(state.note_service.add_note_file(note_id, file_id).await?)
}

#[instrument(ret, skip(state))]
#[tauri::command]
pub async fn remove_note_file(
    state: State<'_, DataansState>,
    note_id: NoteId,
    file_id: FileId,
) -> CommandResult<OwnedNote> {
    Ok(state.note_service.remove_note_file(note_id, file_id).await?)
}

#[instrument(ret, skip(state))]
#[tauri::command]
pub async fn delete_note(state: State<'_, DataansState>, note_id: NoteId) -> CommandResultEmpty {
    Ok(state.note_service.delete_note(note_id).await?)
}

#[instrument(ret, skip(state))]
#[tauri::command]
pub async fn purge_note(state: State<'_, DataansState>, note_id: NoteId) -> CommandResultEmpty {
    Ok(state.note_service.purge_note(note_id).await?)
}

/// Returns all note operations, from the oldest to the newest.
#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn note_history(state: State<'_, DataansState>, note_id: NoteId) -> CommandResult<Vec<NoteOperation>> {
    Ok(state.note_service.note_history(note_id).await?)
}

#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn search_notes_in_space(
    state: State<'_, DataansState>,
    query: String,
    space_id: SpaceId,
) -> CommandResult<Vec<NoteFullOwned>> {
    Ok(state.note_service.search_notes_in_space(&query, space_id).await?)
}

#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn search_notes(state: State<'_, DataansState>, query: String) -> CommandResult<Vec<NoteFullOwned>> {
    Ok(state.note_service.search_notes(&query).await?)
}
