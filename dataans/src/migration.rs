use std::collections::HashSet;

use common::Config;
use common::group::{Group, Id as GroupId};
use common::migration::{
    LegacySpace, MigrationProgress, MigrationReport, MigrationStage, MigrationStatus, SpaceMigrationAction,
};
use common::profile::UserContext;
use common::space::Id as SpaceId;
use leptoaster::ToasterContext;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::app_info::CreateGroupForm;
use crate::backend::convert_file_src;
use crate::backend::groups::{emit_groups_updated, on_groups_updated};
use crate::backend::migration::{
    migrate_legacy_data, migration_status, on_file_uploaded, on_migration_progress, set_legacy_space_actions,
};
use crate::backend::sync::trigger_full_sync;
use crate::common::{Confirm, GroupSelect, PhraseConfirm, SpaceName, group_name_style};

/// The current state of the migration window.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stage {
    Loading,
    /// The user chooses what to do with legacy spaces.
    Choosing(MigrationStatus),
    Migrating,
    /// Local data is migrated. The app uploads it to the sync server.
    Syncing(MigrationReport),
    Finished {
        report: MigrationReport,
        sync: SyncResult,
    },
    NothingToMigrate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SyncResult {
    Successful,
    /// The user is not signed in to the sync server.
    Skipped,
    Failed(String),
}

/// The selected spaces and actions on them.
///
/// The group creation notifies all windows, and this window reloads the list of spaces.
/// So, this state belongs to the window: it must outlive the list and the group creation form.
#[derive(Clone, Copy)]
struct SpaceSelection {
    selected: RwSignal<HashSet<SpaceId>>,
    show_create_form: RwSignal<bool>,
    set_action: Callback<(Vec<SpaceId>, Option<SpaceMigrationAction>)>,
    on_group_created: Callback<(Option<Group>,), ()>,
}

impl SpaceSelection {
    fn new(toaster: ToasterContext, reload: Callback<()>) -> Self {
        let selected = RwSignal::new(HashSet::new());
        let show_create_form = RwSignal::new(false);

        let set_action = Callback::new(
            move |(space_ids, action): (Vec<SpaceId>, Option<SpaceMigrationAction>)| {
                let toaster = toaster.clone();
                spawn_local(async move {
                    try_exec!(
                        set_legacy_space_actions(space_ids, action).await,
                        "Failed to save the choice",
                        toaster
                    );
                    selected.set(HashSet::new());
                    reload.run(());
                });
            },
        );
        let on_group_created = Callback::new(move |(group,): (Option<Group>,)| {
            show_create_form.set(false);
            if let Some(group) = group {
                let space_ids = selected.get_untracked().into_iter().collect();
                set_action.run((space_ids, Some(SpaceMigrationAction::Move(group.id))));
            }
        });

        Self {
            selected,
            show_create_form,
            set_action,
            on_group_created,
        }
    }
}

