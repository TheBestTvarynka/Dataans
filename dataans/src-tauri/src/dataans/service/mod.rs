pub mod file;
pub mod group;
pub mod note;
pub mod space;
pub mod sync;
pub mod web;

use std::path::Path;

/// Removes files from the file system.
///
/// `files` are file paths relative to the `files_path`.
/// Errors are logged but not returned: the database is already changed, and a dangling file on the disk is not critical.
pub fn remove_files<'a>(files_path: &Path, files: impl Iterator<Item = &'a str>) {
    for file in files {
        let file_path = files_path.join(file);

        if !file_path.exists() {
            continue;
        }

        if let Err(error) = std::fs::remove_file(&file_path) {
            error!(%error, ?file_path, "Failed to remove the file");
        }
    }
}
