use common::Config;
use common::note::{File, Id as NoteId, Note as NoteData, OwnedNote, UpdateNote};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos::web_sys::KeyboardEvent;
use markdown::ParseOptions;
use markdown::mdast::{Node, Text};
use time::{Month, OffsetDateTime};

use crate::backend::notes::{add_note_file, purge_note, remove_note_file};
use crate::backend::window::show_note_history_window;
use crate::common::icons::{AcceptIcon, CancelIcon, CopyIcon, DeleteIcon, EditIcon, HistoryIcon, PurgeIcon};
use crate::common::{Attachment, Confirm, Files, MenuItem, MenuPlacement, MoreMenu, PhraseConfirm, TextArea};
use crate::notes::md_node::render_md_node;

#[component]
pub fn Note(
    note: NoteData<'static>,
    delete_note: SignalSetter<NoteId>,
    update_note: SignalSetter<OwnedNote>,
) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();

    let config = expect_context::<RwSignal<Config>>();

    let (show_modal, set_show_modal) = signal(false);
    let (show_purge_modal, set_show_purge_modal) = signal(false);
    let (edit_mode, set_edit_mode) = signal(false);
    let (updated_note_text, set_updated_note_text) = signal(note.text.to_string());
    // The note with images pasted in edit mode.
    //
    // Pasted images are attached to the note right away, but the app state is updated only when
    // the edit mode is finished. Otherwise, the note is re-rendered and the edit mode is lost.
    let (note_with_pasted_images, set_note_with_pasted_images) = signal(Option::<OwnedNote>::None);

    let md = parse_note_text(note.text.as_ref());

    let note_id = note.id;
    let remove_note_from_state = delete_note;
    let delete_note = move || {
        spawn_local(async move {
            crate::backend::notes::delete_note(note_id)
                .await
                .expect("note deletion should not fail");
            delete_note.set(note_id);
        });
    };

    let update_note_fn = move || {
        let text = updated_note_text.get();

        spawn_local(async move {
            let new_note = UpdateNote {
                id: note_id,
                text: text.into(),
            };
            let new_note = crate::backend::notes::update_note(new_note.clone())
                .await
                .expect("note updating should not fail");
            update_note.set(new_note);
        });
    };

    let cancel_editing = move || {
        set_edit_mode.set(false);
        if let Some(note) = note_with_pasted_images.get_untracked() {
            update_note.set(note);
        }
    };

    let attach_pasted_image = {
        let toaster = toaster.clone();
        move |image: File| {
            let toaster = toaster.clone();
            spawn_local(async move {
                let note = try_exec!(
                    add_note_file(note_id, image.id).await,
                    "Failed to attach the image to the note",
                    toaster
                );
                set_note_with_pasted_images.set(Some(note));
            });
        }
    };

    let attach_files = {
        let toaster = toaster.clone();
        move |files: Vec<File>| {
            let toaster = toaster.clone();
            spawn_local(async move {
                for file in files {
                    let note = try_exec!(
                        add_note_file(note_id, file.id).await,
                        "Failed to attach the file to the note",
                        toaster
                    );
                    update_note.set(note);
                }
            });
        }
    };

    let delete_file = {
        let toaster = toaster.clone();
        move |file: File| {
            let toaster = toaster.clone();
            spawn_local(async move {
                let note = try_exec!(
                    remove_note_file(note_id, file.id).await,
                    "Failed to remove the file from the note",
                    toaster
                );
                update_note.set(note);
            });
        }
    };

    let on_file_purged = {
        let note = note.clone();
        move |file: File| {
            let mut note = note.clone();
            note.files.retain(|note_file| note_file.id != file.id);
            update_note.set(note);
        }
    };

    let purge_note_fn = {
        let toaster = toaster.clone();
        move || {
            set_show_purge_modal.set(false);
            let toaster = toaster.clone();
            spawn_local(async move {
                try_exec!(purge_note(note_id).await, "Failed to purge the note", toaster);
                remove_note_from_state.set(note_id);
            });
        }
    };

    let show_history = move |()| {
        let toaster = toaster.clone();
        spawn_local(async move {
            try_exec!(
                show_note_history_window(note_id).await,
                "Failed to open the note history",
                toaster
            );
        });
    };

    let more_actions = vec![
        MenuItem {
            icon: ViewFn::from(|| view! { <HistoryIcon /> }),
            label: "History",
            on_select: Callback::new(show_history),
        },
        MenuItem {
            icon: ViewFn::from(|| view! { <DeleteIcon /> }),
            label: "Delete note",
            on_select: Callback::new(move |_| set_show_modal.set(true)),
        },
        MenuItem {
            icon: ViewFn::from(|| view! { <PurgeIcon /> }),
            label: "Purge note",
            on_select: Callback::new(move |_| set_show_purge_modal.set(true)),
        },
    ];

    let space_id = note.space_id;
    let note_files = note.files.clone();

    view! {
        <div
            class=move || if edit_mode.get() { "note-container note-container-edit-mode" } else { "note-container"}
            id=note.id.to_string()
            tabindex="-1"
        >
            <div class="note-meta">
                <div class="center-span">
                    {if note.created_at.as_ref() == note.updated_at.as_ref() { view! {
                        <span class="note-time">{format_date(note.created_at.as_ref())}</span>
                        <span />
                    }.into_any()} else { view! {
                        <span class="note-time" title=format!("Updated at: {}", format_date(note.updated_at.as_ref()))>
                            {format_date(note.created_at.as_ref())}
                        </span>
                    }.into_any()}}
                </div>
                <div class="note-tools">
                    <CopyNoteButton text=note.text.to_string() />
                    <button
                        class="tool"
                        title="Edit note"
                        on:click=move |_| set_edit_mode.set(true)
                    >
                        <EditIcon />
                    </button>
                    <Attachment space_id on_upload=attach_files />
                    <MoreMenu items=more_actions placement=MenuPlacement::Below />
                </div>
            </div>
            {move || {
                let config = config.get();
                if edit_mode.get() {
                    let key_down = move |key: KeyboardEvent| {
                        if key.key() == "Enter" && !key.shift_key() {
                            update_note_fn();
                        } else if key.key() == "Escape" {
                            cancel_editing();
                        }
                    };

                    view! {
                        <div class="vertical">
                            <TextArea
                                id=format!("edit_input_{}", note.id)
                                space_id
                                text=updated_note_text.into()
                                set_text=move |t| set_updated_note_text.set(t)
                                on_image=attach_pasted_image.clone()
                                key_down
                            />
                            <div class="horizontal">
                                <button
                                    class="tool"
                                    title="Discard changed"
                                    on:click=move |_| cancel_editing()
                                >
                                    <CancelIcon />
                                </button>
                                <button
                                    class="tool"
                                    title="Save changes"
                                    on:click=move |_| update_note_fn()
                                >
                                    <AcceptIcon />
                                </button>
                            </div>
                        </div>
                    }.into_any()
                } else {
                    view !{
                        <div class="vertical">
                            {render_md_node(&md, &config.app.base_path)}
                        </div>
                    }.into_any()
                }}
            }
            <Files files=note_files delete_file on_purged=on_file_purged />
            <Show when=move || show_modal.get()>
                <Confirm
                    message="Confirm note deletion.".to_owned()
                    on_confirm=move || delete_note()
                    on_cancel=move || set_show_modal.set(false)
                />
            </Show>
            <Show when=move || show_purge_modal.get()>
                <PhraseConfirm
                    message="Purge note? The note and its files will be erased permanently.".to_owned()
                    on_confirm=purge_note_fn.clone()
                    on_cancel=move || set_show_purge_modal.set(false)
                />
            </Show>
        </div>
    }
}

