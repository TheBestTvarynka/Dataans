use common::note::File;
use common::space::Id as SpaceId;
use leptos::callback::{Callable, Callback};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos::{IntoView, component, view};

use crate::backend::file::{delete_file, pick_files};
use crate::common::icons::AttachmentIcon;

/// File attachment button.
///
/// The application backend asks the user to select files and copies them to the space.
/// Then the files are passed to `on_upload`.
/// The button is disabled until all files are copied.
#[component]
pub fn Attachment(space_id: SpaceId, #[prop(into)] on_upload: Callback<(Vec<File>,), ()>) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let (is_uploading, set_is_uploading) = signal(false);

    let attach_files = move |_| {
        let toaster = toaster.clone();
        set_is_uploading.set(true);

        spawn_local(async move {
            let files = pick_files(space_id).await;
            // The component may be already unmounted: the UI is not blocked while files are being copied.
            let _ = set_is_uploading.try_set(false);

            let files = try_exec!(files, "Failed to upload files", toaster);
            if files.is_empty() {
                return;
            }

            if on_upload.try_run((files.clone(),)).is_none() {
                // Nobody can attach the copied files, so they should not take disk space or be synchronized.
                for file in files {
                    try_exec!(delete_file(file.id).await, "File removing failed", toaster);
                }

                try_exec!(Err("the note is not open anymore"), "Failed to attach files", toaster);
            }
        });
    };

    view! {
        <button
            class="tool"
            title=move || if is_uploading.get() { "Attaching files..." } else { "Attach files" }
            disabled=is_uploading
            on:click=attach_files
        >
            <AttachmentIcon />
        </button>
    }
}
