//! Space stats panel: files, images, links, and deleted notes of the selected space.

mod deleted_notes;
mod files;
mod links;
mod search;

use common::Config;
use common::error::CommandResult;
use common::profile::{SpaceStatsState, SpaceStatsWidth};
use leptos::ev::KeyboardEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;

use self::deleted_notes::DeletedNotes;
use self::files::{Files, Images};
use self::links::Links;
use self::search::{SEARCH_INPUT_ID, SearchInput, SearchQuery};
use crate::app::GlobalState;
use crate::backend::ui_state::{set_space_stats_width, ui_state};
use crate::common::icons::{DeleteIcon, FileIcon, ImageIcon, LinkIcon};
use crate::common::{ResizeHandle, ResizedElement};
use crate::dom::{MatchKeyBinding, focus_element};

const SPACE_STATS_ID: &str = "space-stats";

/// Returns the command result, or shows the error to the user.
fn ok_or_toast<T>(result: CommandResult<T>, message: &str, toaster: &leptoaster::ToasterContext) -> Option<T> {
    result
        .map_err(|err| try_exec!(Err::<(), _>(err), message, toaster))
        .ok()
}

/// Focuses the panel if the focused element has been removed after the user action.
///
/// For example, the selected menu item or the hidden search input.
/// Otherwise, the panel loses the focus even though the user still works with it.
fn keep_focus() {
    request_animation_frame(|| {
        let document = document();
        let is_focus_lost = document
            .active_element()
            .is_none_or(|element| document.body().is_some_and(|body| *body == element));

        if is_focus_lost && document.get_element_by_id(SPACE_STATS_ID).is_some() {
            focus_element(SPACE_STATS_ID);
        }
    });
}

/// Tab of the space stats panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Files,
    Images,
    Links,
    DeletedNotes,
}

impl Tab {
    const ALL: [Self; 4] = [Self::Files, Self::Images, Self::Links, Self::DeletedNotes];

    fn title(self) -> &'static str {
        match self {
            Self::Files => "Files",
            Self::Images => "Images",
            Self::Links => "Links",
            Self::DeletedNotes => "Deleted notes",
        }
    }

    /// Returns the search input placeholder, or [None] if the tab content can not be searched.
    fn search_placeholder(self) -> Option<&'static str> {
        match self {
            Self::Files => Some("Search file..."),
            Self::Images => None,
            Self::Links => Some("Search link..."),
            Self::DeletedNotes => Some("Search deleted note..."),
        }
    }

    fn icon(self) -> AnyView {
        match self {
            Self::Files => view! { <FileIcon /> }.into_any(),
            Self::Images => view! { <ImageIcon /> }.into_any(),
            Self::Links => view! { <LinkIcon /> }.into_any(),
            Self::DeletedNotes => view! { <DeleteIcon /> }.into_any(),
        }
    }
}

/// Resizable panel on the right side of the window with the selected space stats.
///
/// It is rendered only when the user shows it and a space is selected.
#[component]
pub fn SpaceStats() -> impl IntoView {
    let global_state = expect_context::<RwSignal<GlobalState>>();
    let toaster = leptoaster::expect_toaster();

    let (width, set_width) = signal(SpaceStatsWidth::default());
    spawn_local(async move {
        let ui_state = try_exec!(ui_state().await, "Failed to load the UI state", toaster);
        set_width.set(ui_state.space_stats_width);
        global_state.update(|state| state.space_stats = ui_state.space_stats);
    });

    let save_width = move |()| {
        let width = width.get_untracked();
        spawn_local(async move {
            // The app works fine without the saved panel width, so the error is only logged.
            if let Err(error) = set_space_stats_width(width).await {
                error!(?error, "Failed to save the space stats panel width");
            }
        });
    };

    // The selected tab and the search query are kept when the user hides the panel or selects another space.
    let (selected_tab, set_selected_tab) = signal(Tab::default());
    let search_query = SearchQuery::new(None);
    let search_placeholder = move || selected_tab.get().search_placeholder();
    let is_search_visible = Memo::new(move |_| search_placeholder().is_some() && search_query.with(Option::is_some));

    let config = expect_context::<RwSignal<Config>>();
    // The listener is attached to the panel, so it handles key presses only when the focus is inside the panel.
    // Handled key presses are not propagated. Otherwise, they also open or close the notes search.
    let on_keydown = move |ev: KeyboardEvent| {
        keep_focus();

        let is_find = config.with_untracked(|config| config.key_bindings.find_note.matches(&ev));
        if is_find {
            ev.prevent_default();
            ev.stop_propagation();

            if selected_tab.get_untracked().search_placeholder().is_some() {
                search_query.update(|query| {
                    query.get_or_insert_default();
                });
                focus_element(SEARCH_INPUT_ID);
            }
        } else if ev.key() == "Escape" && is_search_visible.get_untracked() && !ev.default_prevented() {
            ev.prevent_default();
            ev.stop_propagation();

            search_query.set(None);
        }
    };

    let space_id = Memo::new(move |_| {
        global_state.with(|state| match state.space_stats {
            SpaceStatsState::Shown => state.selected_space.as_ref().map(|space| space.id),
            SpaceStatsState::Hidden => None,
        })
    });

    view! {
        <Show when=move || space_id.with(Option::is_some)>
            <ResizeHandle
                resized_element=ResizedElement::Next
                on_resize=move |width: u32| set_width.set(width.into())
                on_resize_end=save_width
            />
            <div
                id=SPACE_STATS_ID
                class="space-stats"
                style:width=move || format!("{}px", u32::from(width.get()))
                // The user can focus the panel by clicking on any place in it.
                tabindex="-1"
                on:keydown=on_keydown
                on:click=move |_| keep_focus()
            >
                <div class="space-stats-tabs" role="tablist">
                    {Tab::ALL
                        .into_iter()
                        .map(|tab| view! {
                            <button
                                class="space-stats-tab"
                                class:space-stats-tab-selected=move || selected_tab.get() == tab
                                role="tab"
                                aria-selected=move || (selected_tab.get() == tab).to_string()
                                title=tab.title()
                                on:click=move |_| set_selected_tab.set(tab)
                            >
                                {tab.icon()}
                            </button>
                        })
                        .collect_view()}
                </div>
                <Show when=move || is_search_visible.get()>
                    <SearchInput
                        query=search_query
                        placeholder=Signal::derive(move || search_placeholder().unwrap_or_default())
                    />
                </Show>
                <div class="space-stats-content">
                    {move || space_id.get().map(|space_id| match selected_tab.get() {
                        Tab::Files => view! { <Files space_id search_query /> }.into_any(),
                        Tab::Images => view! { <Images space_id /> }.into_any(),
                        Tab::Links => view! { <Links search_query /> }.into_any(),
                        Tab::DeletedNotes => view! { <DeletedNotes space_id search_query /> }.into_any(),
                    })}
                </div>
            </div>
        </Show>
    }
}
