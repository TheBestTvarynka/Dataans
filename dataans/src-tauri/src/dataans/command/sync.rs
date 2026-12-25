use std::sync::{Arc, Mutex};

use common::error::{CommandResult, CommandResultEmpty};
use common::group::Id as GroupId;
use common::profile::{Sync, UserContext, UserProfile};
use futures::channel::oneshot;
use futures::future::{Either, select};
use tauri::{AppHandle, Manager, Runtime, State, WindowEvent};
use url::Url;
use web_client::Client;

use crate::dataans::command::auth::emit_user_context;
use crate::dataans::service::sync::SyncServiceError;
use crate::dataans::{DataansError, DataansState};
use crate::window::{CF_WINDOW_TITLE, cf_auth};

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
    Ok(sync_with_sign_in(&app, &state, SyncTarget::All).await?)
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
    Ok(sync_with_sign_in(&app, &state, SyncTarget::Group(group_id)).await?)
}

/// Groups to synchronize.
#[derive(Debug, Clone, Copy)]
enum SyncTarget {
    All,
    Group(GroupId),
}

impl SyncTarget {
    async fn sync<R: Runtime>(
        self,
        app: &AppHandle<R>,
        state: &DataansState,
        client: &Arc<Client>,
    ) -> Result<(), SyncServiceError> {
        // The migration of legacy files is finished on the sync server. Its errors do not affect the groups synchronization.
        if let Err(error) = state.migration_service.download_missing_files(client).await {
            error!(%error, "Failed to download legacy files");
        }

        let result = match self {
            SyncTarget::All => state.sync_service.sync_all(client, app).await,
            SyncTarget::Group(group_id) => state.sync_service.sync_group(client, group_id, app).await,
        };

        if !matches!(result, Err(SyncServiceError::SignInRequired))
            && let Err(error) = state.migration_service.delete_server_files(client).await
        {
            error!(%error, "Failed to delete legacy files from the sync server");
        }

        result
    }
}

/// Runs the synchronization and retries it once after the user signs in again.
///
/// When the session is expired, the sign-in window is opened. The synchronization is retried when the user
/// signs in. If the user closes the sign-in window instead, the original error is returned.
async fn sync_with_sign_in<R: Runtime>(
    app: &AppHandle<R>,
    state: &DataansState,
    target: SyncTarget,
) -> Result<(), DataansError> {
    let client = state.web_service.client()?;

    let result = target.sync(app, state, &client).await;

    let Err(SyncServiceError::SignInRequired) = &result else {
        return Ok(result?);
    };
    let Some(UserProfile { sync_config, .. }) = state.web_service.user_profile() else {
        return Ok(result?);
    };

    let signed_in = state.web_service.next_sign_in();

    if let Err(error) = cf_auth(app.clone(), Url::from(sync_config.url)).await {
        error!(?error, "Failed to open the CF-Auth window");

        return Ok(result?);
    }

    let signed_in = match select(signed_in, sign_in_window_closed(app)).await {
        Either::Left((signed_in, _)) => signed_in.is_ok(),
        // The `sign_in` command updates the profile before it closes the sign-in window.
        Either::Right((Ok(()), mut signed_in)) => matches!(signed_in.try_recv(), Ok(Some(()))),
        // The window events are not available: only the sign-in can finish the waiting.
        Either::Right((Err(_), signed_in)) => signed_in.await.is_ok(),
    };

    if !signed_in {
        info!("Sign-in window is closed without signing in: synchronization is not retried");

        return Ok(result?);
    }

    info!("User signed in again: retrying the synchronization");

    Ok(target.sync(app, state, &state.web_service.client()?).await?)
}

/// Returns a receiver that is notified when the sign-in window is closed (by the user or after signing in).
fn sign_in_window_closed<R: Runtime>(app: &AppHandle<R>) -> oneshot::Receiver<()> {
    let (sender, receiver) = oneshot::channel();

    let Some(window) = app.get_webview_window(CF_WINDOW_TITLE) else {
        warn!("CF-Auth window not found");

        return receiver;
    };

    let sender = Mutex::new(Some(sender));

    // Closing the window only hides it (see the app window event handler), so close requests are tracked too.
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed)
            && let Some(sender) = sender.lock().unwrap().take()
        {
            let _ = sender.send(());
        }
    });

    receiver
}
