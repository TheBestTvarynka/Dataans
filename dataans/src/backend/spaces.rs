use common::APP_PLUGIN_NAME;
use common::error::{CommandResult, CommandResultEmpty};
use common::note::FileId;
use common::space::{CreateSpace, DeleteSpace, Id as SpaceId, OwnedSpace, UpdateSpace};
use serde::Serialize;

use crate::backend::{EmptyArgs, invoke_command};

pub async fn list_spaces() -> CommandResult<Vec<OwnedSpace>> {
    invoke_command(&format!("plugin:{APP_PLUGIN_NAME}|list_spaces"), &EmptyArgs {}).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CreateSpaceArgs<'name> {
    space_data: CreateSpace<'name>,
}

pub async fn create_space(space_data: CreateSpace<'_>) -> CommandResult<OwnedSpace> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|create_space"),
        &CreateSpaceArgs { space_data },
    )
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateSpaceArgs<'name> {
    space_data: UpdateSpace<'name>,
}

pub async fn update_space(space_data: UpdateSpace<'_>) -> CommandResult<OwnedSpace> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|update_space"),
        &UpdateSpaceArgs { space_data },
    )
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeleteSpaceArgs {
    space_data: DeleteSpace,
}

pub async fn delete_space(space_data: DeleteSpace) -> CommandResultEmpty {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|delete_space"),
        &DeleteSpaceArgs { space_data },
    )
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SetSpaceAvatarArgs {
    space_id: SpaceId,
    avatar_id: Option<FileId>,
}

/// Sets the space avatar.
///
/// `None` avatar id means the default avatar.
pub async fn set_space_avatar(space_id: SpaceId, avatar_id: Option<FileId>) -> CommandResult<OwnedSpace> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|set_space_avatar"),
        &SetSpaceAvatarArgs { space_id, avatar_id },
    )
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PurgeSpaceArgs {
    space_id: SpaceId,
}

pub async fn purge_space(space_id: SpaceId) -> CommandResultEmpty {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|purge_space"),
        &PurgeSpaceArgs { space_id },
    )
    .await
}
