use common::Config;
use common::group::{Color, CreateGroup, Group, Id as GroupId};
use common::profile::UserContext;
use common::space::OwnedSpace;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::backend::convert_file_src;
use crate::backend::groups::{
    create_group, delete_group, emit_groups_updated, join_group, leave_group, list_groups, set_group_color,
};
use crate::backend::spaces::{emit_select_space, list_spaces};
use crate::backend::sync::{sync_group, toast_sync_successful};
use crate::common::{PhraseConfirm, SpaceName, group_name_style};
use crate::notes::md_node::InlineCode;
use crate::notes::short_month;

/// Sync device groups: group list, group creation, group color, and group deletion.
#[component]
pub fn Groups() -> impl IntoView {
    let groups = expect_context::<RwSignal<Vec<Group>>>();
    let user_context = expect_context::<RwSignal<Option<UserContext>>>();
    let (show_create_form, set_show_create_form) = signal(false);
    let (show_join_form, set_show_join_form) = signal(false);
    let on_create_form_close = move |_: Option<Group>| set_show_create_form.set(false);
    let is_form_shown = move || show_create_form.get() || show_join_form.get();

    view! {
        <div class="app-info-section">
            <h2>"Groups"</h2>
            <span class="app-info-section-description">
                "Every space belongs to a sync device group. Devices in the same group share the group spaces."
            </span>
            <div class="app-info-group-actions">
                <button class="button_ok" on:click=move |_| set_show_create_form.set(true) disabled=is_form_shown>
                    "Create group"
                </button>
                <button
                    class="button_ok"
                    on:click=move |_| set_show_join_form.set(true)
                    disabled=move || is_form_shown() || user_context.with(Option::is_none)
                    title=move || if user_context.with(Option::is_none) {
                        "Joining a group needs the sync server: set up the synchronization first."
                    } else {
                        "Add this device to a group created on another device."
                    }
                >
                    "Join group"
                </button>
            </div>
            <Show when=move || show_create_form.get()>
                <CreateGroupForm on_close=on_create_form_close />
            </Show>
            <Show when=move || show_join_form.get()>
                <JoinGroupForm on_close=move || set_show_join_form.set(false) />
            </Show>
            {move || {
                let groups = groups.get();
                if groups.is_empty() {
                    view! { <span>"No groups yet."</span> }.into_any()
                } else {
                    view! {
                        <div class="app-info-groups">
                            {groups.into_iter().map(|group| view! { <GroupItem group /> }).collect_view()}
                        </div>
                    }.into_any()
                }
            }}
        </div>
    }
}

/// The group: its name, color, actions, and spaces.
///
/// The group is created with the default color: the user changes it here after the group creation.
#[component]
fn GroupItem(group: Group) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let groups = expect_context::<RwSignal<Vec<Group>>>();
    let (show_leave_modal, set_show_leave_modal) = signal(false);
    let (show_delete_modal, set_show_delete_modal) = signal(false);

    let group_id = group.id;
    let leave = {
        let toaster = toaster.clone();
        move || {
            set_show_leave_modal.set(false);
            let toaster = toaster.clone();
            spawn_local(async move {
                try_exec!(leave_group(group_id).await, "Failed to leave the group", toaster);
                reload_groups(groups, toaster).await;
            });
        }
    };
    let change_color = {
        let toaster = toaster.clone();
        move |ev| {
            let color = Color::from(event_target_value(&ev));
            let toaster = toaster.clone();
            spawn_local(async move {
                try_exec!(
                    set_group_color(group_id, color).await,
                    "Failed to change the group color",
                    toaster
                );
                reload_groups(groups, toaster).await;
            });
        }
    };
    let delete = move || {
        set_show_delete_modal.set(false);
        let toaster = toaster.clone();
        spawn_local(async move {
            try_exec!(delete_group(group_id).await, "Failed to delete the group", toaster);
            reload_groups(groups, toaster).await;
        });
    };

    let created_at = group.created_at.as_ref();
    let created_at = format!(
        "{:02}/{}/{:04}",
        created_at.day(),
        short_month(created_at.month()),
        created_at.year()
    );
    let leave_message = format!(
        "Leave '{}' group? All its spaces, notes, and files will be removed from this device. \
        The group data on the sync server is kept, so you can join the group again.",
        group.name
    );
    let delete_message = format!(
        "Delete '{}' group? All its data will be removed from the sync server and this device. \
        Other devices will not be able to synchronize this group anymore. This can not be undone.",
        group.name
    );

    let (is_expanded, set_is_expanded) = signal(false);

    view! {
        <div class="app-info-group">
            <div class="app-info-group-header">
                <button
                    class="app-info-group-name"
                    title=move || if is_expanded.get() { "Hide group spaces" } else { "Show group spaces" }
                    on:click=move |_| set_is_expanded.update(|is_expanded| *is_expanded = !*is_expanded)
                >
                    <b>
                        <span class="app-info-group-chevron" class:app-info-group-chevron-expanded=is_expanded>
                            "▸"
                        </span>
                        <span class="app-info-group-name-badge" style=group_name_style(&group.color)>
                            {group.name.to_string()}
                        </span>
                    </b>
                    <span class="app-info-section-description">{format!("Created at {created_at}")}</span>
                </button>
                <div class="app-info-group-actions">
                    // The color is saved when the user closes the color picker, not on every picked color.
                    <input
                        type="color"
                        class="app-info-group-color"
                        title="Group color"
                        prop:value=group.color.to_string()
                        on:change=change_color
                    />
                    <button class="button_cancel" on:click=move |_| set_show_leave_modal.set(true)>
                        "Leave"
                    </button>
                    <button class="button_danger" on:click=move |_| set_show_delete_modal.set(true)>
                        "Delete"
                    </button>
                </div>
            </div>
            <Show when=move || is_expanded.get()>
                <GroupSpaces group_id />
            </Show>
            <Show when=move || show_leave_modal.get()>
                <PhraseConfirm
                    message=leave_message.clone()
                    on_confirm=leave.clone()
                    on_cancel=move || set_show_leave_modal.set(false)
                />
            </Show>
            <Show when=move || show_delete_modal.get()>
                <PhraseConfirm
                    message=delete_message.clone()
                    on_confirm=delete.clone()
                    on_cancel=move || set_show_delete_modal.set(false)
                />
            </Show>
        </div>
    }
}