/// Legacy data migration window.
///
/// The app opens it on start if there is data created before sync device groups were introduced.
/// Closing the window does not stop the running migration.
#[component]
pub fn Migration() -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let user_context = expect_context::<RwSignal<Option<UserContext>>>();

    let stage = RwSignal::new(Stage::Loading);
    let progress = RwSignal::new(Option::<MigrationProgress>::None);
    let uploaded_files = RwSignal::new(0_usize);

    let reload = {
        let toaster = toaster.clone();
        Callback::new(move |_: ()| {
            let toaster = toaster.clone();
            spawn_local(async move {
                let status = try_exec!(migration_status().await, "Failed to load legacy data", toaster);
                stage.set(status.map_or(Stage::NothingToMigrate, Stage::Choosing));
            });
        })
    };
    reload.run(());

    let t = toaster.clone();
    spawn_local(async move {
        try_exec!(
            // The choice is lost when the user leaves the chosen group.
            on_groups_updated(move || {
                if stage.with_untracked(|stage| matches!(stage, Stage::Choosing(_))) {
                    reload.run(());
                }
            })
            .await,
            "Failed to listen on group events",
            t
        );
    });
    let t = toaster.clone();
    spawn_local(async move {
        try_exec!(
            on_migration_progress(move |new_progress| progress.set(Some(new_progress))).await,
            "Failed to listen on migration events",
            t
        );
    });
    let t = toaster.clone();
    spawn_local(async move {
        try_exec!(
            on_file_uploaded(move || uploaded_files.update(|files| *files += 1)).await,
            "Failed to listen on data events",
            t
        );
    });

    let selection = SpaceSelection::new(toaster.clone(), reload);
    let migrate = Callback::new(move |_: ()| {
        let toaster = toaster.clone();
        progress.set(None);
        stage.set(Stage::Migrating);

        spawn_local(async move {
            let result = migrate_legacy_data().await.inspect_err(|_| reload.run(()));
            let report = try_exec!(
                result,
                "The migration is interrupted. Start it again to continue",
                toaster
            );
            // The main window reloads groups and spaces.
            if let Err(error) = emit_groups_updated().await {
                warn!(?error, "Failed to notify about migrated data");
            }

            let sync = if user_context.with_untracked(Option::is_some) {
                uploaded_files.set(0);
                stage.set(Stage::Syncing(report));

                match trigger_full_sync().await {
                    Ok(()) => SyncResult::Successful,
                    Err(error) => SyncResult::Failed(error.to_string()),
                }
            } else {
                SyncResult::Skipped
            };
            stage.set(Stage::Finished { report, sync });
        });
    });

    view! {
        <div class="app-info">
            <div class="app-info-content">
                <div class="app-info-section">
                    <h2>"Data migration"</h2>
                    {move || match stage.get() {
                        Stage::Loading => view! { <span>"Loading..."</span> }.into_any(),
                        Stage::NothingToMigrate => view! {
                            <span>"All your data is already in groups. You can close this window."</span>
                        }.into_any(),
                        Stage::Choosing(status) => view! { <ChooseActions status selection migrate /> }.into_any(),
                        Stage::Migrating => view! { <LocalProgress progress /> }.into_any(),
                        Stage::Syncing(report) => view! { <SyncProgress report uploaded_files /> }.into_any(),
                        Stage::Finished { report, sync } => view! { <Finished report sync /> }.into_any(),
                    }}
                </div>
            </div>
        </div>
    }
}

