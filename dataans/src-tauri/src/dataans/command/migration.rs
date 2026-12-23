use common::error::{CommandResult, CommandResultEmpty};
use common::migration::{MIGRATION_PROGRESS_EVENT, MigrationReport, MigrationStatus, SpaceMigrationAction};
use common::space::Id as SpaceId;
use tauri::{AppHandle, Emitter, Runtime, State};

use crate::dataans::DataansState;

/// Returns the legacy data that must be migrated. Returns `None` if there is nothing to migrate.
#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn migration_status(state: State<'_, DataansState>) -> CommandResult<Option<MigrationStatus>> {
    Ok(state.migration_service.status().await?)
}

/// Remembers what to do with legacy spaces. `None` action clears the choice.
///
/// The command does not start the migration.
#[instrument(level = "trace", ret, skip(state))]
#[tauri::command]
pub async fn set_legacy_space_actions(
    state: State<'_, DataansState>,
    space_ids: Vec<SpaceId>,
    action: Option<SpaceMigrationAction>,
) -> CommandResultEmpty {
    Ok(state.migration_service.set_actions(&space_ids, action).await?)
}

/// Migrates the legacy data into groups.
///
/// All spaces must have actions. The sync server is not needed: files are uploaded during the next synchronization.
/// The interrupted migration is continued.
#[instrument(level = "trace", ret, skip(app, state))]
#[tauri::command]
pub async fn migrate_legacy_data<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, DataansState>,
) -> CommandResult<MigrationReport> {
    let report = state
        .migration_service
        .migrate(|progress| {
            if let Err(error) = app.emit(MIGRATION_PROGRESS_EVENT, progress) {
                warn!(%error, "Failed to emit the migration progress");
            }
        })
        .await?;

    Ok(report)
}
