use common::APP_PLUGIN_NAME;
use common::error::{CommandResult, CommandResultEmpty};
use common::event::{DATA_EVENT, DataEvent};
use common::migration::{
    MIGRATION_PROGRESS_EVENT, MigrationProgress, MigrationReport, MigrationStatus, SpaceMigrationAction,
};
use common::note::FileStatus;
use common::space::Id as SpaceId;
use futures::StreamExt;
use serde::Serialize;

use crate::backend::sync::event;
use crate::backend::{EmptyArgs, invoke_command};

/// Returns `None` if there is no legacy data to migrate.
pub async fn migration_status() -> CommandResult<Option<MigrationStatus>> {
    invoke_command(&format!("plugin:{APP_PLUGIN_NAME}|migration_status"), &EmptyArgs {}).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SetLegacySpaceActionsArgs {
    space_ids: Vec<SpaceId>,
    action: Option<SpaceMigrationAction>,
}

/// Remembers what to do with legacy spaces. `None` action clears the choice.
pub async fn set_legacy_space_actions(
    space_ids: Vec<SpaceId>,
    action: Option<SpaceMigrationAction>,
) -> CommandResultEmpty {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|set_legacy_space_actions"),
        &SetLegacySpaceActionsArgs { space_ids, action },
    )
    .await
}

/// Migrates the legacy data into groups. Finishes when the migration finishes.
pub async fn migrate_legacy_data() -> CommandResult<MigrationReport> {
    invoke_command(&format!("plugin:{APP_PLUGIN_NAME}|migrate_legacy_data"), &EmptyArgs {}).await
}

/// Calls `on_progress` every time the migration makes progress.
pub async fn on_migration_progress(on_progress: impl Fn(MigrationProgress)) -> CommandResultEmpty {
    let mut events = event::listen::<MigrationProgress>(MIGRATION_PROGRESS_EVENT).await?;

    while let Some(event) = events.next().await {
        on_progress(event.payload);
    }

    Ok(())
}

/// Calls `on_uploaded` every time a file is uploaded to the sync server.
pub async fn on_file_uploaded(on_uploaded: impl Fn()) -> CommandResultEmpty {
    let mut events = event::listen::<DataEvent>(DATA_EVENT).await?;

    while let Some(event) = events.next().await {
        if matches!(
            event.payload,
            DataEvent::FileStatusUpdated(_, FileStatus::ExistAndUploaded)
        ) {
            on_uploaded();
        }
    }

    Ok(())
}
