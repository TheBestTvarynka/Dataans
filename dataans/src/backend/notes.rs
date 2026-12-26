use common::APP_PLUGIN_NAME;
use common::error::{CommandResult, CommandResultEmpty};
use common::note::{CreateNote, FileId, Id as NoteId, NoteFullOwned, NoteOperation, OwnedNote, UpdateNote};
use common::space::Id as SpaceId;
use serde::Serialize;

use crate::backend::invoke_command;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListNotesArgs {
    pub space_id: SpaceId,
}

pub async fn list_notes(space_id: SpaceId) -> CommandResult<Vec<OwnedNote>> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|list_notes"),
        &ListNotesArgs { space_id },
    )
    .await
}

/// Returns deleted (but not purged) space notes, from the newest to the oldest.
pub async fn list_deleted_notes(space_id: SpaceId) -> CommandResult<Vec<OwnedNote>> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|list_deleted_notes"),
        &ListNotesArgs { space_id },
    )
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CreateNoteArgs<'text> {
    pub note: CreateNote<'text>,
}

pub async fn create_note(note: CreateNote<'_>) -> CommandResult<OwnedNote> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|create_note"),
        &CreateNoteArgs { note },
    )
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateNoteArgs<'text> {
    pub note_data: UpdateNote<'text>,
}

pub async fn update_note(note_data: UpdateNote<'_>) -> CommandResult<OwnedNote> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|update_note"),
        &UpdateNoteArgs { note_data },
    )
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NoteIdArgs {
    pub note_id: NoteId,
}

pub async fn delete_note(note_id: NoteId) -> CommandResultEmpty {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|delete_note"),
        &NoteIdArgs { note_id },
    )
    .await
}

pub async fn purge_note(note_id: NoteId) -> CommandResultEmpty {
    invoke_command(&format!("plugin:{APP_PLUGIN_NAME}|purge_note"), &NoteIdArgs { note_id }).await
}

/// Returns all note operations, from the oldest to the newest.
pub async fn note_history(note_id: NoteId) -> CommandResult<Vec<NoteOperation>> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|note_history"),
        &NoteIdArgs { note_id },
    )
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NoteFileArgs {
    note_id: NoteId,
    file_id: FileId,
}

pub async fn add_note_file(note_id: NoteId, file_id: FileId) -> CommandResult<OwnedNote> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|add_note_file"),
        &NoteFileArgs { note_id, file_id },
    )
    .await
}

pub async fn remove_note_file(note_id: NoteId, file_id: FileId) -> CommandResult<OwnedNote> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|remove_note_file"),
        &NoteFileArgs { note_id, file_id },
    )
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SearchNotesInSpaceArgs<'query> {
    pub space_id: SpaceId,
    pub query: &'query str,
}

pub async fn search_notes_in_space(space_id: SpaceId, query: &str) -> CommandResult<Vec<NoteFullOwned>> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|search_notes_in_space"),
        &SearchNotesInSpaceArgs { space_id, query },
    )
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SearchNotesArgs<'query> {
    pub query: &'query str,
}

pub async fn search_notes(query: &str) -> CommandResult<Vec<NoteFullOwned>> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|search_notes"),
        &SearchNotesArgs { query },
    )
    .await
}
