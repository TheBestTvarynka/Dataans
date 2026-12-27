use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use common::profile::{SpaceStatsState, SpaceStatsWidth, SpacesBarState, SpacesBarWidth, UiState};

use crate::dataans::DataansError;

const UI_STATE_FILE_NAME: &str = "ui_state.json";

/// Keeps the UI state in the user profile directory.
///
/// The UI state lives in its own file because the profile file exists only while the user is signed in.
pub struct UiStateService {
    ui_state_path: PathBuf,
    ui_state: Mutex<UiState>,
}

impl UiStateService {
    /// Loads the UI state from the user profile directory.
    ///
    /// A missing or broken UI state file is not an error: the default UI state is used instead.
    pub fn new(profile_path: &Path) -> Self {
        let ui_state_path = profile_path.join(UI_STATE_FILE_NAME);

        let ui_state = match fs::read(&ui_state_path) {
            Ok(data) => serde_json::from_slice(&data).unwrap_or_else(|error| {
                warn!(%error, ?ui_state_path, "Failed to parse the UI state file");

                UiState::default()
            }),
            Err(error) => {
                if ui_state_path.exists() {
                    warn!(%error, ?ui_state_path, "Failed to read the UI state file");
                }

                UiState::default()
            }
        };

        Self {
            ui_state_path,
            ui_state: Mutex::new(ui_state),
        }
    }

    pub fn ui_state(&self) -> UiState {
        *self.ui_state.lock().unwrap()
    }

    pub fn set_spaces_bar_state(&self, spaces_bar: SpacesBarState) -> Result<(), DataansError> {
        self.update(|ui_state| ui_state.spaces_bar = spaces_bar)
    }

    pub fn set_spaces_bar_width(&self, spaces_bar_width: SpacesBarWidth) -> Result<(), DataansError> {
        self.update(|ui_state| ui_state.spaces_bar_width = spaces_bar_width)
    }

    pub fn set_space_stats_state(&self, space_stats: SpaceStatsState) -> Result<(), DataansError> {
        self.update(|ui_state| ui_state.space_stats = space_stats)
    }

    pub fn set_space_stats_width(&self, space_stats_width: SpaceStatsWidth) -> Result<(), DataansError> {
        self.update(|ui_state| ui_state.space_stats_width = space_stats_width)
    }

    /// Changes the UI state and saves it to the file.
    fn update(&self, change: impl FnOnce(&mut UiState)) -> Result<(), DataansError> {
        let mut ui_state = self.ui_state.lock().unwrap();

        let mut new_ui_state = *ui_state;
        change(&mut new_ui_state);
        // The file is written under the lock, so concurrent updates are written in the same order they are applied.
        fs::write(&self.ui_state_path, serde_json::to_vec(&new_ui_state)?)?;
        *ui_state = new_ui_state;

        Ok(())
    }
}
