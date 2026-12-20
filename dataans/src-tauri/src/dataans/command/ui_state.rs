use common::error::{CommandResult, CommandResultEmpty};
use common::profile::UiState;
use tauri::State;

use crate::dataans::DataansState;

#[tauri::command]
pub async fn ui_state(state: State<'_, DataansState>) -> CommandResult<UiState> {
    Ok(state.ui_state_service.ui_state())
}

#[tauri::command]
pub async fn set_spaces_bar_minimized(state: State<'_, DataansState>, minimized: bool) -> CommandResultEmpty {
    Ok(state.ui_state_service.set_spaces_bar_minimized(minimized)?)
}
