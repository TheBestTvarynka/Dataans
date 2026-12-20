use common::APP_PLUGIN_NAME;
use common::error::{CommandResult, CommandResultEmpty};
use common::profile::UiState;
use serde::Serialize;

use crate::backend::{EmptyArgs, invoke_command};

pub async fn ui_state() -> CommandResult<UiState> {
    invoke_command(&format!("plugin:{APP_PLUGIN_NAME}|ui_state"), &EmptyArgs {}).await
}

#[derive(Serialize)]
struct SpacesBarMinimized {
    minimized: bool,
}

pub async fn set_spaces_bar_minimized(minimized: bool) -> CommandResultEmpty {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|set_spaces_bar_minimized"),
        &SpacesBarMinimized { minimized },
    )
    .await
}