/// Parses the note Markdown text.
pub fn parse_note_text(text: &str) -> Node {
    markdown::to_mdast(text, &ParseOptions::gfm()).unwrap_or_else(|_| {
        Node::Text(Text {
            value: "Can not parse MD message".into(),
            position: None,
        })
    })
}

/// Button that copies the note text to the clipboard.
#[component]
pub fn CopyNoteButton(text: String) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();

    let copy = move |_| {
        let clipboard = window().navigator().clipboard();
        let _ = clipboard.write_text(&text);
        toaster.toast(
            leptoaster::ToastBuilder::new("Copied!")
                .with_level(leptoaster::ToastLevel::Success)
                .with_position(leptoaster::ToastPosition::BottomRight),
        );
    };

    view! {
        <button class="tool" title="Copy note" on:click=copy>
            <CopyIcon />
        </button>
    }
}

pub fn format_date(date: &OffsetDateTime) -> String {
    format!(
        "{:02}:{:02}:{:02} {:02}/{}/{:04}",
        date.hour(),
        date.minute(),
        date.second(),
        date.day(),
        short_month(date.month()),
        date.year()
    )
}

/// Returns the three-letter month name: `Jan`, `Feb`, and so on.
pub fn short_month(month: Month) -> &'static str {
    match month {
        Month::January => "Jan",
        Month::February => "Feb",
        Month::March => "Mar",
        Month::April => "Apr",
        Month::May => "May",
        Month::June => "Jun",
        Month::July => "Jul",
        Month::August => "Aug",
        Month::September => "Sep",
        Month::October => "Oct",
        Month::November => "Nov",
        Month::December => "Dec",
    }
}
