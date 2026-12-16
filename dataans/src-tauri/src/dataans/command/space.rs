use common::error::{CommandResult, CommandResultEmpty};
use common::note::FileId;
use common::space::{CreateSpaceOwned, DeleteSpace, Id as SpaceId, OwnedSpace, UpdateSpace};
use tauri::State;

use crate::dataans::DataansState;

#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn list_spaces(state: State<'_, DataansState>) -> CommandResult<Vec<OwnedSpace>> {
    Ok(state.space_service.spaces().await?)
}

#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn create_space(state: State<'_, DataansState>, space_data: CreateSpaceOwned) -> CommandResult<OwnedSpace> {
    Ok(state.space_service.create_space(space_data).await?)
}

#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn update_space(
    state: State<'_, DataansState>,
    space_data: UpdateSpace<'static>,
) -> CommandResult<OwnedSpace> {
    Ok(state.space_service.update_space(space_data).await?)
}

/// Sets the space avatar.
///
/// `None` avatar id means the default avatar.
#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn set_space_avatar(
    state: State<'_, DataansState>,
    space_id: SpaceId,
    avatar_id: Option<FileId>,
) -> CommandResult<OwnedSpace> {
    Ok(state.space_service.set_space_avatar(space_id, avatar_id).await?)
}

#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn delete_space(state: State<'_, DataansState>, space_data: DeleteSpace) -> CommandResultEmpty {
    Ok(state.space_service.delete_space(space_data).await?)
}

#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn purge_space(state: State<'_, DataansState>, space_id: SpaceId) -> CommandResultEmpty {
    Ok(state.space_service.purge_space(space_id).await?)
}
