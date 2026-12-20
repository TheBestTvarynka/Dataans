use common::note::{File, FileStatus};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::backend::file::{open, purge_file, reveal, save_file_as};
use crate::common::icons::{
    CancelIcon, DownloadIcon, FileBrokenIcon, FileDownloadIcon, FileIcon, FileUploadIcon, FolderIcon, IconColor,
    PurgeIcon,
};
use crate::common::{MenuIcon, MenuItem, MoreMenu, PhraseConfirm};

/// A file with its actions: reveal, open, save as, purge, and delete.
///
/// The component purges the file itself and calls `on_purged` after that.
/// File deletion depends on where the file is used, so the parent component handles it.
#[component]
pub fn File(
    file: File,
    #[prop(into)] delete_file: Callback<(File,), ()>,
    #[prop(into)] on_purged: Callback<(File,), ()>,
) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let (show_purge_modal, set_show_purge_modal) = signal(false);

    let file_path = file.path.clone();
    let open_file = move |_| {
        let file = file_path.clone();
        spawn_local(async move {
            open(&file).await;
        });
    };

    let file_path = file.path.clone();
    let reveal_file = move |_| {
        let file = file_path.clone();
        spawn_local(async move {
            reveal(&file).await;
        });
    };

    let icon = match file.status {
        FileStatus::ExistAndUploaded => view! { <FileIcon color=IconColor::Dark class="files-file-icon" /> }.into_any(),
        FileStatus::ExistAndNotUploaded => {
            view! { <FileUploadIcon color=IconColor::Dark class="files-file-icon" /> }.into_any()
        }
        FileStatus::NotExistAndUploaded => {
            view! { <FileDownloadIcon color=IconColor::Dark class="files-file-icon" /> }.into_any()
        }
        FileStatus::NotExistAndNotUploaded => {
            view! { <FileBrokenIcon color=IconColor::Dark class="files-file-icon" /> }.into_any()
        }
    };

    let purge = {
        let file = file.clone();
        move || {
            set_show_purge_modal.set(false);
            let file = file.clone();
            let toaster = toaster.clone();
            spawn_local(async move {
                try_exec!(purge_file(file.id).await, "Failed to purge the file", toaster);
                on_purged.run((file,));
            });
        }
    };

    let actions = {
        let save_as_file = file.clone();
        let delete_file_data = file.clone();
        vec![
            MenuItem {
                icon: ViewFn::from(|| view! { <DownloadIcon /> }),
                label: "Save as...",
                on_select: Callback::new(move |_| {
                    let file = save_as_file.clone();
                    spawn_local(async move {
                        let _ = save_file_as(file).await;
                    });
                }),
            },
            MenuItem {
                icon: ViewFn::from(|| view! { <PurgeIcon /> }),
                label: "Purge",
                on_select: Callback::new(move |_| set_show_purge_modal.set(true)),
            },
            MenuItem {
                icon: ViewFn::from(|| view! { <CancelIcon /> }),
                label: "Delete",
                on_select: Callback::new(move |_| delete_file.run((delete_file_data.clone(),))),
            },
        ]
    };

    let purge_message = format!("Purge '{}' file?", file.name);

    view! {
        <div class="files-file">
            <button title="Open file location" class="files-file-cancel" on:click=reveal_file>
                <FolderIcon color=IconColor::Dark />
            </button>
            {icon}
            <span title="click to open the file" on:click=open_file>{file.name.clone()}</span>
            <MoreMenu items=actions icon=MenuIcon::LightOnHover />
            <Show when=move || show_purge_modal.get()>
                <PhraseConfirm
                    message=purge_message.clone()
                    on_confirm=purge.clone()
                    on_cancel=move || set_show_purge_modal.set(false)
                />
            </Show>
        </div>
    }
}

#[component]
pub fn Files(
    files: Vec<File>,
    #[prop(into)] delete_file: Callback<(File,), ()>,
    #[prop(into)] on_purged: Callback<(File,), ()>,
) -> impl IntoView {
    view! {
        <div class="files-container">
            {files
                .into_iter()
                .map(|file| view! { <File file delete_file on_purged /> })
                .collect_view()
            }
        </div>
    }
}
