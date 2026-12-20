use common::error::{CommandResult, CommandResultEmpty};
use common::group::{Color, CreateGroup, Group, Id as GroupId};
use tauri::State;

use crate::dataans::DataansState;

#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn list_groups(state: State<'_, DataansState>) -> CommandResult<Vec<Group>> {
    Ok(state.group_service.groups().await?)
}

/// Creates a new sync device group.
///
/// The group password is never stored and never logged.
#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn create_group(state: State<'_, DataansState>, group_data: CreateGroup) -> CommandResult<Group> {
    Ok(state.group_service.create_group(group_data).await?)
}

/// Sets the sync device group color.
///
/// The color must be a CSS hex color in the `#rrggbb` format.
#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn set_group_color(state: State<'_, DataansState>, group_id: GroupId, color: Color) -> CommandResultEmpty {
    Ok(state.group_service.set_group_color(group_id, color).await?)
}

/// The device leaves the sync device group: the group and all its data are removed locally.
///
/// The group data on the sync server is not changed.
#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn leave_group(state: State<'_, DataansState>, group_id: GroupId) -> CommandResultEmpty {
    Ok(state.group_service.leave_group(group_id).await?)
}

/// Deletes (purges) the sync device group on the sync server, then removes it locally.
///
/// The user must be signed in. Other devices can not synchronize the deleted group anymore.
#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn delete_group(state: State<'_, DataansState>, group_id: GroupId) -> CommandResultEmpty {
    let client = state.web_service.client()?;

    Ok(state.group_service.delete_group(&client, group_id).await?)
}

/// Adds the device to the existing sync device group.
///
/// The group must be registered on the sync server, so the user must be signed in.
/// The group data is downloaded by the group synchronization (`sync_group` command).
/// The group password is never stored and never logged.
#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn join_group(state: State<'_, DataansState>, group_data: CreateGroup) -> CommandResult<Group> {
    let client = state.web_service.client()?;

    Ok(state.group_service.join_group(&client, group_data).await?)
}
