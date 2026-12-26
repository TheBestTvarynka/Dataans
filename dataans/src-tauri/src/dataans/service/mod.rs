pub mod file;
pub mod group;
pub mod note;
pub mod space;
pub mod sync;
pub mod ui_state;
pub mod web;

use std::path::Path;

use common::note::{File, FileStatus};

use crate::dataans::db::model::File as FileModel;

/// Converts the database file to the [File] with the absolute path and the current file status.
pub fn map_file_model_to_file(file: FileModel, files_path: &Path) -> File {
    let FileModel {
        id,
        space_id: _,
        name,
        path,
        created_at: _,
        updated_at: _,
        is_deleted: _,
        is_uploaded,
    } = file;

    let path = files_path.join(path);
    let status = FileStatus::status_for_file(&path, is_uploaded);

    File {
        id: id.into(),
        name,
        path,
        status,
    }
}

/// Removes files from the file system.
///
/// `files` are file paths relative to the `files_path`.
/// Directories that become empty (e.g., group and space directories) are removed too, up to the `files_path`.
/// Errors are logged but not returned: the database is already changed, and a dangling file on the disk is not critical.
pub fn remove_files<'a>(files_path: &Path, files: impl Iterator<Item = &'a str>) {
    for file in files {
        let file_path = files_path.join(file);

        if !file_path.exists() {
            continue;
        }

        if let Err(error) = std::fs::remove_file(&file_path) {
            error!(%error, ?file_path, "Failed to remove the file");

            continue;
        }

        // `remove_dir` fails on a non-empty directory, so other files are never touched.
        let mut dir = file_path.parent();
        while let Some(path) = dir {
            if !path.starts_with(files_path) || path == files_path || std::fs::remove_dir(path).is_err() {
                break;
            }

            dir = path.parent();
        }
    }
}
