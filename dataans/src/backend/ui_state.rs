use common::APP_PLUGIN_NAME;
use common::error::{CommandResult, CommandResultEmpty};
use common::profile::{SpacesBarState, SpacesBarWidth, UiState};
use serde::Serialize;

use crate::backend::{EmptyArgs, invoke_command};

pub async fn ui_state() -> CommandResult<UiState> {
    invoke_command(&format!("plugin:{APP_PLUGIN_NAME}|ui_state"), &EmptyArgs {}).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SpacesBarStateArgs {
    spaces_bar: SpacesBarState,
}

pub async fn set_spaces_bar_state(spaces_bar: SpacesBarState) -> CommandResultEmpty {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|set_spaces_bar_state"),
        &SpacesBarStateArgs { spaces_bar },
    )
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SpacesBarWidthArgs {
    spaces_bar_width: SpacesBarWidth,
}

pub async fn set_spaces_bar_width(spaces_bar_width: SpacesBarWidth) -> CommandResultEmpty {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|set_spaces_bar_width"),
        &SpacesBarWidthArgs { spaces_bar_width },
    )
    .await
}
