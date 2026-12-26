use common::Config;
use common::note::{File as FileData, Id as NoteId, NoteOperation, NoteOperationKind, NoteVersion};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::backend::notes::note_history;
use crate::common::icons::{AttachmentIcon, CancelIcon, CreateNoteIcon, DeleteIcon, EditIcon, PurgeIcon};
use crate::common::{File, SaveFileAsButton};
use crate::notes::md_node::render_md_node;
use crate::notes::{CopyNoteButton, format_date, parse_note_text};

/// Note history window.
///
/// Lists all note operations from the oldest to the newest.
#[component]
pub fn NoteHistory() -> impl IntoView {
    // The window is opened by the backend, so the note id is always valid.
    let note_id = use_params_map()
        .with_untracked(|params| params.get("id"))
        .and_then(|id| Uuid::parse_str(&id).ok())
        .map(NoteId::from);

    match note_id {
        Some(note_id) => view! { <Operations note_id /> }.into_any(),
        None => view! { <div class="note-history">"Invalid note id"</div> }.into_any(),
    }
}

#[component]
fn Operations(note_id: NoteId) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let operations = RwSignal::new(Vec::<NoteOperation>::new());

    let load = move || {
        let toaster = toaster.clone();
        spawn_local(async move {
            let history = try_exec!(note_history(note_id).await, "Failed to load the note history", toaster);
            // The same history is not rendered again, so the scroll position and the text selection are kept.
            if operations.with_untracked(|operations| *operations != history) {
                operations.set(history);
            }
        });
    };

    load();
    // The note can be changed while the window is open.
    let on_focus = window_event_listener(leptos::ev::focus, move |_| load());
    on_cleanup(move || on_focus.remove());

    view! {
        <div class="note-history">
            {move || operations
                .get()
                .into_iter()
                .map(|operation| view! { <Operation operation /> })
                .collect_view()
            }
        </div>
    }
}

/// Note operation: the line with the operation info and the operation data.
#[component]
fn Operation(operation: NoteOperation) -> impl IntoView {
    let NoteOperation { created_at, kind } = operation;

    let (icon, name, body) = match kind {
        NoteOperationKind::Create(note) => (
            view! { <CreateNoteIcon /> }.into_any(),
            "Note created",
            view! { <Version note /> }.into_any(),
        ),
        NoteOperationKind::Update(note) => (
            view! { <EditIcon /> }.into_any(),
            "Note edited",
            view! { <Version note /> }.into_any(),
        ),
        NoteOperationKind::Delete => (view! { <DeleteIcon /> }.into_any(), "Note deleted", ().into_any()),
        NoteOperationKind::AddFile(file) => (
            view! { <AttachmentIcon /> }.into_any(),
            "File added",
            view! { <HistoryFile file /> }.into_any(),
        ),
        NoteOperationKind::RemoveFile(file) => (
            view! { <CancelIcon /> }.into_any(),
            "File removed",
            view! { <HistoryFile file /> }.into_any(),
        ),
        NoteOperationKind::Purge => (view! { <PurgeIcon /> }.into_any(), "Note purged", ().into_any()),
        NoteOperationKind::Purged => (view! { <PurgeIcon /> }.into_any(), "Erased by purging", ().into_any()),
    };

    view! {
        <div class="note-history-operation">
            <div class="note-history-operation-info">
                {icon}
                <span>{name}</span>
                <span class="note-history-operation-time">{format_date(created_at.as_ref())}</span>
            </div>
            {body}
        </div>
    }
}

/// The note text and files as they were right after the operation.
#[component]
fn Version(note: NoteVersion) -> impl IntoView {
    let config = expect_context::<RwSignal<Config>>();

    let NoteVersion { text, files } = note;
    let md = parse_note_text(text.as_ref());

    view! {
        <div class="note-history-version">
            <div class="note-container">
                <div class="vertical">
                    {move || config.with(|config| render_md_node(&md, &config.app.base_path))}
                </div>
                <div class="files-container">
                    {files.into_iter().map(|file| view! { <HistoryFile file /> }).collect_view()}
                </div>
            </div>
            <CopyNoteButton text=text.to_string() />
        </div>
    }
}

/// File that can be revealed, opened, and saved, but not changed.
#[component]
fn HistoryFile(file: FileData) -> impl IntoView {
    view! {
        <File file=file.clone()>
            <SaveFileAsButton file />
        </File>
    }
}
