use common::APP_PLUGIN_NAME;
use common::error::{CommandResult, CommandResultEmpty};
use common::group::{Color, CreateGroup, Group, Id as GroupId};
use futures::StreamExt;
use serde::Serialize;

use crate::backend::sync::event;
use crate::backend::{EmptyArgs, invoke_command};

/// An event name for group list changes.
///
/// The app info window emits it after the group creation, deletion, or color change,
/// so the main window can reload groups and spaces.
const GROUPS_UPDATED_EVENT: &str = "groups-updated";

pub async fn list_groups() -> CommandResult<Vec<Group>> {
    invoke_command(&format!("plugin:{APP_PLUGIN_NAME}|list_groups"), &EmptyArgs {}).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CreateGroupArgs {
    group_data: CreateGroup,
}

pub async fn create_group(group_data: CreateGroup) -> CommandResult<Group> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|create_group"),
        &CreateGroupArgs { group_data },
    )
    .await
}

/// Adds the device to the existing group registered on the sync server.
///
/// The group data is downloaded by the group synchronization.
pub async fn join_group(group_data: CreateGroup) -> CommandResult<Group> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|join_group"),
        &CreateGroupArgs { group_data },
    )
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GroupIdArgs {
    group_id: GroupId,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SetGroupColorArgs {
    group_id: GroupId,
    color: Color,
}

/// Sets the group color.
pub async fn set_group_color(group_id: GroupId, color: Color) -> CommandResultEmpty {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|set_group_color"),
        &SetGroupColorArgs { group_id, color },
    )
    .await
}

/// The device leaves the group: the group and all its data are removed locally.
pub async fn leave_group(group_id: GroupId) -> CommandResultEmpty {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|leave_group"),
        &GroupIdArgs { group_id },
    )
    .await
}

/// Deletes (purges) the group on the sync server, then removes it locally.
pub async fn delete_group(group_id: GroupId) -> CommandResultEmpty {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|delete_group"),
        &GroupIdArgs { group_id },
    )
    .await
}

/// Notifies all app windows that the group list has changed.
pub async fn emit_groups_updated() -> CommandResultEmpty {
    event::emit(GROUPS_UPDATED_EVENT, &GROUPS_UPDATED_EVENT).await
}

/// Calls `on_update` every time the group list changes in any app window.
pub async fn on_groups_updated(on_update: impl Fn()) -> CommandResultEmpty {
    let mut events = event::listen::<String>(GROUPS_UPDATED_EVENT).await?;

    while events.next().await.is_some() {
        on_update();
    }

    Ok(())
}
