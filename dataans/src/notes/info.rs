use common::Config;
use common::space::{DeleteSpace, Id as SpaceId, OwnedSpace, UpdateSpace};
use leptos::callback::Callback;
use leptos::ev::keydown;
use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_use_document::use_document;
use leptos_use_event_listener::use_event_listener;

use crate::backend::convert_file_src;
use crate::backend::file::pick_avatar;
use crate::backend::spaces::{delete_space, list_spaces, update_space};
use crate::common::Confirm;
use crate::dom::MatchKeyBinding;

/// Header of the selected space: avatar, title, and space actions.
///
/// The avatar and the title can be edited in place.
#[component]
pub fn Info(
    current_space: OwnedSpace,
    set_spaces: SignalSetter<Vec<OwnedSpace>>,
    delete_state_space: SignalSetter<SpaceId>,
    #[prop(into)] toggle_note_search: Callback<(), ()>,
    config: Config,
) -> impl IntoView {
    let (edit_title, set_edit_title) = signal(false);
    let (show_delete_modal, set_show_delete_modal) = signal(false);

    let space_id = current_space.id;
    let delete_space = move || {
        spawn_local(async move {
            delete_space(DeleteSpace { id: space_id })
                .await
                .expect("space deleting should not fail");
            delete_state_space.set(space_id);
        });
    };

    let key_bindings = &config.key_bindings;
    let edit_current_space = key_bindings.edit_current_space.clone();
    let delete_current_space = key_bindings.delete_current_space.clone();
    let find_note_in_selected_space = key_bindings.find_note_in_selected_space.clone();

    let _ = use_event_listener(use_document(), keydown, move |ev| {
        if edit_current_space.matches(&ev) {
            ev.prevent_default();
            set_edit_title.set(true);
        }

        if delete_current_space.matches(&ev) {
            ev.prevent_default();
            set_show_delete_modal.set(true);
        }

        if find_note_in_selected_space.matches(&ev) {
            ev.prevent_default();
            toggle_note_search.run(());
        }
    });

    let delete_message = format!("Confirm '{}' space deletion.", current_space.name.as_ref());

    view! {
        <div class="info">
            <div class="space-info">
                <SpaceAvatar space=current_space.clone() set_spaces />
                <SpaceTitle space=current_space edit_title set_edit_title set_spaces />
            </div>
            <div>
                <div class="horizontal">
                    <button
                        class="tool"
                        title="Find note"
                        on:click=move |_| toggle_note_search.run(())
                    >
                        <img alt="find note" src="/public/icons/search.svg" />
                    </button>
                    <button
                        class="tool"
                        title="Delete space"
                        on:click=move |_| set_show_delete_modal.set(true)
                    >
                        <img alt="delete space" src="/public/icons/delete-space.png" />
                    </button>
                </div>
            </div>
            <Show when=move || show_delete_modal.get()>
                <Confirm
                    message=delete_message.clone()
                    on_confirm=move || delete_space()
                    on_cancel=move || set_show_delete_modal.set(false)
                />
            </Show>
        </div>
    }
}

/// Space avatar image.
///
/// Shows an edit button on hover.
/// Clicking it opens a file picker and saves the selected image as the new avatar.
#[component]
fn SpaceAvatar(space: OwnedSpace, set_spaces: SignalSetter<Vec<OwnedSpace>>) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let global_config = expect_context::<RwSignal<Config>>();

    let avatar_src = {
        let path = space.avatar.path().to_owned();
        move || convert_file_src(&path, &global_config.get().app.base_path)
    };

    let change_avatar = move |_| {
        let toaster = toaster.clone();
        let space = space.clone();
        spawn_local(async move {
            let Some(avatar) = try_exec!(pick_avatar().await, "Failed to pick an avatar", toaster) else {
                return;
            };
            // TODO(#224): set the space avatar using the `set_space_avatar` command.
            let _avatar = avatar;
            try_exec!(
                update_space(UpdateSpace {
                    id: space.id,
                    name: space.name,
                })
                .await,
                "Failed to update the space avatar",
                toaster
            );
            refresh_spaces(toaster, set_spaces).await;
        });
    };

    view! {
        <div class="space-info-avatar">
            <img alt="space avatar image" src=avatar_src />
            <button class="tool space-info-avatar-edit" title="Change space avatar" on:click=change_avatar>
                <img alt="change space avatar" src="/public/icons/edit-space.svg" />
            </button>
        </div>
    }
}

/// Space title with an edit button.
///
/// In edit mode the title becomes an input and the edit button becomes a submit button.
/// `Enter` saves the new title, `Escape` discards it.
#[component]
fn SpaceTitle(
    space: OwnedSpace,
    edit_title: ReadSignal<bool>,
    set_edit_title: WriteSignal<bool>,
    set_spaces: SignalSetter<Vec<OwnedSpace>>,
) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();

    let current_name = space.name.to_string();
    let (new_name, set_new_name) = signal(current_name.clone());
    let ref_input = NodeRef::<html::Input>::new();

    Effect::new(move |_| {
        if edit_title.get() {
            ref_input.on_load(|input| {
                if let Err(err) = input.focus() {
                    warn!(error = ?err, "Can not focus space name input");
                }
            });
        }
    });

    let cancel = {
        let current_name = current_name.clone();
        move || {
            set_new_name.set(current_name.clone());
            set_edit_title.set(false);
        }
    };

    let submit = move || {
        let name = new_name.get_untracked();
        set_edit_title.set(false);

        if name == space.name.as_ref() {
            return;
        }

        let toaster = toaster.clone();
        let space = space.clone();
        spawn_local(async move {
            try_exec!(
                update_space(UpdateSpace {
                    id: space.id,
                    name: name.into(),
                })
                .await,
                "Failed to update the space name",
                toaster
            );
            refresh_spaces(toaster, set_spaces).await;
        });
    };

    let on_keydown = {
        let submit = submit.clone();
        move |ev: web_sys::KeyboardEvent| match ev.key().as_str() {
            "Enter" => {
                ev.prevent_default();
                submit();
            }
            "Escape" => {
                ev.prevent_default();
                cancel();
            }
            _ => {}
        }
    };

    view! {
        <Show
            when=move || edit_title.get()
            fallback=move || view! {
                <span class="space-name">{current_name.clone()}</span>
                <button class="tool" title="Edit space name" on:click=move |_| set_edit_title.set(true)>
                    <img alt="edit space name" src="/public/icons/edit-space.svg" />
                </button>
            }
        >
            <input
                node_ref=ref_input
                type="text"
                class="input space-name-input"
                placeholder="Space name"
                prop:value=new_name
                on:input=move |ev| set_new_name.set(event_target_value(&ev))
                on:keydown=on_keydown.clone()
            />
            <button class="tool" title="Save space name" on:click={
                let submit = submit.clone();
                move |_| submit()
            }>
                <img alt="save space name" src="/public/icons/accept.png" />
            </button>
        </Show>
    }
}

/// Reloads spaces from the backend and updates the app state.
async fn refresh_spaces(toaster: leptoaster::ToasterContext, set_spaces: SignalSetter<Vec<OwnedSpace>>) {
    let spaces = try_exec!(list_spaces().await, "Failed to list spaces", toaster);
    set_spaces.set(spaces);
}
