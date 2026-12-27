pub(crate) mod event;

use common::APP_PLUGIN_NAME;
use common::error::{CommandResult, CommandResultEmpty};
use common::event::{DATA_EVENT, DataEvent, USER_CONTEXT_EVENT, UserContextEvent};
use common::group::{Group, Id as GroupId};
use common::profile::{Sync, UserContext};
use futures::StreamExt;
use leptoaster::ToasterContext;
use leptos::prelude::*;
use serde::Serialize;

use crate::GlobalState;
use crate::app::DeletedNotesChanged;
use crate::backend::{EmptyArgs, invoke_command};

pub async fn on_user_context(set_user_context: impl Fn(Option<UserContext>)) -> CommandResultEmpty {
    let mut events = event::listen::<UserContextEvent>(USER_CONTEXT_EVENT).await?;

    while let Some(event) = events.next().await {
        info!(?event, "Event received:");

        match event.payload {
            UserContextEvent::SignedIn(user_context) => {
                set_user_context(Some(user_context));
            }
            UserContextEvent::ContextUpdated(user_context) => {
                set_user_context(Some(user_context));
            }
            UserContextEvent::SignedOut => {
                set_user_context(None);
            }
        }
    }

    Ok(())
}

/// Shows the successful synchronization toast.
///
/// Synchronization errors are shown by the caller.
pub fn toast_sync_successful(toaster: &ToasterContext) {
    toaster.toast(
        leptoaster::ToastBuilder::new("Synchronization successful.")
            .with_level(leptoaster::ToastLevel::Success)
            .with_position(leptoaster::ToastPosition::BottomRight)
            .with_expiry(Some(3000)),
    );
}

pub async fn on_data(
    data: RwSignal<GlobalState>,
    groups: RwSignal<Vec<Group>>,
    deleted_notes_changed: DeletedNotesChanged,
) -> CommandResultEmpty {
    let mut events = event::listen::<DataEvent>(DATA_EVENT).await?;

    while let Some(event) = events.next().await {
        info!(?event, "Event received:");

        match event.payload {
            DataEvent::GroupUpdated(group) => {
                groups.update(|groups| {
                    if let Some(local_group) = groups.iter_mut().find(|local_group| local_group.id == group.id) {
                        *local_group = group;
                    } else {
                        warn!(group_id = ?group.id, "Received group update event for group that does not exist");
                    }
                });
            }
            DataEvent::FileStatusUpdated(file_id, file_status) => {
                data.update(|state| {
                    state.notes.iter_mut().for_each(|note| {
                        if let Some(file) = note.files.iter_mut().find(|f| f.id == file_id) {
                            file.status = file_status;
                        }
                    });
                });
            }
            DataEvent::FileAdded(file) => {
                debug!(?file, "File added.");
                // Nothing to do here.
            }
            DataEvent::SpaceAdded(space) => {
                data.update(|state| {
                    state.add_space(space);
                });
            }
            DataEvent::SpaceUpdated(space) => {
                data.update(|state| {
                    let space_id = space.id;
                    if !state.update_space(space) {
                        warn!(?space_id, "Received space update event for space that does not exist");
                    }
                });
            }
            DataEvent::SpaceDeleted(space_id) => {
                data.update(|state| {
                    state.remove_space(space_id);
                });
            }
            DataEvent::NoteAdded(note) => {
                data.update(|state| {
                    // Spaces must be reordered even if the note belongs to a space that is not selected.
                    state.note_added(note.space_id, &note.created_at);

                    if state
                        .selected_space
                        .as_ref()
                        .map(|selected_space| selected_space.id == note.space_id)
                        .unwrap_or(false)
                    {
                        state.notes.push(note);
                        state.notes.sort_by(|a, b| a.created_at.cmp(&b.created_at));
                    } else {
                        trace!(?note, "Received update note event for a space that is not selected.");
                    }
                });
            }
            DataEvent::NoteUpdated(note) => {
                data.update(|state| {
                    if let Some(local_note) = state.notes.iter_mut().find(|n| n.id == note.id) {
                        *local_note = note;
                    }
                });
            }
            DataEvent::NoteDeleted {
                space_id,
                note_id,
                newest_note,
            } => {
                data.update(|state| {
                    state.notes.retain(|n| n.id != note_id);
                    state.set_space_newest_note(space_id, newest_note);
                });
                deleted_notes_changed.0.notify();
            }
        }
    }

    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncConfigArgs<'a> {
    pub sync_config: &'a Sync,
}

#[allow(dead_code)]
pub async fn set_sync_options(sync_config: &Sync) -> CommandResult<UserContext> {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|set_sync_options"),
        &SyncConfigArgs { sync_config },
    )
    .await
}

/// Synchronizes all sync device groups.
///
/// Finishes when the synchronization finishes.
pub async fn trigger_full_sync() -> CommandResultEmpty {
    invoke_command(&format!("plugin:{APP_PLUGIN_NAME}|full_sync"), &EmptyArgs {}).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GroupIdArgs {
    group_id: GroupId,
}

/// Synchronizes the sync device group.
///
/// Finishes when the synchronization finishes.
pub async fn sync_group(group_id: GroupId) -> CommandResultEmpty {
    invoke_command(
        &format!("plugin:{APP_PLUGIN_NAME}|sync_group"),
        &GroupIdArgs { group_id },
    )
    .await
}
