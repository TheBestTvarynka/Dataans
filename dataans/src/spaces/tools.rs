use common::Config;
use leptos::ev::keydown;
use leptos::prelude::*;
use leptos_use_document::use_document;
use leptos_use_event_listener::use_event_listener;
use web_sys::KeyboardEvent;

use super::open_app_info_window;
use crate::FindNoteMode;
use crate::app::GlobalState;
use crate::common::icons::{PlusIcon, SideLeftIcon, SideRightIcon};
use crate::dom::{MatchKeyBinding, focus_element};

pub const SEARCH_NOTE_INPUT_ID: &str = "search-note-input";

#[component]
pub fn Tools(
    spaces_minimized: Signal<bool>,
    toggle_spaces_bar: Callback<()>,
    /// The spaces bar can not be minimized in the notes search mode.
    is_searching: Signal<bool>,
    set_find_node_mode: SignalSetter<FindNoteMode>,
    set_query: SignalSetter<String>,
    config: Config,
) -> impl IntoView {
    let global_state = expect_context::<RwSignal<GlobalState>>();
    // The space creation form is rendered in the notes header.
    let start_space_creation = move || global_state.update(|state| state.creating_space = true);

    let class = move || {
        if spaces_minimized.get() {
            "tools tools-vertical"
        } else {
            "tools"
        }
    };

    let key_bindings = &config.key_bindings;
    let toggle_spaces_bar_key = key_bindings.toggle_spaces_bar.clone();
    let create_space = key_bindings.create_space.clone();
    let find_note = key_bindings.find_note.clone();
    let open_app_info = key_bindings.open_app_info.clone();
    let toaster = leptoaster::expect_toaster();

    let _ = use_event_listener(use_document(), keydown, move |ev| {
        if toggle_spaces_bar_key.matches(&ev) {
            ev.prevent_default();
            toggle_spaces_bar.run(());
        }

        if create_space.matches(&ev) {
            ev.prevent_default();
            start_space_creation();
        }

        if find_note.matches(&ev) {
            ev.prevent_default();

            set_find_node_mode.set(FindNoteMode::FindNote { space: None });
            focus_element(SEARCH_NOTE_INPUT_ID);
        }

        if open_app_info.matches(&ev) {
            ev.prevent_default();
            open_app_info_window(toaster.clone());
        }
    });

    let key_down = move |key: KeyboardEvent| {
        if key.key() == "Enter" {
            key.prevent_default();
            set_find_node_mode.set(FindNoteMode::FindNote { space: None });
        }
    };

    view! {
        <div class=class>
            <Show when=move || !spaces_minimized.get()>
                <button class="tool" title="Add a new space" on:click=move |_| start_space_creation()>
                    <PlusIcon />
                </button>
            </Show>
            <input
                id=SEARCH_NOTE_INPUT_ID
                type="text"
                placeholder="Search note..."
                class="input"
                style=move || if spaces_minimized.get() {
                    "display: none; flex-grow: 1"
                } else {
                    "flex-grow: 1"
                }
                on:input=move |ev| set_query.set(event_target_value(&ev))
                on:keydown=key_down
                // prop:value=space_name
            />
            <Show when=move || !is_searching.get()>
                <button class="tool" title="Toggle panel" on:click=move |_| toggle_spaces_bar.run(())>
                    {move || if spaces_minimized.get() {
                        view! { <SideRightIcon /> }.into_any()
                    } else {
                        view! { <SideLeftIcon /> }.into_any()
                    }}
                </button>
            </Show>
        </div>
    }
}
