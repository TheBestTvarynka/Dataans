mod file_kind;

use common::note::{File, FileStatus};
use leptos::prelude::*;
use leptos::task::spawn_local;

pub use self::file_kind::*;
use crate::backend::file::{open, purge_file, reveal, save_file_as};
use crate::common::icons::{
    CancelIcon, DownloadIcon, FileBrokenIcon, FileDownloadIcon, FileUploadIcon, FolderIcon, IconColor, PurgeIcon,
};
use crate::common::{MenuIcon, MenuItem, MenuPlacement, MoreMenu, PhraseConfirm};

/// Opens the file in the default app.
pub fn open_file(file: &File) {
    let path = file.path.clone();
    spawn_local(async move {
        open(&path).await;
    });
}

/// Button that saves a copy of the file to the place selected by the user.
#[component]
pub fn SaveFileAsButton(file: File) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();

    let save = move |_| {
        let file = file.clone();
        let toaster = toaster.clone();
        spawn_local(async move {
            try_exec!(save_file_as(file).await, "Failed to save the file", toaster);
        });
    };

    view! {
        <button title="Save as..." class="menu-trigger" on:click=save>
            <DownloadIcon color=IconColor::Dark class="menu-trigger-icon" />
            <DownloadIcon class="menu-trigger-icon-hover" />
        </button>
    }
}

/// Three-dot menu with file actions: save as, purge, and delete.
///
/// The component purges the file itself and calls `on_purged` after that.
/// File deletion depends on where the file is used, so the parent component handles it.
#[component]
pub fn FileMenu(
    file: File,
    #[prop(into)] delete_file: Callback<(File,), ()>,
    #[prop(into)] on_purged: Callback<(File,), ()>,
    /// Additional actions shown before the file actions.
    #[prop(optional)]
    first_actions: Vec<MenuItem>,
    #[prop(optional)] icon: MenuIcon,
    #[prop(optional)] placement: MenuPlacement,
) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let (show_purge_modal, set_show_purge_modal) = signal(false);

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
        let file_actions = [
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
        ];

        first_actions.into_iter().chain(file_actions).collect::<Vec<_>>()
    };

    let purge_message = format!("Purge '{}' file?", file.name);

    view! {
        <MoreMenu items=actions icon placement />
        <Show when=move || show_purge_modal.get()>
            <PhraseConfirm
                message=purge_message.clone()
                on_confirm=purge.clone()
                on_cancel=move || set_show_purge_modal.set(false)
            />
        </Show>
    }
}

/// An attached file.
///
/// The user can reveal and open the file.
/// Other actions can be passed as children.
#[component]
pub fn File(file: File, #[prop(optional)] children: Option<Children>) -> impl IntoView {
    let file_path = file.path.clone();
    let reveal_file = move |_| {
        let file = file_path.clone();
        spawn_local(async move {
            reveal(&file).await;
        });
    };

    let icon = match file.status {
        FileStatus::ExistAndUploaded => {
            let kind = FileKind::from_name(&file.name);

            view! { <FileKindIcon kind color=IconColor::Dark class="files-file-icon" /> }.into_any()
        }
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

    let name = file.name.clone();

    view! {
        <div class="files-file">
            <button title="Open file location" class="files-file-cancel" on:click=reveal_file>
                <FolderIcon color=IconColor::Dark />
            </button>
            {icon}
            <span title="click to open the file" on:click=move |_| open_file(&file)>{name}</span>
            {children.map(|children| children())}
        </div>
    }
}

/// Attached files with their actions: reveal, open, save as, purge, and delete.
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
                .map(|file| view! {
                    <File file=file.clone()>
                        <FileMenu file delete_file on_purged icon=MenuIcon::LightOnHover />
                    </File>
                })
                .collect_view()
            }
        </div>
    }
}

/// Attached files that can not be changed: the user can only reveal and open them.
#[component]
pub fn ReadOnlyFiles(files: Vec<File>) -> impl IntoView {
    view! {
        <div class="files-container">
            {files.into_iter().map(|file| view! { <File file /> }).collect_view()}
        </div>
    }
}
