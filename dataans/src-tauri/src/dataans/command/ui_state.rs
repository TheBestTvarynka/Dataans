use common::error::{CommandResult, CommandResultEmpty};
use common::profile::{SpaceStatsState, SpaceStatsWidth, SpacesBarState, SpacesBarWidth, UiState};
use tauri::State;

use crate::dataans::DataansState;

#[tauri::command]
pub async fn ui_state(state: State<'_, DataansState>) -> CommandResult<UiState> {
    Ok(state.ui_state_service.ui_state())
}

#[tauri::command]
pub async fn set_spaces_bar_state(state: State<'_, DataansState>, spaces_bar: SpacesBarState) -> CommandResultEmpty {
    Ok(state.ui_state_service.set_spaces_bar_state(spaces_bar)?)
}

#[tauri::command]
pub async fn set_spaces_bar_width(
    state: State<'_, DataansState>,
    spaces_bar_width: SpacesBarWidth,
) -> CommandResultEmpty {
    Ok(state.ui_state_service.set_spaces_bar_width(spaces_bar_width)?)
}

#[tauri::command]
pub async fn set_space_stats_state(state: State<'_, DataansState>, space_stats: SpaceStatsState) -> CommandResultEmpty {
    Ok(state.ui_state_service.set_space_stats_state(space_stats)?)
}

#[tauri::command]
pub async fn set_space_stats_width(
    state: State<'_, DataansState>,
    space_stats_width: SpaceStatsWidth,
) -> CommandResultEmpty {
    Ok(state.ui_state_service.set_space_stats_width(space_stats_width)?)
}
