use common::group::Group;
use common::note::{FileId, Id as NoteId, Note, OwnedNote};
use common::profile::{SpaceStatsState, SpacesBarState, UserContext};
use common::space::{Id as SpaceId, OwnedSpace, sort_spaces};
use common::{Config, CreationDate, Theme};
use leptoaster::*;
use leptos::context::provide_context;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::components::*;
use leptos_router::path;

use crate::app_info::AppInfo;
use crate::backend::auth::profile;
use crate::backend::groups::{list_groups, on_groups_updated};
use crate::backend::spaces::list_spaces;
use crate::backend::sync::{on_data, on_user_context};
use crate::backend::{load_config, load_theme};
use crate::migration::Migration;
use crate::note_history::NoteHistory;
use crate::notes::Notes;
use crate::space_stats::SpaceStats;
use crate::spaces::Spaces;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum FindNoteMode {
    #[default]
    None,
    FindNote {
        space: Option<OwnedSpace>,
    },
}

#[derive(Debug, Clone)]
pub struct GlobalState {
    /// Loaded spaces.
    ///
    /// INVARIANT: Spaces are sorted by [sort_spaces].
    /// Change spaces only through [GlobalState] methods, which keep the invariant.
    pub spaces: Vec<OwnedSpace>,
    pub notes: Vec<Note<'static>>,
    pub selected_space: Option<OwnedSpace>,
    /// The spaces list state.
    ///
    /// It is saved in the user profile, so the app remembers it after the restart and the notes search.
    /// Use [GlobalState::spaces_bar_state] to get the current spaces bar state.
    pub spaces_bar: SpacesBarState,
    /// The space stats panel state.
    ///
    /// It is saved in the user profile, so the app remembers it after the restart.
    pub space_stats: SpaceStatsState,
    pub find_note_mode: FindNoteMode,
    /// The user is creating a new space.
    ///
    /// The space creation form is rendered in the header instead of the selected space info.
    pub creating_space: bool,
}

impl Default for GlobalState {
    fn default() -> Self {
        Self {
            spaces: Default::default(),
            notes: Default::default(),
            selected_space: Default::default(),
            spaces_bar: SpacesBarState::Minimized,
            space_stats: Default::default(),
            find_note_mode: Default::default(),
            creating_space: false,
        }
    }
}

impl GlobalState {
    /// Returns the current spaces bar state.
    ///
    /// The spaces bar is always expanded in the notes search mode.
    pub fn spaces_bar_state(&self) -> SpacesBarState {
        match self.find_note_mode {
            FindNoteMode::None => self.spaces_bar,
            FindNoteMode::FindNote { .. } => SpacesBarState::Expanded,
        }
    }

    /// Sets the spaces list state.
    ///
    /// The spaces bar can not be minimized in the notes search mode, so the state is not changed there.
    /// Returns `true` if the state has changed and must be saved.
    pub fn set_spaces_bar_state(&mut self, spaces_bar: SpacesBarState) -> bool {
        if self.find_note_mode != FindNoteMode::None || self.spaces_bar == spaces_bar {
            return false;
        }
        self.spaces_bar = spaces_bar;

        true
    }

    /// Replaces all spaces.
    pub fn set_spaces(&mut self, mut spaces: Vec<OwnedSpace>) {
        sort_spaces(&mut spaces);
        self.spaces = spaces;
    }

    /// Replaces all spaces and refreshes the selected space.
    ///
    /// Deselects the space if it does not exist anymore.
    pub fn reload_spaces(&mut self, spaces: Vec<OwnedSpace>) {
        if let Some(selected_space_id) = self.selected_space.as_ref().map(|space| space.id) {
            if let Some(updated_space) = spaces.iter().find(|space| space.id == selected_space_id) {
                self.selected_space = Some(updated_space.clone());
            } else {
                self.selected_space = None;
                self.notes.clear();
            }
        }
        self.set_spaces(spaces);
    }

    /// Adds a new space or replaces the existing one with the same id.
    pub fn add_space(&mut self, space: OwnedSpace) {
        self.spaces.retain(|s| s.id != space.id);
        self.spaces.push(space);
        sort_spaces(&mut self.spaces);
    }

    /// Replaces the existing space with the same id.
    ///
    /// Returns `false` if the space does not exist.
    pub fn update_space(&mut self, space: OwnedSpace) -> bool {
        let Some(local_space) = self.spaces.iter_mut().find(|s| s.id == space.id) else {
            return false;
        };
        *local_space = space;
        sort_spaces(&mut self.spaces);

        true
    }

    /// Removes the space.
    pub fn remove_space(&mut self, space_id: SpaceId) {
        // Removal keeps the remaining spaces sorted.
        self.spaces.retain(|s| s.id != space_id);
    }

    /// Replaces the existing selected space note with the same id.
    pub fn update_note(&mut self, new_note: OwnedNote) {
        if let Some(note) = self.notes.iter_mut().find(|note| note.id == new_note.id) {
            *note = new_note;
        }
    }

