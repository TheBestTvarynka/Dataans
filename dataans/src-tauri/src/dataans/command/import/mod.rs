mod json;

use std::path::PathBuf;

use common::error::CommandResult;
use common::group::Id as GroupId;
use tauri::{AppHandle, Runtime, State};

use crate::dataans::{DataansError, DataansState};

#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn import_app_data<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, DataansState>,
    path: PathBuf,
    group_id: GroupId,
) -> CommandResult<()> {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();

    if extension == "json" {
        info!(?path, "Processing JSON import...");
        json::import(
            &app,
            &path,
            group_id,
            &state.file_service,
            &state.space_service,
            &state.note_service,
        )
        .await?;

        Ok(())
    } else {
        error!(extension, "Unsupported file type");
        Err(DataansError::IncorrectImportFileType(extension.to_string()).into())
    }
}