/// The group spaces list.
///
/// Every space has a button that selects the space in the main window.
#[component]
fn GroupSpaces(group_id: GroupId) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    // `None` means the spaces are not loaded yet.
    let (spaces, set_spaces) = signal(Option::<Vec<OwnedSpace>>::None);

    spawn_local(async move {
        let spaces = try_exec!(list_spaces().await, "Failed to load spaces", toaster);
        set_spaces.set(Some(
            spaces.into_iter().filter(|space| space.group_id == group_id).collect(),
        ));
    });

    view! {
        <div class="app-info-group-spaces">
            {move || match spaces.get() {
                None => view! { <span class="app-info-section-description">"Loading spaces..."</span> }.into_any(),
                Some(spaces) if spaces.is_empty() => {
                    view! { <span class="app-info-section-description">"No spaces in this group."</span> }.into_any()
                }
                Some(spaces) => view! {
                    <table class="app-info-group-spaces-table">
                        {spaces.into_iter().map(|space| view! { <GroupSpace space /> }).collect_view()}
                    </table>
                }.into_any(),
            }}
        </div>
    }
}

#[component]
fn GroupSpace(space: OwnedSpace) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let global_config = expect_context::<RwSignal<Config>>();
    let space_id = space.id;
    // The config is loaded asynchronously: the avatar path is recomputed once the base path is known.
    let avatar_src = move || global_config.with(|config| convert_file_src(space.avatar.path(), &config.app.base_path));
    let select = move |_| {
        let toaster = toaster.clone();
        spawn_local(async move {
            try_exec!(emit_select_space(space_id).await, "Failed to select the space", toaster);
        });
    };

    view! {
        <tr>
            <td class="app-info-group-space-id">
                <InlineCode code=space_id.inner().to_string() />
            </td>
            <td class="app-info-group-space-name" on:click=select>
                <div class="app-info-group-space-name-content">
                    <img class="app-info-group-space-avatar" alt="space avatar image" src=avatar_src />
                    <span><SpaceName name=space.name.to_string() /></span>
                </div>
            </td>
        </tr>
    }
}

