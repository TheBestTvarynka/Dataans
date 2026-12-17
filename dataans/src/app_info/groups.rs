use common::group::{CreateGroup, Group};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::backend::groups::{create_group, delete_group, emit_groups_updated, list_groups};
use crate::common::PhraseConfirm;
use crate::notes::short_month;

/// Sync device groups: group list, group creation, and group deletion.
#[component]
pub fn Groups() -> impl IntoView {
    let groups = expect_context::<RwSignal<Vec<Group>>>();
    let (show_create_form, set_show_create_form) = signal(false);

    view! {
        <div class="app-info-section">
            <h2>"Groups"</h2>
            <span class="app-info-section-description">
                "Every space belongs to a sync device group. Devices in the same group share the group spaces."
            </span>
            <div class="app-info-group-actions">
                <button class="button_ok" on:click=move |_| set_show_create_form.set(true) disabled=move || show_create_form.get()>
                    "Create group"
                </button>
                <button class="button_ok" disabled=true title="Joining a group needs the sync server. It will be available with synchronization.">
                    "Join group"
                </button>
            </div>
            <Show when=move || show_create_form.get()>
                <CreateGroupForm on_close=move || set_show_create_form.set(false) />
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

#[component]
fn GroupItem(group: Group) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let groups = expect_context::<RwSignal<Vec<Group>>>();
    let (show_delete_modal, set_show_delete_modal) = signal(false);

    let group_id = group.id;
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
    let delete_message = format!(
        "Delete '{}' group? All its spaces, notes, and files will be removed from this device.",
        group.name
    );

    view! {
        <div class="app-info-group">
            <div class="app-info-group-name">
                <b>{group.name.to_string()}</b>
                <span class="app-info-section-description">{format!("Created at {created_at}")}</span>
            </div>
            <div class="app-info-group-actions">
                // TODO(#235): leave the group using the backend command.
                <button class="button_cancel" disabled=true title="Not implemented yet">
                    "Leave"
                </button>
                <button class="button_danger" on:click=move |_| set_show_delete_modal.set(true)>
                    "Delete"
                </button>
            </div>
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

/// In-page group creation form.
#[component]
fn CreateGroupForm(#[prop(into)] on_close: Callback<(), ()>) -> impl IntoView {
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
            try_exec!(result, "Failed to create the group", toaster);
            reload_groups(groups, toaster).await;
            on_close.run(());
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
                <button class="button_cancel" on:click=move |_| on_close.run(())>"Cancel"</button>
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

/// Reloads groups in this window and notifies other app windows.
async fn reload_groups(groups: RwSignal<Vec<Group>>, toaster: leptoaster::ToasterContext) {
    groups.set(try_exec!(list_groups().await, "Failed to load groups", toaster));
    try_exec!(
        emit_groups_updated().await,
        "Failed to notify about group changes",
        toaster
    );
}
