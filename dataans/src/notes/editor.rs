use common::note::{CreateNote, DraftNote, File, Note};
use common::space::Id as SpaceId;
use gloo_storage::{LocalStorage, Storage};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;
use web_sys::KeyboardEvent;

use crate::backend::file::delete_file;
use crate::common::{Attachment, Files, TextArea};

#[component]
pub fn Editor(space_id: SpaceId, #[prop(into)] create_note: Callback<(Note<'static>,), ()>) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();

    let (draft_note, set_draft_note) =
        if let Ok(draft_note) = LocalStorage::get::<DraftNote>(space_id.inner().to_string()) {
            signal(draft_note)
        } else {
            signal(DraftNote::default())
        };

    let set_draft_note = move |draft_note| {
        if let Err(err) = LocalStorage::set(space_id.inner().to_string(), &draft_note) {
            error!("Cannot save note in local storage. err={err:?}, draft_note={draft_note:?}");
        }
        set_draft_note.set(draft_note);
    };

    let create_note = move || {
        let DraftNote { text: note_text, files } = draft_note.get();

        if note_text.as_ref().trim().is_empty() {
            return;
        }

        set_draft_note(DraftNote::default());

        spawn_local(async move {
            let new_note = CreateNote {
                id: Uuid::new_v4().into(),
                text: note_text.as_ref().trim().to_string().into(),
                space_id,
                files,
            };
            let new_note = crate::backend::notes::create_note(new_note.clone())
                .await
                .expect("Note creating should not fail.");
            create_note.run((new_note,));
        });
    };

    let key_down = move |key: KeyboardEvent| {
        if key.key() == "Enter" && !key.shift_key() {
            key.prevent_default();
            create_note();
        }
    };

    let remove_draft_file = move |file: File| {
        if let Some(DraftNote { text, mut files }) = draft_note.try_get_untracked() {
            files.retain(|draft_file| draft_file.id != file.id);
            set_draft_note(DraftNote { text, files });
        }
    };

    let add_draft_files = move |new_files: Vec<File>| {
        if let Some(DraftNote { text, mut files }) = draft_note.try_get_untracked() {
            files.extend(new_files);
            set_draft_note(DraftNote { text, files });
        }
    };

    let delete_file = Callback::<(File,), ()>::new(move |(file,)| {
        let toaster = toaster.clone();
        spawn_local(async move {
            try_exec!(delete_file(file.id).await, "File removing failed", toaster);
            remove_draft_file(file);
        });
    });

    let set_text = move |text: String| {
        if let Some(DraftNote { text: _, files }) = draft_note.try_get_untracked() {
            set_draft_note(DraftNote {
                text: text.into(),
                files,
            });
        }
    };

    view! {
        <div class="editor-container">
            <div class="horizontal">
                <TextArea
                    id="create_note".to_owned()
                    space_id
                    text=Signal::derive(move || draft_note.get().text.to_string())
                    set_text
                    on_image=move |image| add_draft_files(vec![image])
                    key_down
                />
                <div style="display: inline-flex; align-items: center; padding: 0.3em; align-self: flex-end;">
                    <Attachment
                        id="new-note-files".to_string()
                        space_id
                        on_upload=add_draft_files
                    />
                    <button on:click=move |_| create_note() title="Create note" class="tool">
                        <img alt="create note" src="/public/icons/create-note-light.svg" />
                    </button>
                </div>
            </div>
            <div class="editor-meta">
                {move || view!{ <Files files=draft_note.get().files delete_file on_purged=remove_draft_file /> }}
            </div>
        </div>
    }
}
