use common::Config;
use common::group::{Group, Id as GroupId};
use common::profile::UserContext;
use common::space::{CreateSpace, DeleteSpace, Id as SpaceId, OwnedSpace, UpdateSpace};
use leptos::callback::Callback;
use leptos::ev::keydown;
use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_use_document::use_document;
use leptos_use_event_listener::use_event_listener;
use uuid::Uuid;

use crate::app::GlobalState;
use crate::backend::convert_file_src;
use crate::backend::file::pick_avatar;
use crate::backend::spaces::{create_space, delete_space, list_spaces, purge_space, set_space_avatar, update_space};
use crate::backend::sync::{sync_group, toast_sync_successful};
use crate::common::icons::{AcceptIcon, DeleteIcon, EditIcon, PurgeIcon, RefreshIcon, SearchIcon};
use crate::common::{Confirm, MenuItem, MoreMenu, PhraseConfirm, SpaceName, group_name_style, plain_space_name};
use crate::dom::MatchKeyBinding;

/// Header of the notes panel.
///
/// Renders the space creation form when the user creates a new space,
/// the selected space info when a space is selected, and an empty header otherwise.
#[component]
pub fn Header(
    current_space: Signal<Option<OwnedSpace>>,
    set_spaces: SignalSetter<Vec<OwnedSpace>>,
    delete_state_space: SignalSetter<SpaceId>,
    #[prop(into)] toggle_note_search: Callback<(), ()>,
    config: Signal<Config>,
) -> impl IntoView {
    let global_state = expect_context::<RwSignal<GlobalState>>();
    let creating_space = Memo::new(move |_| global_state.with(|state| state.creating_space));

    move || {
        if creating_space.get() {
            view! { <CreateSpaceForm default_group=current_space.get_untracked().map(|space| space.group_id) /> }
                .into_any()
        } else if let Some(current_space) = current_space.get() {
            view! { <Info current_space set_spaces delete_state_space toggle_note_search config=config.get() /> }
                .into_any()
        } else {
            view! { <div class="info" /> }.into_any()
        }
    }
}

/// Inline space creation form: space name, space group, and form actions.
///
/// `Enter` creates the space, `Escape` cancels the creation.
#[component]
fn CreateSpaceForm(default_group: Option<GroupId>) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let global_state = expect_context::<RwSignal<GlobalState>>();
    let groups = expect_context::<RwSignal<Vec<Group>>>();

    let (space_name, set_space_name) = signal(String::new());
    let (group_id, set_group_id) =
        signal(default_group.or_else(|| groups.with_untracked(|groups| groups.first().map(|group| group.id))));
    // Groups are loaded asynchronously, so the first group may appear after the form is rendered.
    Effect::new(move |_| {
        if group_id.get_untracked().is_none()
            && let Some(group) = groups.with(|groups| groups.first().map(|group| group.id))
        {
            set_group_id.set(Some(group));
        }
    });

    let ref_input = NodeRef::<html::Input>::new();
    Effect::new(move |_| {
        ref_input.on_load(|input| {
            if let Err(err) = input.focus() {
                warn!(error = ?err, "Can not focus space name input");
            }
        });
    });

    let cancel = move || global_state.update(|state| state.creating_space = false);

    let create = move || {
        let name = space_name.get_untracked();
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let Some(group_id) = group_id.get_untracked() else {
            return;
        };

        let space_data = CreateSpace {
            id: Uuid::new_v4().into(),
            name: name.to_owned().into(),
            group_id,
        };
        let toaster = toaster.clone();
        spawn_local(async move {
            let space = try_exec!(create_space(space_data).await, "Failed to create the space", toaster);
            global_state.update(|state| {
                state.add_space(space.clone());
                state.selected_space = Some(space);
                // The new space has no notes.
                state.notes.clear();
                state.creating_space = false;
            });
        });
    };

    let on_keydown = {
        let create = create.clone();
        move |ev: web_sys::KeyboardEvent| match ev.key().as_str() {
            "Enter" => {
                ev.prevent_default();
                create();
            }
            "Escape" => {
                ev.prevent_default();
                cancel();
            }
            _ => {}
        }
    };

    view! {
        <div class="info">
            <div class="space-info">
                <input
                    node_ref=ref_input
                    type="text"
                    class="input space-name-input"
                    placeholder="Space name"
                    prop:value=space_name
                    on:input=move |ev| set_space_name.set(event_target_value(&ev))
                    on:keydown=on_keydown
                />
                {move || {
                    let groups = groups.get();
                    if groups.is_empty() {
                        view! { <span>"Create a group in the app settings first."</span> }.into_any()
                    } else {
                        view! { <GroupSelect groups selected=group_id on_select=move |id| set_group_id.set(Some(id)) /> }.into_any()
                    }
                }}
                <button class="button_cancel" title="Cancel space creation" on:click=move |_| cancel()>
                    "Cancel"
                </button>
                <button
                    class="button_ok"
                    title="Create space"
                    disabled=move || group_id.get().is_none() || space_name.with(|name| name.trim().is_empty())
                    on:click=move |_| create()
                >
                    "Create"
                </button>
            </div>
        </div>
    }
}

