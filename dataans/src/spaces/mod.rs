mod found_notes_list;
mod space;
mod spaces_list;
pub mod tools;

use common::Config;
use common::note::Id as NoteId;
use common::profile::{SpacesBarState, SpacesBarWidth, Sync, SyncMode, UserContext};
use common::space::OwnedSpace;
use leptos::ev::keydown;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_use_document::use_document;
use leptos_use_event_listener::use_event_listener;

use self::found_notes_list::FoundNotesList;
use self::space::Space;
use self::spaces_list::SpacesList;
use self::tools::Tools;
use crate::FindNoteMode;
use crate::app::GlobalState;
use crate::backend::notes::list_notes;
use crate::backend::spaces::{list_spaces, on_select_space};
use crate::backend::sync::{toast_sync_successful, trigger_full_sync};
use crate::backend::ui_state::{
    set_spaces_bar_state as save_spaces_bar_state, set_spaces_bar_width as save_spaces_bar_width, ui_state,
};
use crate::common::ResizeHandle;
use crate::common::icons::{RefreshIcon, SettingsIcon};
use crate::dom::focus_element;

#[component]
pub fn Spaces(spaces: Signal<Vec<OwnedSpace>>, set_spaces: SignalSetter<Vec<OwnedSpace>>) -> impl IntoView {
    let global_state = expect_context::<RwSignal<GlobalState>>();

    spawn_local(async move {
        set_spaces.set(list_spaces().await.expect("loaded spaces"));
    });

    let spaces_bar_width = RwSignal::new(SpacesBarWidth::default());

    // The UI state is loaded here and not in the `App` component because only the main window has the spaces bar.
    // Other windows (e.g., App-Info) are not allowed to call the `ui_state` command.
    let t = leptoaster::expect_toaster();
    spawn_local(async move {
        let ui_state = try_exec!(ui_state().await, "Failed to load the UI state", t);
        spaces_bar_width.set(ui_state.spaces_bar_width);
        global_state.update(|state| state.spaces_bar = ui_state.spaces_bar);
    });

    let (selected_space, set_selected_space_s) = create_slice(
        global_state,
        |state| state.selected_space.clone(),
        |state, space| state.selected_space = Some(space),
    );
    let (_, set_notes) = create_slice(global_state, |_state| (), |state, notes| state.notes = notes);
    let (find_note_mode, set_find_node_mode) = create_slice(
        global_state,
        |state| state.find_note_mode.clone(),
        |state, find_note_mode| state.find_note_mode = find_note_mode,
    );
    let set_selected_space = move |space: OwnedSpace| {
        let space_id = space.id;
        set_selected_space_s.set(space);
        spawn_local(async move {
            set_notes.set(list_notes(space_id).await.expect("Notes listing should not fail"));
        });
    };

    let t = leptoaster::expect_toaster();
    spawn_local(async move {
        try_exec!(
            on_select_space(move |space_id| {
                let space = global_state
                    .with_untracked(|state| state.spaces.iter().find(|space| space.id == space_id).cloned());
                if let Some(space) = space {
                    set_find_node_mode.set(FindNoteMode::None);
                    set_selected_space(space);
                } else {
                    warn!(?space_id, "Space to select not found");
                }
            })
            .await,
            "Failed to listen on space selection events",
            t
        );
    });

    let focus_note = move |note_id: NoteId, space: OwnedSpace| {
        let space_id = space.id;
        set_selected_space_s.set(space);
        spawn_local(async move {
            set_notes.set(list_notes(space_id).await.expect("Notes listing should not fail"));
            focus_element(note_id.to_string());
        });
    };
    let spaces_minimized =
        Signal::derive(move || global_state.with(|state| state.spaces_bar_state() == SpacesBarState::Minimized));
    let toggle_spaces_bar = Callback::new(move |()| {
        let spaces_bar = global_state.with_untracked(|state| state.spaces_bar.toggled());
        let save = global_state
            .try_update(|state| state.set_spaces_bar_state(spaces_bar))
            .unwrap_or(false);
        if save {
            spawn_local(async move {
                // The app works fine without the saved spaces list state, so the error is only logged.
                if let Err(error) = save_spaces_bar_state(spaces_bar).await {
                    error!(?error, "Failed to save the spaces bar state");
                }
            });
        }
    });

    let save_width = move |()| {
        let width = spaces_bar_width.get_untracked();
        spawn_local(async move {
            // The app works fine without the saved spaces bar width, so the error is only logged.
            if let Err(error) = save_spaces_bar_width(width).await {
                error!(?error, "Failed to save the spaces bar width");
            }
        });
    };

    let (query, set_query) = signal(String::new());

    let toaster = leptoaster::expect_toaster();

    let app_info_window_toaster = toaster.clone();
    let show_app_info_window = move |_| open_app_info_window(app_info_window_toaster.clone());

    let user_context = expect_context::<RwSignal<Option<UserContext>>>();
    // The synchronization of all groups may take a while: the button is disabled until it finishes.
    let (is_syncing, set_is_syncing) = signal(false);

    let global_config = expect_context::<RwSignal<Config>>();

    view! {
        <div
            class="spaces-container"
            style:width=move || (!spaces_minimized.get()).then(|| format!("{}px", u32::from(spaces_bar_width.get())))
        >
            {move || view! {
                <Tools
                    spaces_minimized
                    toggle_spaces_bar
                    is_searching=Signal::derive(move || find_note_mode.get() != FindNoteMode::None)
                    set_find_node_mode
                    set_query=set_query.into()
                    config=global_config.get()
                />
            }}
            {move || {
                let config = global_config.get();
                match find_note_mode.get() {
                    FindNoteMode::None => view!{
                        <SpacesList config selected_space spaces spaces_minimized set_selected_space />
                    }.into_any(),
                    FindNoteMode::FindNote { space } => {
                        let _ = use_event_listener(use_document(), keydown, move |ev| {
                            if ev.key() == "Escape" {
                                ev.prevent_default();
                                set_find_node_mode.set(FindNoteMode::None)
                            }
                        });

                        view! {
                            <FoundNotesList config query search_in_space=space focus_note />
                        }
                    }.into_any(),
                }
            }}
            <div class="spaces-actions">
                {move || if let Some(UserContext { sync_config: Sync { mode: SyncMode::Manual, .. } }) = user_context.get() {
                    let sync_toaster = toaster.clone();
                    let start_full_sync = move |_| {
                        if is_syncing.get_untracked() {
                            return;
                        }
                        set_is_syncing.set(true);

                        let t = sync_toaster.clone();
                        spawn_local(async move {
                            let result = trigger_full_sync().await;
                            set_is_syncing.set(false);
                            try_exec!(result, "Synchronization failed", t);
                            toast_sync_successful(&t);
                        });
                    };

                    view!{
                        <button
                            title=move || if is_syncing.get() { "Synchronizing..." } else { "Sync all groups" }
                            class="tool"
                            class:tool-labeled=move || !spaces_minimized.get()
                            class:syncing=move || is_syncing.get()
                            disabled=move || is_syncing.get()
                            on:click=start_full_sync
                        >
                            <RefreshIcon />
                            <Show when=move || !spaces_minimized.get()>
                                <span class="tool-label">"Synchronize"</span>
                            </Show>
                        </button>
                    }.into_any()
                } else {
                    view! { <span /> }.into_any()
                }}
                <button
                    title="Options"
                    class="tool"
                    class:tool-labeled=move || !spaces_minimized.get()
                    on:click=show_app_info_window
                >
                    <SettingsIcon />
                    <Show when=move || !spaces_minimized.get()>
                        <span class="tool-label">"Options"</span>
                    </Show>
                </button>
            </div>
        </div>
        <Show when=move || !spaces_minimized.get()>
            <ResizeHandle
                on_resize=move |width: u32| spaces_bar_width.set(width.into())
                on_resize_end=save_width
            />
        </Show>
    }
}

/// Opens the app info window.
///
/// Shows an error toast if the window can not be opened.
pub fn open_app_info_window(toaster: leptoaster::ToasterContext) {
    spawn_local(async move {
        try_exec!(
            crate::backend::window::show_app_info_window().await,
            "Failed to open the app info window",
            toaster
        );
    });
}
