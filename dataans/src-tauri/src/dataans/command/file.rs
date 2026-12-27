use common::error::{CommandError, CommandResult, CommandResultEmpty};
use common::note::{File, FileId, SpaceFile};
use common::space::Id as SpaceId;
use futures::channel::oneshot;
use tauri::{AppHandle, Runtime, State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FilePath};

use crate::dataans::DataansState;

/// Asks the user to select files and copies the selected files to the space.
///
/// Files are copied by the backend, so their content is never loaded into the memory or sent to the frontend.
/// Returns an empty list if the user cancels the file selection.
#[instrument(ret, skip(window, state))]
#[tauri::command]
pub async fn pick_files<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, DataansState>,
    space_id: SpaceId,
) -> CommandResult<Vec<File>> {
    let (tx, rx) = oneshot::channel();

    window
        .dialog()
        .file()
        // Keeps the dialog above the main window even if the main window is always on top.
        .set_parent(&window)
        .pick_files(move |paths| {
            let _ = tx.send(paths);
        });

    let paths = rx.await.map_err(|error| {
        error!(%error, "Failed to select files");

        CommandError::Dataans(format!("failed to receive file paths: {error}"))
    })?;
    let Some(paths) = paths else {
        debug!("User cancelled file selection dialog");

        return Ok(Vec::new());
    };

    let mut files = Vec::with_capacity(paths.len());
    for path in paths {
        let FilePath::Path(path) = path else {
            return Err(CommandError::Dataans("URLs are not supported".to_string()));
        };

        files.push(state.file_service.add_file(space_id, &path).await?);
    }

    Ok(files)
}

/// Returns files attached to space notes, from the newest to the oldest.
#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn list_space_files(state: State<'_, DataansState>, space_id: SpaceId) -> CommandResult<Vec<SpaceFile>> {
    Ok(state.file_service.space_files(space_id).await?)
}

#[instrument(ret, skip(state))]
#[tauri::command]
pub async fn delete_file(state: State<'_, DataansState>, id: FileId) -> CommandResultEmpty {
    Ok(state.file_service.delete_file(id).await?)
}

#[instrument(ret, skip(state))]
#[tauri::command]
pub async fn purge_file(state: State<'_, DataansState>, id: FileId) -> CommandResultEmpty {
    Ok(state.file_service.purge_file(id).await?)
}

#[instrument(ret, skip(state))]
#[tauri::command]
pub async fn gen_random_avatar(state: State<'_, DataansState>, space_id: SpaceId) -> CommandResult<File> {
    Ok(state.file_service.gen_random_avatar(space_id).await?)
}

#[instrument(ret, skip(state))]
#[tauri::command]
pub async fn pick_avatar<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, DataansState>,
    space_id: SpaceId,
) -> CommandResult<Option<File>> {
    let (tx, rx) = oneshot::channel();

    tauri::async_runtime::spawn(async move {
        app.dialog()
            .file()
            .add_filter(
                "Avatar",
                &["png", "jpg", "jpeg", "bmp", "gif", "webp", "svg", "tiff", "ico"],
            )
            .pick_file(move |file_path| {
                let result = match file_path {
                    Some(FilePath::Path(p)) => Ok(Some(p)),
                    Some(_) => {
                        let err = CommandError::Dataans("unsupported image type selected".to_string());
                        error!(?err, "Failed to select image");

                        Err(err)
                    }
                    None => Ok(None),
                };
                let _ = tx.send(result);
            });
    });

    match rx.await {
        Ok(image_path) => {
            let Some(image_path) = image_path? else {
                debug!("User cancelled file save dialog");

                return Ok(None);
            };

            Ok(Some(state.file_service.pick_avatar(space_id, &image_path).await?))
        }
        Err(e) => {
            let err = CommandError::Dataans(format!("failed to receive image path: {e}"));
            error!(?err, "failed to select image");

            Err(err)
        }
    }
}

#[instrument(ret, skip(state))]
#[tauri::command]
pub async fn handle_clipboard_image(state: State<'_, DataansState>, space_id: SpaceId) -> CommandResult<File> {
    Ok(state.file_service.handle_clipboard_image(space_id).await?)
}

#[tauri::command]
pub async fn save_file_as<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, DataansState>,
    file: File,
) -> CommandResultEmpty {
    let (tx, rx) = oneshot::channel();

    let file_name = file.name.clone();
    tauri::async_runtime::spawn(async move {
        app.dialog()
            .file()
            .set_file_name(file_name)
            .set_title("Save file")
            .save_file(move |file_path| {
                let result = match file_path {
                    Some(FilePath::Path(p)) => Ok(Some(p)),
                    Some(FilePath::Url(_)) => {
                        let err = CommandError::Dataans("URLs are not supported".to_string());
                        error!(?err, "Failed to select file");

                        Err(err)
                    }
                    None => Ok(None),
                };
                let _ = tx.send(result);
            });
    });

    match rx.await {
        Ok(file_path) => {
            let Some(path) = file_path? else {
                debug!("User cancelled file save dialog");

                return Ok(());
            };

            info!("Saving file to {:?}", path);

            state.file_service.save_file_as(&file, &path).await?;

            Ok(())
        }
        Err(err) => {
            error!(?err, "Failed to select file");

            // According to the documentation:
            // > Error returned from a [`Receiver`] when the corresponding [`Sender`] is dropped.
            // So, it is not an actual error in file selection.

            Ok(())
        }
    }
}
