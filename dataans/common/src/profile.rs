use derive_more::{AsRef, From, Into};
use serde::{Deserialize, Serialize};
use url::Url;

/// Authorization token.
///
/// This token is used to authenticate the user with the backend server.
#[derive(Debug, Serialize, Deserialize, AsRef, From, Into, Clone)]
pub struct AuthorizationToken(String);

/// Web server URL.
///
/// The authentication and synchronization server URL.
#[derive(Debug, Serialize, Deserialize, AsRef, From, Into, Clone, PartialEq, Eq)]
pub struct WebServerUrl(Url);

impl Default for WebServerUrl {
    fn default() -> Self {
        Self(
            "https://backup.dataans.com/"
                .parse()
                .expect("default sync server URL should be valid"),
        )
    }
}

/// Synchronization mode.
///
/// It represents how the user wants to synchronize the data.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum SyncMode {
    /// The user manually synchronizes the data by pressing the sync button.
    Manual,
    // /// The app maintains the websocket connection with the server and automatically synchronize the data.
    // Push,
}

/// Synchronization configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sync {
    /// The synchronization server URL.
    pub url: WebServerUrl,
    /// The synchronization mode. It represents how the user wants to synchronize the data.
    pub mode: SyncMode,
}

/// User profile.
///
/// Represents the user's profile.
///
/// Profiles written before sync device groups also contain the encryption key and its salt.
/// Unknown fields are ignored, so such profiles are still loaded.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct UserProfile {
    /// Authorization token.
    ///
    /// Group keys are not a part of the profile: they are stored in the local database with sync device groups.
    pub auth_token: AuthorizationToken,
    /// Synchronization configuration.
    pub sync_config: Sync,
}

/// User context.
///
/// The user context is returned by the backend and used only on frontend.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct UserContext {
    /// Synchronization configuration.
    pub sync_config: Sync,
}

/// Spaces bar state.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum SpacesBarState {
    /// The spaces bar shows space avatars and names.
    Expanded,
    /// The spaces bar shows only space avatars.
    #[default]
    Minimized,
}

impl SpacesBarState {
    /// Returns the opposite state.
    pub fn toggled(self) -> Self {
        match self {
            Self::Expanded => Self::Minimized,
            Self::Minimized => Self::Expanded,
        }
    }
}

/// Width of the expanded spaces bar in CSS pixels.
///
/// INVARIANT: The value is always between [SpacesBarWidth::MIN] and [SpacesBarWidth::MAX].
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Into, PartialEq, Eq)]
#[serde(from = "u32", into = "u32")]
pub struct SpacesBarWidth(u32);

impl SpacesBarWidth {
    /// The minimum width.
    pub const MIN: u32 = 160;
    /// The maximum width.
    pub const MAX: u32 = 1000;
}

impl Default for SpacesBarWidth {
    fn default() -> Self {
        Self(260)
    }
}

impl From<u32> for SpacesBarWidth {
    /// Moves an out-of-range width to the closest allowed value.
    fn from(width: u32) -> Self {
        Self(width.clamp(Self::MIN, Self::MAX))
    }
}

/// Space stats panel state.
///
/// The panel shows files, images, links, and deleted notes of the selected space.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum SpaceStatsState {
    /// The panel is shown on the right side of the window.
    Shown,
    /// The panel is hidden.
    #[default]
    Hidden,
}

impl SpaceStatsState {
    /// Returns the opposite state.
    pub fn toggled(self) -> Self {
        match self {
            Self::Shown => Self::Hidden,
            Self::Hidden => Self::Shown,
        }
    }
}

/// Width of the space stats panel in CSS pixels.
///
/// INVARIANT: The value is always between [SpaceStatsWidth::MIN] and [SpaceStatsWidth::MAX].
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Into, PartialEq, Eq)]
#[serde(from = "u32", into = "u32")]
pub struct SpaceStatsWidth(u32);

impl SpaceStatsWidth {
    /// The minimum width.
    pub const MIN: u32 = 240;
    /// The maximum width.
    pub const MAX: u32 = 2000;
}

impl Default for SpaceStatsWidth {
    fn default() -> Self {
        Self(360)
    }
}

impl From<u32> for SpaceStatsWidth {
    /// Moves an out-of-range width to the closest allowed value.
    fn from(width: u32) -> Self {
        Self(width.clamp(Self::MIN, Self::MAX))
    }
}

/// UI state.
///
/// The app remembers the UI state between restarts.
/// It is stored in the user profile directory and does not depend on the sign-in.
/// Missing fields get their default values, so older UI state files are still loaded.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UiState {
    /// The spaces list state.
    ///
    /// The spaces bar is always expanded in the notes search mode.
    pub spaces_bar: SpacesBarState,
    /// The width of the expanded spaces bar.
    pub spaces_bar_width: SpacesBarWidth,
    /// The space stats panel state.
    pub space_stats: SpaceStatsState,
    /// The width of the space stats panel.
    pub space_stats_width: SpaceStatsWidth,
}
