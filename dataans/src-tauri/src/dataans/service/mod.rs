pub mod file;
pub mod group;
pub mod note;
pub mod space;
pub mod sync;
pub mod ui_state;
pub mod web;

use std::path::Path;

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