/// Group dropdown of the space creation form.
#[component]
fn GroupSelect(
    groups: Vec<Group>,
    selected: ReadSignal<Option<GroupId>>,
    #[prop(into)] on_select: Callback<(GroupId,), ()>,
) -> impl IntoView {
    let (show_options, set_show_options) = signal(false);

    let selected_name = {
        let groups = groups.clone();
        move || {
            selected
                .get()
                .and_then(|id| groups.iter().find(|group| group.id == id))
                .map(|group| group.name.to_string())
                .unwrap_or_else(|| "Select group".to_owned())
        }
    };

    view! {
        <div class="menu" on:mouseleave=move |_| set_show_options.set(false)>
            <button
                class="dropdown-trigger"
                title="Space group"
                on:click=move |_| set_show_options.update(|show| *show = !*show)
            >
                <span>{selected_name}</span>
                <span>"▾"</span>
            </button>
            <Show when=move || show_options.get()>
                <div class="menu-items dropdown-items">
                    {groups
                        .iter()
                        .map(|group| {
                            let id = group.id;
                            view! {
                                <button
                                    class="menu-item"
                                    on:click=move |_| {
                                        set_show_options.set(false);
                                        on_select.run((id,));
                                    }
                                >
                                    {group.name.to_string()}
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
            </Show>
        </div>
    }
}

/// Header of the selected space: avatar, group, title, and space actions.
///
/// The avatar, group, and title are rendered as a path: `<avatar> / <group> / <title>`.
/// The avatar and the title can be edited in place.
#[component]
fn Info(
    current_space: OwnedSpace,
    set_spaces: SignalSetter<Vec<OwnedSpace>>,
    delete_state_space: SignalSetter<SpaceId>,
    #[prop(into)] toggle_note_search: Callback<(), ()>,
    config: Config,
) -> impl IntoView {
    let (edit_title, set_edit_title) = signal(false);
    let (show_delete_modal, set_show_delete_modal) = signal(false);
    let (show_purge_modal, set_show_purge_modal) = signal(false);
    let toaster = leptoaster::expect_toaster();

    let space_id = current_space.id;
    let delete_space = move || {
        spawn_local(async move {
            delete_space(DeleteSpace { id: space_id })
                .await
                .expect("space deleting should not fail");
            delete_state_space.set(space_id);
        });
    };

    let purge_space = move || {
        set_show_purge_modal.set(false);
        let toaster = toaster.clone();
        spawn_local(async move {
            try_exec!(purge_space(space_id).await, "Failed to purge the space", toaster);
            delete_state_space.set(space_id);
        });
    };

    let more_actions = vec![
        MenuItem {
            icon: ViewFn::from(|| view! { <DeleteIcon /> }),
            label: "Delete space",
            on_select: Callback::new(move |_| set_show_delete_modal.set(true)),
        },
        MenuItem {
            icon: ViewFn::from(|| view! { <PurgeIcon /> }),
            label: "Purge space",
            on_select: Callback::new(move |_| set_show_purge_modal.set(true)),
        },
    ];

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

    let plain_name = plain_space_name(current_space.name.as_ref());
    let delete_message = format!("Confirm '{plain_name}' space deletion.");
    let purge_message = format!("Purge '{plain_name}' space? All its notes and files will be erased permanently.");

    view! {
        <div class="info">
            <div class="space-info">
                <SpaceGroup group_id=current_space.group_id />
                <span class="space-path-separator">"/"</span>
                <SpaceAvatar space=current_space.clone() set_spaces />
                <SpaceTitle space=current_space.clone() edit_title set_edit_title set_spaces />
            </div>
            <div>
                <div class="horizontal">
                    <button
                        class="tool"
                        title="Find note"
                        on:click=move |_| toggle_note_search.run(())
                    >
                        <SearchIcon />
                    </button>
                    <MoreMenu items=more_actions open_down=true />
                </div>
            </div>
            <Show when=move || show_delete_modal.get()>
                <Confirm
                    message=delete_message.clone()
                    on_confirm=move || delete_space()
                    on_cancel=move || set_show_delete_modal.set(false)
                />
            </Show>
            <Show when=move || show_purge_modal.get()>
                <PhraseConfirm
                    message=purge_message.clone()
                    on_confirm=purge_space.clone()
                    on_cancel=move || set_show_purge_modal.set(false)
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
            let Some(avatar) = try_exec!(pick_avatar(space.id).await, "Failed to pick an avatar", toaster) else {
                return;
            };
            try_exec!(
                set_space_avatar(space.id, Some(avatar.id)).await,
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
                <EditIcon />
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
                <span class="space-name"><SpaceName name=current_name.clone() /></span>
                <button class="tool" title="Edit space name" on:click=move |_| set_edit_title.set(true)>
                    <EditIcon />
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
                <AcceptIcon />
            </button>
        </Show>
    }
}

/// Name of the space group with the group sync button.
///
/// The group name has the group color background.
///
/// The sync button is shown only when the user is signed in to the sync server.
#[component]
fn SpaceGroup(group_id: GroupId) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let groups = expect_context::<RwSignal<Vec<Group>>>();
    let user_context = expect_context::<RwSignal<Option<UserContext>>>();
    let (is_syncing, set_is_syncing) = signal(false);

    let sync = move |_| {
        if is_syncing.get_untracked() {
            return;
        }
        set_is_syncing.set(true);

        let toaster = toaster.clone();
        spawn_local(async move {
            let result = sync_group(group_id).await;
            set_is_syncing.set(false);
            try_exec!(result, "Synchronization failed", toaster);
            toast_sync_successful(&toaster);
        });
    };

    let group = move || groups.with(|groups| groups.iter().find(|group| group.id == group_id).cloned());
    let group_name = move || {
        group()
            .map(|group| group.name.to_string())
            .unwrap_or_else(|| "Unknown group".to_owned())
    };
    // The unknown group (e.g., groups are not loaded yet) is rendered with the default color.
    let style = move || group_name_style(&group().map(|group| group.color).unwrap_or_default());

    view! {
        <div class="space-group">
            <span class="space-group-name" style=style>{group_name}</span>
            <Show when=move || user_context.with(Option::is_some)>
                <button
                    class="tool space-group-sync"
                    class:syncing=move || is_syncing.get()
                    title=move || if is_syncing.get() { "Synchronizing..." } else { "Sync group" }
                    disabled=move || is_syncing.get()
                    on:click=sync.clone()
                >
                    <RefreshIcon />
                </button>
            </Show>
        </div>
    }
}

/// Reloads spaces from the backend and updates the app state.
async fn refresh_spaces(toaster: leptoaster::ToasterContext, set_spaces: SignalSetter<Vec<OwnedSpace>>) {
    let spaces = try_exec!(list_spaces().await, "Failed to list spaces", toaster);
    set_spaces.set(spaces);
}
