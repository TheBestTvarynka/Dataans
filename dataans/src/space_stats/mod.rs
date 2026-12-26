//! Space stats panel: files, images, links, and deleted notes of the selected space.

mod deleted_notes;
mod files;
mod links;

use common::error::CommandResult;
use common::profile::{SpaceStatsState, SpaceStatsWidth};
use leptos::prelude::*;
use leptos::task::spawn_local;

use self::deleted_notes::DeletedNotes;
use self::files::{Files, Images};
use self::links::Links;
use crate::app::GlobalState;
use crate::backend::ui_state::{set_space_stats_width, ui_state};
use crate::common::icons::{DeleteIcon, FileIcon, ImageIcon, LinkIcon};
use crate::common::{ResizeHandle, ResizedElement};

/// Returns the command result, or shows the error to the user.
fn ok_or_toast<T>(result: CommandResult<T>, message: &str, toaster: &leptoaster::ToasterContext) -> Option<T> {
    result
        .map_err(|err| try_exec!(Err::<(), _>(err), message, toaster))
        .ok()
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

    // The selected tab is kept when the user hides the panel or selects another space.
    let (selected_tab, set_selected_tab) = signal(Tab::default());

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
            <div class="space-stats" style:width=move || format!("{}px", u32::from(width.get()))>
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
                <div class="space-stats-content">
                    {move || space_id.get().map(|space_id| match selected_tab.get() {
                        Tab::Files => view! { <Files space_id /> }.into_any(),
                        Tab::Images => view! { <Images space_id /> }.into_any(),
                        Tab::Links => view! { <Links /> }.into_any(),
                        Tab::DeletedNotes => view! { <DeletedNotes space_id /> }.into_any(),
                    })}
                </div>
            </div>
        </Show>
    }
}