/// In-page group creation form.
///
/// `on_close` receives the created group or `None` if the user cancels the creation.
#[component]
pub fn CreateGroupForm(#[prop(into)] on_close: Callback<(Option<Group>,), ()>) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let groups = expect_context::<RwSignal<Vec<Group>>>();

    let (name, set_name) = signal(String::new());
    let (password, set_password) = signal(String::new());
    let (password_confirmation, set_password_confirmation) = signal(String::new());

    let validation_error = move || {
        let name = name.get();
        let name = name.trim();

        if name.is_empty() {
            Some("Group name is required.")
        } else if groups.with(|groups| groups.iter().any(|group| group.name.as_ref() == name)) {
            Some("A group with this name already exists.")
        } else if password.with(String::is_empty) {
            Some("Password is required.")
        } else if password.get() != password_confirmation.get() {
            Some("Passwords do not match.")
        } else {
            None
        }
    };

    // Group creation derives the group keys, which takes a noticeable time.
    let (is_creating, set_is_creating) = signal(false);

    let create = move |_| {
        if validation_error().is_some() || is_creating.get_untracked() {
            return;
        }
        set_is_creating.set(true);

        let group_data = CreateGroup {
            name: name.get_untracked().trim().to_owned().into(),
            password: password.get_untracked().into(),
        };
        let toaster = toaster.clone();
        spawn_local(async move {
            let result = create_group(group_data).await;
            set_is_creating.set(false);
            let group = try_exec!(result, "Failed to create the group", toaster);
            reload_groups(groups, toaster).await;
            on_close.run((Some(group),));
        });
    };

    view! {
        <div class="app-info-group-form">
            <h3>"New group"</h3>
            <label class="app-info-form-field">
                <span>"Name"</span>
                <input
                    type="text"
                    class="input"
                    prop:value=name
                    on:input=move |ev| set_name.set(event_target_value(&ev))
                />
            </label>
            <div class="app-info-form-row">
            <label class="app-info-form-field">
                <span>"Password"</span>
                <input
                    type="password"
                    class="input"
                    prop:value=password
                    on:input=move |ev| set_password.set(event_target_value(&ev))
                />
            </label>
            <label class="app-info-form-field">
                <span>"Confirm password"</span>
                <input
                    type="password"
                    class="input"
                    prop:value=password_confirmation
                    on:input=move |ev| set_password_confirmation.set(event_target_value(&ev))
                />
            </label>
            </div>
            <span class="app-info-warning">
                "The group name and password cannot be changed later. The password cannot be recovered: keep it safe. "
                "You will need it to add other devices to this group."
            </span>
            {move || validation_error().map(|error| view! { <span class="app-info-section-description">{error}</span> })}
            <div class="app-info-group-actions">
                <button class="button_cancel" on:click=move |_| on_close.run((None,))>"Cancel"</button>
                <button
                    class="button_ok"
                    on:click=create
                    disabled=move || is_creating.get() || validation_error().is_some()
                >
                    {move || if is_creating.get() { "Creating..." } else { "Create" }}
                </button>
            </div>
        </div>
    }
}

/// In-page form for joining an existing group.
///
/// The group must be created on another device and synchronized with the sync server.
/// The group data is downloaded right after joining.
#[component]
fn JoinGroupForm(#[prop(into)] on_close: Callback<(), ()>) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let groups = expect_context::<RwSignal<Vec<Group>>>();

    let (name, set_name) = signal(String::new());
    let (password, set_password) = signal(String::new());

    let validation_error = move || {
        let name = name.get();
        let name = name.trim();

        if name.is_empty() {
            Some("Group name is required.")
        } else if groups.with(|groups| groups.iter().any(|group| group.name.as_ref() == name)) {
            Some("A group with this name already exists on this device.")
        } else if password.with(String::is_empty) {
            Some("Password is required.")
        } else {
            None
        }
    };

    // Joining derives the group keys and downloads the group data, which takes a noticeable time.
    let (status, set_status) = signal(Option::<&'static str>::None);

    let join = move |_| {
        if validation_error().is_some() || status.get_untracked().is_some() {
            return;
        }
        set_status.set(Some("Joining..."));

        let group_data = CreateGroup {
            name: name.get_untracked().trim().to_owned().into(),
            password: password.get_untracked().into(),
        };
        let toaster = toaster.clone();
        spawn_local(async move {
            let result = join_group(group_data).await.inspect_err(|_| set_status.set(None));
            let group = try_exec!(result, "Failed to join the group", toaster);
            reload_groups(groups, toaster.clone()).await;

            set_status.set(Some("Synchronizing..."));
            let result = sync_group(group.id).await;
            // The form is closed even if the synchronization fails: the device is already in the group.
            on_close.run(());
            try_exec!(result, "Failed to synchronize the group", toaster);
            toast_sync_successful(&toaster);
        });
    };

    view! {
        <div class="app-info-group-form">
            <h3>"Join group"</h3>
            <span class="app-info-section-description">
                "Type the name and password of the group created on another device. "
                "The group data is downloaded from the sync server."
            </span>
            <div class="app-info-form-row">
            <label class="app-info-form-field">
                <span>"Name"</span>
                <input
                    type="text"
                    class="input"
                    prop:value=name
                    on:input=move |ev| set_name.set(event_target_value(&ev))
                />
            </label>
            <label class="app-info-form-field">
                <span>"Password"</span>
                <input
                    type="password"
                    class="input"
                    prop:value=password
                    on:input=move |ev| set_password.set(event_target_value(&ev))
                />
            </label>
            </div>
            {move || validation_error().map(|error| view! { <span class="app-info-section-description">{error}</span> })}
            <div class="app-info-group-actions">
                <button class="button_cancel" on:click=move |_| on_close.run(())>"Cancel"</button>
                <button
                    class="button_ok"
                    on:click=join
                    disabled=move || status.get().is_some() || validation_error().is_some()
                >
                    {move || status.get().unwrap_or("Join")}
                </button>
            </div>
        </div>
    }
}

/// Reloads groups in this window and notifies other app windows.
async fn reload_groups(groups: RwSignal<Vec<Group>>, toaster: leptoaster::ToasterContext) {
    groups.set(try_exec!(list_groups().await, "Failed to load groups", toaster));
    try_exec!(
        emit_groups_updated().await,
        "Failed to notify about group changes",
        toaster
    );
}