    /// Removes the file from the selected space note.
    pub fn remove_note_file(&mut self, note_id: NoteId, file_id: FileId) {
        if let Some(note) = self.notes.iter_mut().find(|note| note.id == note_id) {
            note.files.retain(|file| file.id != file_id);
        }
    }

    /// Records that a note created at `note_created_at` has been added to the space.
    pub fn note_added(&mut self, space_id: SpaceId, note_created_at: &CreationDate) {
        if let Some(space) = self.spaces.iter_mut().find(|s| s.id == space_id) {
            space.note_added(note_created_at);
            sort_spaces(&mut self.spaces);
        }
    }

    /// Records that a space note has been deleted.
    ///
    /// `newest_note_created_at` is the creation date of the newest remaining space note, or [None] if no notes are left.
    pub fn note_deleted(&mut self, space_id: SpaceId, newest_note_created_at: Option<&CreationDate>) {
        if let Some(space) = self.spaces.iter_mut().find(|s| s.id == space_id) {
            space.note_deleted(newest_note_created_at);
            sort_spaces(&mut self.spaces);
        }
    }

    /// Sets the space [newest note](common::space::Space::newest_note) date computed by the backend.
    pub fn set_space_newest_note(&mut self, space_id: SpaceId, newest_note: CreationDate) {
        if let Some(space) = self.spaces.iter_mut().find(|s| s.id == space_id) {
            space.newest_note = newest_note;
            sort_spaces(&mut self.spaces);
        }
    }
}

/// Notifies that a note has been deleted or a deleted note has been purged.
///
/// Deleted notes are not a part of the [GlobalState]: they are loaded only when the user opens them.
#[derive(Debug, Clone, Copy)]
pub struct DeletedNotesChanged(pub Trigger);

#[component]
pub fn App() -> impl IntoView {
    provide_context(RwSignal::new(GlobalState::default()));
    provide_context(RwSignal::new(Config::default()));
    provide_context(RwSignal::new(Option::<UserContext>::None));
    provide_context(RwSignal::new(Vec::<Group>::new()));
    provide_context(RwSignal::new(Theme::default()));
    provide_context(DeletedNotesChanged(Trigger::new()));
    provide_toaster();

    let toaster = leptoaster::expect_toaster();

    let groups = expect_context::<RwSignal<Vec<Group>>>();
    let t = toaster.clone();
    spawn_local(async move {
        groups.set(try_exec!(list_groups().await, "Failed to load groups", t));
    });

    let app_data = expect_context::<RwSignal<GlobalState>>();
    let t = toaster.clone();
    spawn_local(async move {
        let reload_toaster = t.clone();
        try_exec!(
            on_groups_updated(move || {
                let t = reload_toaster.clone();
                spawn_local(async move {
                    groups.set(try_exec!(list_groups().await, "Failed to load groups", t));
                    // Group deletion also deletes all group spaces.
                    let spaces = try_exec!(list_spaces().await, "Failed to load spaces", t);
                    app_data.update(|state| state.reload_spaces(spaces));
                });
            })
            .await,
            "Failed to listen on group events",
            t
        );
    });

    let user_context = expect_context::<RwSignal<Option<UserContext>>>();
    let t = toaster.clone();
    spawn_local(async move {
        try_exec!(
            on_user_context(|data| user_context.set(data)).await,
            "Failed to listen on user context events",
            t
        );
    });

    let deleted_notes_changed = expect_context::<DeletedNotesChanged>();
    let t = toaster.clone();
    spawn_local(async move {
        try_exec!(
            on_data(app_data, groups, deleted_notes_changed).await,
            "Failed to listen on data events",
            t
        );
    });

    let theme = expect_context::<RwSignal<Theme>>();

    let global_config = expect_context::<RwSignal<Config>>();
    spawn_local(async move {
        let config = try_exec!(load_config().await, "Failed to load config", toaster);
        info!(?config, "Loaded config:");
        let theme_file = config.appearance.theme.clone();

        global_config.set(config.clone());

        theme.set(try_exec!(
            load_theme(&theme_file).await,
            "Failed to load theme",
            toaster
        ));

        if let Some(context) = try_exec!(profile().await, "Failed to load user profile", toaster) {
            user_context.set(Some(context));
        }
    });

    let global_state = expect_context::<RwSignal<GlobalState>>();

    let (spaces, set_spaces) = create_slice(
        global_state,
        |state| state.spaces.clone(),
        |state, spaces| state.set_spaces(spaces),
    );

    view! {
        <Router>
            <Toaster stacked=true />
            <main class="app" style=move || theme.with(Theme::to_css)>
                <Routes fallback=|| "Not found.">
                    <Route path=path!("/") view=move || view! {
                        <Spaces spaces set_spaces />
                        <Notes />
                        <SpaceStats />
                    } />
                    <Route path=path!("/app-info") view=AppInfo />
                    <Route path=path!("/migration") view=Migration />
                    <Route path=path!("/note-history/:id") view=NoteHistory />
                </Routes>
            </main>
        </Router>
    }
}
