use common::note::OwnedNote;
use common::space::Id as SpaceId;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::app::GlobalState;
use crate::backend::notes::list_deleted_notes;
use crate::notes::DeletedNote;

/// Deleted space notes sorted from the newest to the oldest.
#[component]
pub fn DeletedNotes(space_id: SpaceId) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let global_state = expect_context::<RwSignal<GlobalState>>();

    let version = Memo::new(move |_| global_state.with(|state| state.deleted_notes_version));

    let notes = RwSignal::new(Option::<Vec<OwnedNote>>::None);
    Effect::new(move |_| {
        let requested_version = version.get();
        let toaster = toaster.clone();
        spawn_local(async move {
            let deleted_notes = list_deleted_notes(space_id).await;
            // The tab may be already closed, or newer notes may be already requested.
            if version.try_get_untracked() == Some(requested_version) {
                notes.set(Some(try_exec!(deleted_notes, "Failed to load deleted notes", toaster)));
            }
        });
    });
    // Deletions in other spaces do not change the list, so it is not rendered again.
    let notes = Memo::new(move |_| notes.get());

    let on_purged = move |()| global_state.update(|state| state.deleted_notes_changed());

    move || {
        notes.get().map(|notes| {
            if notes.is_empty() {
                return view! { <span class="space-stats-empty">"No deleted notes"</span> }.into_any();
            }

            notes
                .into_iter()
                .map(|note| view! { <DeletedNote note on_purged /> })
                .collect_view()
                .into_any()
        })
    }
}
