use common::Config;
use common::note::OwnedNote;
use leptos::prelude::*;
use leptos::task::spawn_local;

use super::note::{CopyNoteButton, format_date, parse_note_text};
use crate::backend::notes::purge_note;
use crate::backend::window::show_note_history_window;
use crate::common::icons::{HistoryIcon, PurgeIcon};
use crate::common::{PhraseConfirm, ReadOnlyFiles};
use crate::notes::md_node::render_md_node;

/// Deleted note.
///
/// It looks like a regular note, but it can not be changed: the user can only copy its text, see its history, or purge it.
#[component]
pub fn DeletedNote(note: OwnedNote, #[prop(into)] on_purged: Callback<()>) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let config = expect_context::<RwSignal<Config>>();
    let (show_purge_modal, set_show_purge_modal) = signal(false);

    let note_id = note.id;
    let show_history = {
        let toaster = toaster.clone();
        move |_| {
            let toaster = toaster.clone();
            spawn_local(async move {
                try_exec!(
                    show_note_history_window(note_id).await,
                    "Failed to open the note history",
                    toaster
                );
            });
        }
    };
    let purge = move || {
        set_show_purge_modal.set(false);
        let toaster = toaster.clone();
        spawn_local(async move {
            try_exec!(purge_note(note_id).await, "Failed to purge the note", toaster);
            on_purged.run(());
        });
    };

    let md = parse_note_text(note.text.as_ref());

    view! {
        <div class="note-container">
            <div class="note-meta">
                <div class="center-span">
                    // The deletion is the last update of the deleted note.
                    <span class="note-time" title=format!("Deleted at: {}", format_date(note.updated_at.as_ref()))>
                        {format_date(note.created_at.as_ref())}
                    </span>
                </div>
                <div class="note-tools">
                    <CopyNoteButton text=note.text.to_string() />
                    <button class="tool" title="History" on:click=show_history>
                        <HistoryIcon />
                    </button>
                    <button class="tool" title="Purge note" on:click=move |_| set_show_purge_modal.set(true)>
                        <PurgeIcon />
                    </button>
                </div>
            </div>
            <div class="vertical">
                {move || config.with(|config| render_md_node(&md, &config.app.base_path))}
            </div>
            <ReadOnlyFiles files=note.files />
            <Show when=move || show_purge_modal.get()>
                <PhraseConfirm
                    message="Purge note? The note and its files will be erased permanently.".to_owned()
                    on_confirm=purge.clone()
                    on_cancel=move || set_show_purge_modal.set(false)
                />
            </Show>
        </div>
    }
}
