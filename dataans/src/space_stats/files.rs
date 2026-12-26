use common::note::{File, FileStatus, Id as NoteId, SpaceFile};
use common::space::Id as SpaceId;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::app::GlobalState;
use crate::backend::convert_absolute_file_src;
use crate::backend::file::list_space_files;
use crate::backend::notes::remove_note_file;
use crate::common::icons::{EyeIcon, FileBrokenIcon};
use crate::common::{FileKind, FileKindIcon, FileMenu, MenuItem, MenuPlacement, open_file};
use crate::dom::focus_element;

/// Loads space files sorted from the newest to the oldest.
///
/// Files are loaded again when files of the selected space notes change.
/// Returns [None] until files are loaded.
fn space_files(space_id: SpaceId) -> Memo<Option<Vec<SpaceFile>>> {
    let toaster = leptoaster::expect_toaster();
    let global_state = expect_context::<RwSignal<GlobalState>>();

    let note_files = Memo::new(move |_| {
        global_state.with(|state| {
            state
                .notes
                .iter()
                .flat_map(|note| note.files.iter().map(|file| (note.id, file.id, file.status)))
                .collect::<Vec<_>>()
        })
    });

    let files = RwSignal::new(None);
    let requests = StoredValue::new(0_u64);
    Effect::new(move |_| {
        // `note_files.track()` is not enough: memos are lazy, so the memo that is never read is never notified.
        note_files.with(|_| ());

        requests.update_value(|requests| *requests += 1);
        let request = requests.get_value();
        let toaster = toaster.clone();
        spawn_local(async move {
            let space_files = list_space_files(space_id).await;
            // The tab may be already closed, or newer files may be already requested.
            if requests.try_get_value() == Some(request) {
                files.set(Some(try_exec!(space_files, "Failed to load space files", toaster)));
            }
        });
    });

    Memo::new(move |_| files.get())
}

/// All files attached to space notes.
#[component]
pub fn Files(space_id: SpaceId) -> impl IntoView {
    let files = space_files(space_id);

    move || {
        files.get().map(|files| {
            if files.is_empty() {
                return view! { <span class="space-stats-empty">"No files"</span> }.into_any();
            }

            files
                .into_iter()
                .map(|SpaceFile { file, note_id }| {
                    let name = file.name.clone();
                    let kind = FileKind::from_name(&name);
                    let file_to_open = file.clone();

                    view! {
                        <div class="space-stats-file">
                            <button class="space-stats-file-name" title=name.clone() on:click=move |_| open_file(&file_to_open)>
                                <FileKindIcon kind />
                                <span>{name.clone()}</span>
                            </button>
                            <SpaceFileMenu file note_id />
                        </div>
                    }
                })
                .collect_view()
                .into_any()
        })
    }
}

/// All images attached to space notes.
#[component]
pub fn Images(space_id: SpaceId) -> impl IntoView {
    let files = space_files(space_id);

    move || {
        files.get().map(|mut files| {
            files.retain(|space_file| FileKind::from_name(&space_file.file.name) == FileKind::Image);
            if files.is_empty() {
                return view! { <span class="space-stats-empty">"No images"</span> }.into_any();
            }

            view! {
                <div class="space-stats-images">
                    {files
                        .into_iter()
                        .map(|SpaceFile { file, note_id }| view! {
                            <div class="space-stats-image">
                                <ImageTile file=file.clone() />
                                <div class="space-stats-image-menu">
                                    <SpaceFileMenu file note_id />
                                </div>
                            </div>
                        })
                        .collect_view()}
                </div>
            }
            .into_any()
        })
    }
}

/// Square image preview that opens the image in the default app.
#[component]
fn ImageTile(file: File) -> impl IntoView {
    let name = file.name.clone();
    let preview = match file.status {
        FileStatus::ExistAndUploaded | FileStatus::ExistAndNotUploaded => {
            let src = convert_absolute_file_src(&file.path.to_string_lossy());

            view! { <img src=src alt=name.clone() loading="lazy" decoding="async" /> }.into_any()
        }
        // There is nothing to show: the image is not on this device.
        FileStatus::NotExistAndUploaded | FileStatus::NotExistAndNotUploaded => view! { <FileBrokenIcon /> }.into_any(),
    };

    view! {
        <button class="space-stats-image-preview" title=name on:click=move |_| open_file(&file)>
            {preview}
        </button>
    }
}

/// Menu with file actions: see the file note, save as, purge, and delete.
#[component]
fn SpaceFileMenu(file: File, note_id: NoteId) -> impl IntoView {
    let toaster = leptoaster::expect_toaster();
    let global_state = expect_context::<RwSignal<GlobalState>>();

    let see_file = MenuItem {
        icon: ViewFn::from(|| view! { <EyeIcon /> }),
        label: "See file",
        on_select: Callback::new(move |_| focus_element(note_id.to_string())),
    };

    let delete_file = move |file: File| {
        let toaster = toaster.clone();
        spawn_local(async move {
            let note = try_exec!(
                remove_note_file(note_id, file.id).await,
                "Failed to remove the file from the note",
                toaster
            );
            global_state.update(|state| state.update_note(note));
        });
    };

    let on_purged = move |file: File| global_state.update(|state| state.remove_note_file(note_id, file.id));

    view! {
        <FileMenu file delete_file on_purged first_actions=vec![see_file] placement=MenuPlacement::Auto />
    }
}
