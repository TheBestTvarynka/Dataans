use std::path::PathBuf;

use common::error::{CommandError, CommandResult, CommandResultEmpty};
use common::note::Id as NoteId;
use futures::channel::oneshot;
use tauri::ipc::CapabilityBuilder;
use tauri::utils::url::UrlPattern;
use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, FilePath};
use url::Url;

use crate::dataans::error::DataansError;

pub const APP_INFO_WINDOW_TITLE: &str = "App-Info";
pub const MIGRATION_WINDOW_TITLE: &str = "Migration";
pub const CF_WINDOW_TITLE: &str = "CF-Auth";
/// Prefix of note history window labels. The rest of the label is the note id.
pub const NOTE_HISTORY_WINDOW_PREFIX: &str = "Note-History-";

/// Opens the App-Info window.
///
/// This window contains basic app information and lists current settings.
#[instrument(level = "trace", ret, skip(app))]
#[tauri::command]
pub async fn open_app_info_window(app: AppHandle) -> CommandResultEmpty {
    if let Some(window) = app.webview_windows().get(APP_INFO_WINDOW_TITLE) {
        info!("App info window already opened");

        window.show().map_err(|err| CommandError::Tauri(err.to_string()))?;
        window.set_focus().map_err(|err| CommandError::Tauri(err.to_string()))?;
    } else {
        WebviewWindowBuilder::new(&app, APP_INFO_WINDOW_TITLE, WebviewUrl::App("app-info".into()))
            .always_on_top(false)
            .decorations(true)
            .closable(true)
            .focused(true)
            .inner_size(1100.0, 800.0)
            .title("App info")
            .build()
            .map_err(|err| CommandError::Tauri(err.to_string()))?;
    }

    Ok(())
}

/// Opens the note history window.
///
/// Every note has its own history window, so the user can compare histories of several notes.
#[instrument(level = "trace", ret, skip(app))]
#[tauri::command]
pub async fn open_note_history_window(app: AppHandle, note_id: NoteId) -> CommandResultEmpty {
    let label = format!("{NOTE_HISTORY_WINDOW_PREFIX}{note_id}");

    if let Some(window) = app.get_webview_window(&label) {
        info!(%note_id, "Note history window already opened");

        window
            .unminimize()
            .map_err(|err| CommandError::Tauri(err.to_string()))?;
        window.set_focus().map_err(|err| CommandError::Tauri(err.to_string()))?;
    } else {
        WebviewWindowBuilder::new(&app, label, WebviewUrl::App(format!("note-history/{note_id}").into()))
            .always_on_top(false)
            .decorations(true)
            .closable(true)
            .focused(true)
            .inner_size(800.0, 800.0)
            .title("Note history")
            .build()
            .map_err(|err| CommandError::Tauri(err.to_string()))?;
    }

    Ok(())
}

/// Opens the legacy data migration window.
///
/// The app opens it on every start until the migration is finished.
pub fn open_migration_window<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, MIGRATION_WINDOW_TITLE, WebviewUrl::App("migration".into()))
        .always_on_top(false)
        .decorations(true)
        .closable(true)
        .focused(true)
        .inner_size(1000.0, 800.0)
        .title("Data migration")
        .build()?;

    Ok(())
}

/// Opens the CF-Auth window.
///
/// It is used for authenticating to Cloudflare Zero Trust Access.
/// The `url` is the sync server URL. This server is allowed to sign in until the app exits.
#[instrument(level = "trace", ret, skip(app))]
#[tauri::command]
pub async fn cf_auth<R: Runtime>(app: AppHandle<R>, url: Url) -> CommandResultEmpty {
    allow_sign_in(&app, &url)?;

    let authorize_url = url
        .join("health/authorize.html")
        .map_err(|err| CommandError::InvalidData(format!("invalid sync server URL: {err}")))?;

    if let Some(window) = app.webview_windows().get(CF_WINDOW_TITLE) {
        info!("CF-Auth window already opened");

        window.clear_all_browsing_data().map_err(DataansError::from)?;
        window.navigate(authorize_url).map_err(DataansError::from)?;

        window.show().map_err(|err| CommandError::Tauri(err.to_string()))?;
        window.set_focus().map_err(|err| CommandError::Tauri(err.to_string()))?;
    } else {
        let window = WebviewWindowBuilder::new(&app, CF_WINDOW_TITLE, WebviewUrl::External(authorize_url))
            .always_on_top(false)
            .decorations(true)
            .closable(true)
            .focused(true)
            .inner_size(800.0, 800.0)
            .title(CF_WINDOW_TITLE)
            .build()
            .map_err(|err| CommandError::Tauri(err.to_string()))?;

        window.clear_all_browsing_data().map_err(DataansError::from)?;
    }

    Ok(())
}

/// Allows the sync server page opened in the CF-Auth window to sign in.
///
/// The sync server URL is known only at runtime, so this capability can not be defined in the `capabilities` directory.
fn allow_sign_in<R: Runtime>(app: &AppHandle<R>, url: &Url) -> CommandResultEmpty {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(CommandError::InvalidData(
            "sync server URL should start with http:// or https://".to_owned(),
        ));
    }

    let origin = url.origin().ascii_serialization();
    // Tauri panics when adding a capability with an invalid URL pattern.
    origin
        .parse::<UrlPattern>()
        .map_err(|err| CommandError::InvalidData(format!("unsupported sync server URL: {err}")))?;

    app.add_capability(
        CapabilityBuilder::new("cf-auth-capability")
            .window(CF_WINDOW_TITLE)
            .remote(origin)
            .permission("dataans:allow-sign-in")
            .permission("core:event:allow-listen"),
    )
    .map_err(DataansError::from)?;

    Ok(())
}

/// Selects the data file for importing into the app.
///
/// Currently, only the json import is supported.
#[tauri::command]
pub async fn select_import_file(app: AppHandle) -> CommandResult<Option<PathBuf>> {
    let (tx, rx) = oneshot::channel();

    tauri::async_runtime::spawn(async move {
        app.dialog()
            .file()
            .add_filter("Notes", &["json"])
            .pick_file(move |file_path| {
                let result = match file_path {
                    Some(FilePath::Path(p)) => Ok(Some(p)),
                    Some(_) => {
                        let err = CommandError::Dataans("unsupported file type selected".to_string());
                        error!(?err, "Failed to select file");
                        Err(err)
                    }
                    None => Ok(None),
                };
                let _ = tx.send(result);
            });
    });

    match rx.await {
        Ok(result) => result,
        Err(e) => {
            let err = CommandError::Dataans(format!("failed to receive file path: {e}"));
            error!(?err, "failed to select file");
            Err(err)
        }
    }
}
