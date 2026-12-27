use common::space::Id as SpaceId;
use leptos::prelude::*;

use crate::app::DeletedNotesChanged;
use crate::backend::notes::list_deleted_notes;
use crate::notes::DeletedNote;
use crate::space_stats::ok_or_toast;
use crate::space_stats::search::{SearchQuery, search_results};

/// Deleted space notes sorted from the newest to the oldest.
///
/// Notes are searched by their text.
#[component]
pub fn DeletedNotes(space_id: SpaceId, search_query: SearchQuery) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let deleted_notes_changed = expect_context::<DeletedNotesChanged>();

    let notes = LocalResource::new(move || {
        deleted_notes_changed.0.track();
        let toaster = toaster.clone();
        async move {
            ok_or_toast(
                list_deleted_notes(space_id).await,
                "Failed to load deleted notes",
                &toaster,
            )
        }
    });
    // Deletions in other spaces do not change the list, so it is not rendered again.
    let notes = Memo::new(move |_| notes.get().flatten());

    let on_purged = move |()| deleted_notes_changed.0.notify();

    move || {
        notes.get().map(|notes| {
            if notes.is_empty() {
                return view! { <span class="space-stats-empty">"No deleted notes"</span> }.into_any();
            }

            search_results(
                notes,
                search_query,
                |note| vec![note.text.to_string()],
                move |note| view! { <DeletedNote note on_purged /> },
            )
            .into_any()
        })
    }
}
