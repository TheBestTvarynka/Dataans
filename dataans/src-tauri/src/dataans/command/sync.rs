use common::error::{CommandResult, CommandResultEmpty};
use common::group::Id as GroupId;
use common::profile::{Sync, UserContext, UserProfile};
use tauri::{AppHandle, Runtime, State};
use url::Url;

use crate::dataans::command::auth::emit_user_context;
use crate::dataans::service::sync::SyncServiceError;
use crate::dataans::{DataansError, DataansState};
use crate::window::cf_auth;

#[tauri::command]
pub async fn set_sync_options<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, DataansState>,
    sync_config: Sync,
) -> CommandResult<UserContext> {
    let user_context = state.web_service.set_sync_options(sync_config).await?;

    emit_user_context(&app, user_context.clone())?;

    Ok(user_context)
}

/// Synchronizes all sync device groups.
///
/// The command finishes when the synchronization finishes.
/// Failing to synchronize one group does not affect other groups.
#[instrument(level = "trace", ret, skip(app, state))]
#[tauri::command]
pub async fn full_sync<R: Runtime>(app: AppHandle<R>, state: State<'_, DataansState>) -> CommandResultEmpty {
    let client = state.web_service.client()?;

    let result = state.sync_service.sync_all(&client, &app).await;

    Ok(handle_sync_result(&app, &state, result).await?)
}

/// Synchronizes one sync device group.
///
/// The command finishes when the synchronization finishes.
#[instrument(level = "trace", ret, skip(app, state))]
#[tauri::command]
pub async fn sync_group<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, DataansState>,
    group_id: GroupId,
) -> CommandResultEmpty {
    let client = state.web_service.client()?;

    let result = state.sync_service.sync_group(&client, group_id, &app).await;

    Ok(handle_sync_result(&app, &state, result).await?)
}

/// Opens the sign-in window when the session is expired.
async fn handle_sync_result<R: Runtime>(
    app: &AppHandle<R>,
    state: &DataansState,
    result: Result<(), SyncServiceError>,
) -> Result<(), DataansError> {
    if let Err(SyncServiceError::SignInRequired) = &result
        && let Some(UserProfile { sync_config, .. }) = state.web_service.user_profile()
        && let Err(error) = cf_auth(app.clone(), Url::from(sync_config.url)).await
    {
        error!(?error, "Failed to open the CF-Auth window");
    }

    Ok(result?)
}
