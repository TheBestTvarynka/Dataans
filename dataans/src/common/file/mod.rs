mod file_kind;

use common::note::{File, FileStatus};
use common::profile::UserContext;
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

/// Menu item that saves a copy of the file to the place selected by the user.
fn save_as_item(file: File) -> MenuItem {
    let toaster = leptoaster::expect_toaster();

    MenuItem {
        icon: ViewFn::from(|| view! { <DownloadIcon /> }),
        label: "Save as...",
        on_select: Callback::new(move |_| {
            let file = file.clone();
            let toaster = toaster.clone();
            spawn_local(async move {
                try_exec!(save_file_as(file).await, "Failed to save the file", toaster);
            });
        }),
    }
}

/// Three-dot menu of the file that can not be changed: the user can only save it.
#[component]
pub fn ReadOnlyFileMenu(file: File) -> impl IntoView {
    view! { <MoreMenu items=vec![save_as_item(file)] icon=MenuIcon::LightOnHover /> }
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
        let delete_file_data = file.clone();
        let file_actions = [
            save_as_item(file.clone()),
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

/// What the icon of the attached file tells the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileIconState {
    /// Nothing to report: the icon shows the file kind.
    Regular,
    /// The next synchronization uploads the file.
    ToUpload,
    /// The next synchronization downloads the file.
    ToDownload,
    /// The file is not on this device and there is nowhere to download it from.
    Missing,
}

impl FileIconState {
    fn new(status: FileStatus, is_sync_configured: bool) -> Self {
        match (status, is_sync_configured) {
            (FileStatus::ExistAndUploaded, _) | (FileStatus::ExistAndNotUploaded, false) => Self::Regular,
            (FileStatus::ExistAndNotUploaded, true) => Self::ToUpload,
            // Files attached on other devices are not marked as uploaded until they are downloaded to this device.
            (FileStatus::NotExistAndUploaded | FileStatus::NotExistAndNotUploaded, true) => Self::ToDownload,
            (FileStatus::NotExistAndUploaded | FileStatus::NotExistAndNotUploaded, false) => Self::Missing,
        }
    }
}

/// Icon of the attached file.
///
/// It shows the file synchronization state only when the synchronization is configured.
#[component]
fn FileStatusIcon(status: FileStatus, kind: FileKind) -> impl IntoView {
    let user_context = expect_context::<RwSignal<Option<UserContext>>>();
    let state = Memo::new(move |_| FileIconState::new(status, user_context.with(Option::is_some)));

    move || {
        let color = IconColor::Dark;
        let class = "files-file-icon";

        match state.get() {
            FileIconState::Regular => view! { <FileKindIcon kind color class /> }.into_any(),
            FileIconState::ToUpload => view! { <FileUploadIcon color class /> }.into_any(),
            FileIconState::ToDownload => view! { <FileDownloadIcon color class /> }.into_any(),
            FileIconState::Missing => view! { <FileBrokenIcon color class /> }.into_any(),
        }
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

    let name = file.name.clone();

    view! {
        <div class="files-file">
            <button title="Open file location" class="files-file-cancel" on:click=reveal_file>
                <FolderIcon color=IconColor::Dark />
            </button>
            <FileStatusIcon status=file.status kind=FileKind::from_name(&file.name) />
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

#[cfg(test)]
mod tests {
    use common::note::FileStatus;

    use super::FileIconState;

    #[test]
    fn file_icon_depends_on_sync_configuration() {
        for (status, without_sync, with_sync) in [
            (
                FileStatus::ExistAndUploaded,
                FileIconState::Regular,
                FileIconState::Regular,
            ),
            (
                FileStatus::ExistAndNotUploaded,
                FileIconState::Regular,
                FileIconState::ToUpload,
            ),
            (
                FileStatus::NotExistAndUploaded,
                FileIconState::Missing,
                FileIconState::ToDownload,
            ),
            (
                FileStatus::NotExistAndNotUploaded,
                FileIconState::Missing,
                FileIconState::ToDownload,
            ),
        ] {
            assert_eq!(
                FileIconState::new(status, false),
                without_sync,
                "{status:?} without sync"
            );
            assert_eq!(FileIconState::new(status, true), with_sync, "{status:?} with sync");
        }
    }
}