/// The user chooses an action for every legacy space and starts the migration.
#[component]
fn ChooseActions(status: MigrationStatus, selection: SpaceSelection, migrate: Callback<()>) -> impl IntoView {
    let groups = expect_context::<RwSignal<Vec<Group>>>();

    let MigrationStatus {
        spaces,
        unused_files,
        is_started,
    } = status;
    let (assigned, pending): (Vec<_>, Vec<_>) = spaces.into_iter().partition(|space| space.action.is_some());
    let spaces_left = pending.len();
    let deleted_spaces = assigned
        .iter()
        .filter(|space| space.action == Some(SpaceMigrationAction::Delete))
        .count();

    let SpaceSelection {
        selected,
        show_create_form,
        set_action,
        on_group_created,
    } = selection;
    let apply = move |action| set_action.run((selected.get_untracked().into_iter().collect(), Some(action)));

    let (target_group, set_target_group) = signal(Option::<GroupId>::None);
    let (show_confirm, set_show_confirm) = signal(false);

    let nothing_selected = move || selected.with(HashSet::is_empty);
    let all_spaces = pending.iter().map(|space| space.id).collect::<HashSet<_>>();
    let is_all_selected = {
        let all_spaces = all_spaces.clone();
        move || selected.with(|selected| *selected == all_spaces)
    };
    let select_all = move |ev| {
        selected.set(if event_target_checked(&ev) {
            all_spaces.clone()
        } else {
            HashSet::new()
        });
    };

    let confirm_message = confirm_message(deleted_spaces, unused_files);

    view! {
        <span>
            "Now every space belongs to a sync device group. "
            "Choose what to do with your existing spaces: move them into groups or delete them permanently."
        </span>
        <span class="app-info-warning">
            "The migration can take a long time. Migrate your data on one device only. "
            "On other devices, delete all old spaces permanently, then join your groups and synchronize them."
        </span>
        {is_started.then(|| view! {
            <span class="app-info-warning">
                "The previous migration was interrupted, so the choice cannot be changed. Start it again to continue."
            </span>
        })}

        {(!pending.is_empty()).then(|| view! {
            <div class="migration-block">
                <h3>{format!("Spaces without an action: {spaces_left}")}</h3>
                <label class="migration-select-all">
                    <input type="checkbox" prop:checked=is_all_selected on:change=select_all />
                    "Select all"
                </label>
                <div class="migration-spaces">
                    {pending
                        .into_iter()
                        .map(|space| {
                            let id = space.id;
                            let toggle = move |_| selected.update(|selected| {
                                if !selected.remove(&id) {
                                    selected.insert(id);
                                }
                            });
                            view! {
                                <label class="migration-space migration-space-selectable">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || selected.with(|selected| selected.contains(&id))
                                        on:change=toggle
                                    />
                                    <SpaceInfo space />
                                </label>
                            }
                        })
                        .collect_view()}
                </div>
                <div class="migration-actions">
                    <Show when=move || groups.with(|groups| !groups.is_empty())>
                        {move || view! {
                            <GroupSelect
                                groups=groups.get()
                                selected=target_group
                                on_select=move |id| set_target_group.set(Some(id))
                            />
                        }}
                        <button
                            class="button_ok"
                            disabled=move || nothing_selected() || target_group.get().is_none()
                            on:click=move |_| if let Some(id) = target_group.get_untracked() {
                                apply(SpaceMigrationAction::Move(id));
                            }
                        >
                            "Move to the group"
                        </button>
                    </Show>
                    <button
                        class="button_ok"
                        disabled=move || nothing_selected() || show_create_form.get()
                        on:click=move |_| show_create_form.set(true)
                    >
                        "Move to a new group"
                    </button>
                    <button
                        class="button_danger"
                        disabled=nothing_selected
                        on:click=move |_| apply(SpaceMigrationAction::Delete)
                    >
                        "Delete permanently"
                    </button>
                </div>
                <Show when=move || show_create_form.get()>
                    <CreateGroupForm on_close=on_group_created />
                </Show>
            </div>
        })}

        {(!assigned.is_empty()).then(|| view! {
            <div class="migration-block">
                <h3>"Chosen actions"</h3>
                <div class="migration-spaces">
                    {assigned
                        .into_iter()
                        .map(|space| {
                            let id = space.id;
                            let action = space.action;
                            view! {
                                <div class="migration-space">
                                    <SpaceInfo space />
                                    {action.map(|action| view! { <ActionBadge action /> })}
                                    <button
                                        class="button_cancel"
                                        disabled=is_started
                                        on:click=move |_| set_action.run((vec![id], None))
                                    >
                                        "Change"
                                    </button>
                                </div>
                            }
                        })
                        .collect_view()}
                </div>
            </div>
        })}

        <div class="migration-actions">
            <button class="button_ok" disabled={spaces_left != 0} on:click=move |_| set_show_confirm.set(true)>
                {if is_started { "Continue migration" } else { "Start migration" }}
            </button>
            <span class="app-info-section-description">
                {if spaces_left != 0 {
                    "Choose an action for every space to start.".to_owned()
                } else if unused_files != 0 {
                    format!("Files that are not used in any space: {unused_files}. They will be deleted.")
                } else {
                    String::new()
                }}
            </span>
        </div>
        <Show when=move || show_confirm.get()>
            {
                let message = confirm_message.clone();
                let on_confirm = move || {
                    set_show_confirm.set(false);
                    migrate.run(());
                };
                let on_cancel = move || set_show_confirm.set(false);

                if deleted_spaces == 0 {
                    view! { <Confirm message on_confirm on_cancel /> }.into_any()
                } else {
                    view! { <PhraseConfirm message on_confirm on_cancel /> }.into_any()
                }
            }
        </Show>
    }
}

#[component]
fn SpaceInfo(space: LegacySpace) -> impl IntoView {
    let global_config = expect_context::<RwSignal<Config>>();

    let LegacySpace {
        id: _,
        name,
        avatar,
        is_deleted,
        notes,
        files,
        action: _,
    } = space;
    // The config is loaded asynchronously: the avatar path is recomputed once the base path is known.
    let avatar_src = move || global_config.with(|config| convert_file_src(avatar.path(), &config.app.base_path));

    view! {
        <div class="migration-space-info" class:migration-space-deleted=is_deleted>
            <img class="app-info-group-space-avatar" alt="space avatar image" src=avatar_src />
            <span class="migration-space-name"><SpaceName name=name.to_string() /></span>
            {is_deleted.then(|| view! {
                <span class="migration-badge" title="You deleted this space, but its history is kept.">"deleted"</span>
            })}
            <span class="app-info-section-description">{format!("{}, {}", amount(notes, "note"), amount(files, "file"))}</span>
        </div>
    }
}

