use common::error::{CommandResult, CommandResultEmpty};
use common::event::{USER_CONTEXT_EVENT, UserContextEvent};
use common::profile::{Sync, SyncMode, UserContext, UserProfile};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};
use url::Url;
use web_client::Client;

use crate::dataans::{DataansError, DataansState};

pub fn emit_user_context<R: Runtime>(app: &AppHandle<R>, user_context: UserContext) -> Result<(), DataansError> {
    app.emit(USER_CONTEXT_EVENT, UserContextEvent::SignedIn(user_context))?;

    Ok(())
}

#[tauri::command]
pub async fn profile(state: State<'_, DataansState>) -> CommandResult<Option<UserContext>> {
    Ok(state.web_service.user_context().await?)
}

#[tauri::command]
pub async fn sign_out<R: Runtime>(app: AppHandle<R>, state: State<'_, DataansState>) -> CommandResultEmpty {
    state.web_service.sign_out().await?;

    app.emit(USER_CONTEXT_EVENT, UserContextEvent::SignedOut)
        .map_err(DataansError::from)?;

    let cookies = state.base_path.join("cookies");

    if cookies.exists() {
        tokio::fs::remove_file(cookies).await?;
    }

    Ok(())
}

/// Signs in to the sync server.
///
/// The `token` is the Cloudflare Access token.
/// Group passwords are not needed: every group has its own keys stored in the local database.
#[tauri::command]
pub async fn sign_in<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, DataansState>,
    token: String,
    url: Url,
) -> CommandResultEmpty {
    let sync_config = match state.web_service.user_profile() {
        // The user re-authenticates (the previous session token is expired), so the sync options are kept.
        Some(UserProfile { sync_config, .. }) if *sync_config.url.as_ref() == url => sync_config,
        _ => Sync {
            url: url.clone().into(),
            mode: SyncMode::Manual,
        },
    };

    let client = Client::new(url, token.clone().into()).map_err(DataansError::from)?;
    client.auth_health().await.map_err(|err| {
        error!(?err, "Failed to perform auth health check");
        DataansError::from(err)
    })?;

    info!("Auth health check is successful!");

    let profile = UserProfile {
        auth_token: token.into(),
        sync_config: sync_config.clone(),
    };

    state.web_service.authorize(profile).await?;

    emit_user_context(&app, UserContext { sync_config })?;

    if let Some(window) = app.webview_windows().get(crate::window::CF_WINDOW_TITLE) {
        window.close().map_err(DataansError::from)?;
        window.destroy().map_err(DataansError::from)?;
    } else {
        warn!("CF-Auth windows not found.");
    }

    Ok(())
}
