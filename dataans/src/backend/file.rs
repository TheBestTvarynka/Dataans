use std::path::Path;

use common::APP_PLUGIN_NAME;
use common::error::{CommandResult, CommandResultEmpty};
use common::note::{File, FileId, SpaceFile};
use common::space::Id as SpaceId;
use serde::Serialize;

use crate::backend::invoke_command;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileIdArgs {
    id: FileId,
}

pub async fn delete_file(id: FileId) -> CommandResultEmpty {
    invoke_command(&format!("plugin:{APP_PLUGIN_NAME}|delete_file"), &FileIdArgs { id }).await
}

pub async fn purge_file(id: FileId) -> CommandResultEmpty {
    invoke_command(&format!("plugin:{APP_PLUGIN_NAME}|purge_file"), &FileIdArgs { id }).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SpaceIdArgs {
    space_id: SpaceId,
}

/// Returns files attached to space notes, from the newest to the oldest.
pub async fn list_space_files(space_id: SpaceId) -> CommandResult<Vec<SpaceFile>> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|list_space_files"),
        &SpaceIdArgs { space_id },
    )
    .await
}

/// Asks the user to select files and copies them to the space.
///
/// Returns an empty list if the user cancels the file selection.
pub async fn pick_files(space_id: SpaceId) -> CommandResult<Vec<File>> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|pick_files"),
        &SpaceIdArgs { space_id },
    )
    .await
}

pub async fn pick_avatar(space_id: SpaceId) -> CommandResult<Option<File>> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|pick_avatar"),
        &SpaceIdArgs { space_id },
    )
    .await
}

pub async fn load_clipboard_image(space_id: SpaceId) -> CommandResult<File> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|handle_clipboard_image"),
        &SpaceIdArgs { space_id },
    )
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SafeFileAsArgs {
    file: File,
}

pub async fn save_file_as(file: File) -> CommandResultEmpty {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|save_file_as"),
        &SafeFileAsArgs { file },
    )
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FilePath<'path> {
    path: &'path Path,
}

pub async fn open(path: &Path) {
    let _: CommandResultEmpty = invoke_command("open", &FilePath { path }).await;
}

pub async fn reveal(path: &Path) {
    let _: CommandResultEmpty = invoke_command("reveal", &FilePath { path }).await;
}