#[component]
fn ActionBadge(action: SpaceMigrationAction) -> impl IntoView {
    let groups = expect_context::<RwSignal<Vec<Group>>>();

    match action {
        SpaceMigrationAction::Move(id) => view! {
            {move || {
                let groups = groups.get();
                let style = groups
                    .iter()
                    .find(|group| group.id == id)
                    .map(|group| group_name_style(&group.color));

                view! { <span class="app-info-group-name-badge" style=style>{group_name(&groups, id)}</span> }
            }}
        }
        .into_any(),
        SpaceMigrationAction::Delete => view! { <span class="app-info-warning">"Delete permanently"</span> }.into_any(),
    }
}

/// Returns the migration confirmation message. It mentions only the data that will be deleted.
fn confirm_message(deleted_spaces: usize, unused_files: usize) -> String {
    let deleted_data = [(deleted_spaces, "space"), (unused_files, "unused file")]
        .into_iter()
        .filter(|(count, _)| *count != 0)
        .map(|(count, name)| amount(count, name))
        .collect::<Vec<_>>();

    if deleted_data.is_empty() {
        "Start the migration?".to_owned()
    } else {
        format!(
            "Start the migration? {} will be deleted permanently from this device and the sync server.",
            deleted_data.join(" and ")
        )
    }
}

/// Formats the amount of items: `1 file`, `2 files`.
fn amount(count: usize, name: &str) -> String {
    let suffix = if count == 1 { "" } else { "s" };

    format!("{count} {name}{suffix}")
}

fn group_name(groups: &[Group], id: GroupId) -> String {
    groups
        .iter()
        .find(|group| group.id == id)
        .map(|group| group.name.to_string())
        .unwrap_or_default()
}

#[component]
fn LocalProgress(progress: RwSignal<Option<MigrationProgress>>) -> impl IntoView {
    view! {
        <span>"Migrating your data. Do not turn off the app."</span>
        {move || match progress.get() {
            None => view! { <span>"Preparing..."</span><progress class="migration-progress" /> }.into_any(),
            Some(MigrationProgress { stage, done, total }) => {
                let stage = match stage {
                    MigrationStage::Files => "Step 1 of 2: moving files",
                    MigrationStage::Operations => "Step 2 of 2: converting the history",
                };

                view! {
                    <span>{format!("{stage} ({done}/{total})")}</span>
                    <progress class="migration-progress" max=total.to_string() value=done.to_string() />
                }.into_any()
            }
        }}
    }
}

#[component]
fn SyncProgress(report: MigrationReport, uploaded_files: RwSignal<usize>) -> impl IntoView {
    let total = report.files;
    // Other group files can be synchronized at the same time.
    let done = move || uploaded_files.get().min(total);

    view! {
        <span>"Your data is migrated on this device. Uploading it to the sync server."</span>
        <span>{move || format!("Uploaded files: {}/{total}", done())}</span>
        <progress class="migration-progress" max=total.max(1).to_string() value=move || done().to_string() />
    }
}

#[component]
fn Finished(report: MigrationReport, sync: SyncResult) -> impl IntoView {
    let missing_files = report.missing_files;

    view! {
        <span>"The migration is finished."</span>
        {match sync {
            SyncResult::Successful => view! {
                <span>"Your data is uploaded to the sync server. You can close this window."</span>
            }.into_any(),
            SyncResult::Skipped => view! {
                <span>
                    "You are not signed in, so your data is only on this device. "
                    "Sign in and synchronize it to upload your data to the sync server."
                </span>
            }.into_any(),
            SyncResult::Failed(error) => view! {
                <span class="app-info-warning">{format!("Failed to upload your data: {error}.")}</span>
                <span>"Your data is safe on this device. Synchronize it again from the main window."</span>
            }.into_any(),
        }}
        {(missing_files != 0).then(|| view! {
            <span class="app-info-warning">
                {format!(
                    "{missing_files} files did not exist on this device. The synchronization downloads them if \
                    the sync server has them."
                )}
            </span>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::confirm_message;

    #[test]
    fn confirm_message_mentions_only_deleted_data() {
        for (deleted_spaces, unused_files, expected) in [
            (0, 0, "Start the migration?"),
            (
                1,
                0,
                "Start the migration? 1 space will be deleted permanently from this device and the sync server.",
            ),
            (
                0,
                2,
                "Start the migration? 2 unused files will be deleted permanently from this device and the sync server.",
            ),
            (
                2,
                1,
                "Start the migration? 2 spaces and 1 unused file will be deleted permanently from this device and \
                the sync server.",
            ),
        ] {
            assert_eq!(confirm_message(deleted_spaces, unused_files), expected);
        }
    }
}
