use std::cmp::Reverse;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{fs, io};

use arboard::Clipboard;
use common::group::Name as GroupName;
use common::note::{File, FileId, FileStatus, SpaceFile};
use common::space::Id as SpaceId;
use image::{ImageBuffer, Rgba};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::dataans::DataansError;
use crate::dataans::db::Db;
use crate::dataans::db::model::File as FileModel;
use crate::dataans::service::{map_file_model_to_file, remove_files};

// TODO: Introduce `FileServiceError`.

pub struct FileService<D> {
    db: Arc<D>,
    files_path: Arc<Path>,
}

impl<D: Db> FileService<D> {
    pub fn new(db: Arc<D>, files_path: Arc<Path>) -> Self {
        Self { db, files_path }
    }

    /// Registers the existing file in the local database.
    ///
    /// Every file belongs to a space.
    pub async fn register_file(&self, space_id: SpaceId, file: File) -> Result<(), DataansError> {
        let File {
            id,
            name,
            path,
            status: _,
        } = file;
        let now = OffsetDateTime::now_utc();

        self.db
            .add_file(&FileModel::new(
                id.into(),
                space_id.inner(),
                name,
                path.file_name()
                    .ok_or_else(|| {
                        DataansError::IoError(io::Error::new(
                            io::ErrorKind::IsADirectory,
                            format!("invalid file path: {path:?}"),
                        ))
                    })?
                    .to_str()
                    .ok_or_else(|| DataansError::PathIsNotUtf8(path.clone()))?
                    .to_owned(),
                now,
                now,
            ))
            .await?;

        Ok(())
    }

    /// Adds the new file (that is already written to the file system) to the local database.
    ///
    /// Removes the written file if the database operation fails.
    async fn add_new_file(&self, file: FileModel) -> Result<(), DataansError> {
        if let Err(err) = self.db.add_file(&file).await {
            remove_files(&self.files_path, [file.path.as_str()].into_iter());

            return Err(err.into());
        }

        Ok(())
    }

    /// Returns the path (relative to the `files_path`) for the new space file and creates its parent directories.
    ///
    /// New files are placed in the `{group name}/{space id}` directory.
    /// The space id is used instead of the space name, because the space can be renamed.
    /// Existing files are not moved: the file path is assigned once and stored in the file record.
    /// Path segments are separated by `/` on every platform, because file paths are synchronized between devices.
    async fn new_file_path(&self, space_id: SpaceId, file_name: &str) -> Result<String, DataansError> {
        let space = self.db.space_by_id(space_id).await?;
        let group = self.db.group_by_id(space.group_id.into()).await?;

        let dir = space_dir(&group.name.into(), space_id);
        fs::create_dir_all(self.files_path.join(&dir))?;

        Ok(format!("{dir}/{file_name}"))
    }

    pub async fn file_by_id(&self, file_id: FileId) -> Result<File, DataansError> {
        let file = self.db.file_by_id(file_id).await?;

        Ok(map_file_model_to_file(file, &self.files_path))
    }

    /// Returns files attached to space notes.
    ///
    /// INVARIANT: Files are sorted by creation time from the newest to the oldest.
    pub async fn space_files(&self, space_id: SpaceId) -> Result<Vec<SpaceFile>, DataansError> {
        // Fails if the space does not exist or is deleted.
        self.db.space_by_id(space_id).await?;

        let mut files = self.db.space_files(space_id).await?;
        // The database does not guarantee any rows order.
        files.sort_by_key(|(file, _)| Reverse(file.created_at));

        Ok(files
            .into_iter()
            .map(|(file, note_id)| SpaceFile {
                file: map_file_model_to_file(file, &self.files_path),
                note_id,
            })
            .collect())
    }

    /// Copies the file to the space directory and adds it to the local database.
    ///
    /// The file is copied by the operating system on a blocking thread:
    /// the file content is not loaded into the memory, and big files do not block other tasks.
    pub async fn add_file(&self, space_id: SpaceId, source: &Path) -> Result<File, DataansError> {
        let name = source
            .file_name()
            .ok_or_else(|| {
                DataansError::IoError(io::Error::new(
                    io::ErrorKind::IsADirectory,
                    format!("invalid file path: {source:?}"),
                ))
            })?
            .to_str()
            .ok_or_else(|| DataansError::PathIsNotUtf8(source.to_owned()))?
            .to_owned();
        let id = FileId::from(Uuid::new_v4());
        let file_name = self.new_file_path(space_id, &format!("{id}_{name}")).await?;

        let file_path = self.files_path.join(&file_name);

        if let Err(err) = tokio::fs::copy(source, &file_path).await {
            // The file may be partially copied (e.g., when there is no space left on the disk).
            remove_files(&self.files_path, [file_name.as_str()].into_iter());

            return Err(err.into());
        }

        let now = OffsetDateTime::now_utc();
        self.add_new_file(FileModel::new(
            id.inner(),
            space_id.inner(),
            name.clone(),
            file_name.clone(),
            now,
            now,
        ))
        .await?;

        let status = FileStatus::status_for_file(&file_path, false);

        Ok(File {
            id,
            name,
            path: PathBuf::from(file_name),
            status,
        })
    }

    pub async fn delete_file(&self, file_id: FileId) -> Result<(), DataansError> {
        let file = self.db.file_by_id(file_id).await?;

        let file_path = self.files_path.join(&file.path);

        fs::remove_file(file_path)?;

        self.db.remove_file(file_id).await?;

        Ok(())
    }

    /// Purges the file: wipes out the file and all its operations.
    ///
    /// Spaces that use the file as an avatar get the default avatar.
    ///
    /// Read more: [Sync Device Groups][1], section "Purging".
    ///
    /// [1]: ../../../../../doc/sync_groups.md#purging
    pub async fn purge_file(&self, file_id: FileId) -> Result<(), DataansError> {
        let purged = self.db.purge_file(file_id).await?;

        remove_files(&self.files_path, purged.files.iter().map(|file| file.path.as_str()));

        Ok(())
    }

    pub async fn pick_avatar(&self, space_id: SpaceId, avatar_file: &Path) -> Result<File, DataansError> {
        let id = Uuid::new_v4();
        let name = format!("{id}.png");
        let file_name = self.new_file_path(space_id, &name).await?;

        let avatar_path = self.files_path.join(&file_name);

        fs::copy(avatar_file, &avatar_path)?;

        let now = OffsetDateTime::now_utc();
        self.add_new_file(FileModel::new(
            id,
            space_id.inner(),
            name.clone(),
            file_name.clone(),
            now,
            now,
        ))
        .await?;

        let status = FileStatus::status_for_file(&avatar_path, false);

        Ok(File {
            id: id.into(),
            name,
            path: file_name.into(),
            status,
        })
    }

    pub async fn gen_random_avatar(&self, space_id: SpaceId) -> Result<File, DataansError> {
        let avatar = avatar_generator::generate::avatar();

        let avatar_id = Uuid::new_v4();
        let avatar_name = format!("{avatar_id}.png");
        let file_name = self.new_file_path(space_id, &avatar_name).await?;

        let avatar_path = self.files_path.join(&file_name);

        avatar
            .save(&avatar_path)
            .map_err(|err| DataansError::ImageGeneration(err.to_string()))?;
        info!("Avatar image path: {:?}", avatar_path);

        let now = OffsetDateTime::now_utc();
        self.add_new_file(FileModel::new(
            avatar_id,
            space_id.inner(),
            avatar_name.clone(),
            file_name.clone(),
            now,
            now,
        ))
        .await?;

        let status = FileStatus::status_for_file(&avatar_path, false);

        Ok(File {
            id: avatar_id.into(),
            name: avatar_name,
            path: file_name.into(),
            status,
        })
    }

    pub async fn save_file_as(&self, file: &File, destination: &Path) -> Result<(), DataansError> {
        fs::copy(self.files_path.join(&file.path), destination)?;

        Ok(())
    }

    pub async fn handle_clipboard_image(&self, space_id: SpaceId) -> Result<File, DataansError> {
        let mut clipboard = Clipboard::new()?;
        let image_data = clipboard.get_image()?;

        let id = Uuid::new_v4();
        let name = format!("{id}.png");
        let file_name = self.new_file_path(space_id, &name).await?;

        let image_path = self.files_path.join(&file_name);

        let img: ImageBuffer<Rgba<u8>, _> = ImageBuffer::from_raw(
            image_data.width.try_into().unwrap(),
            image_data.height.try_into().unwrap(),
            image_data.bytes.as_ref(),
        )
        .ok_or_else(|| DataansError::ImageFromRaw)?;
        img.save(&image_path)?;

        let now = OffsetDateTime::now_utc();
        self.add_new_file(FileModel::new(
            id,
            space_id.inner(),
            name.clone(),
            file_name.clone(),
            now,
            now,
        ))
        .await?;

        let status = FileStatus::status_for_file(&image_path, false);

        Ok(File {
            id: id.into(),
            name,
            path: file_name.into(),
            status,
        })
    }
}

/// Returns the directory (relative to the `files_path`) for new space files.
pub fn space_dir(group_name: &GroupName, space_id: SpaceId) -> String {
    format!("{}/{}", dir_name(group_name.as_ref()), space_id.inner())
}

/// Converts the group name into a directory name that is valid on every supported platform.
///
/// Characters that are forbidden in file names (on Windows, the strictest platform) or that break asset URLs
/// (`#`, `%`) are replaced with `_`.
/// Trailing dots and spaces are trimmed (Windows removes them silently).
/// Empty names, `.`, `..`, and Windows reserved device names (e.g., `CON`) are prefixed with `_`.
fn dir_name(name: &str) -> String {
    const RESERVED_NAMES: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1",
        "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];

    let name = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '#' | '%' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect::<String>();
    let name = name.trim().trim_end_matches(['.', ' ']);

    let stem = name.split('.').next().unwrap_or_default();
    if name.is_empty()
        || RESERVED_NAMES
            .iter()
            .any(|reserved| reserved.eq_ignore_ascii_case(stem))
    {
        format!("_{name}")
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::dir_name;

    #[test]
    fn dir_name_keeps_valid_names() {
        assert_eq!(dir_name("Work"), "Work");
        assert_eq!(dir_name("My notes 2.0"), "My notes 2.0");
        assert_eq!(dir_name("Нотатки"), "Нотатки");
    }

    #[test]
    fn dir_name_replaces_forbidden_characters() {
        assert_eq!(dir_name("a/b\\c"), "a_b_c");
        assert_eq!(dir_name("<a>:\"b\"|?*"), "_a___b____");
        assert_eq!(dir_name("C# 100%"), "C_ 100_");
        assert_eq!(dir_name("tab\tname"), "tab_name");
    }

    #[test]
    fn dir_name_prevents_special_names() {
        assert_eq!(dir_name(""), "_");
        assert_eq!(dir_name("   "), "_");
        assert_eq!(dir_name("."), "_");
        assert_eq!(dir_name(".."), "_");
        assert_eq!(dir_name("name. . "), "name");
        assert_eq!(dir_name("con"), "_con");
        assert_eq!(dir_name("NUL.txt"), "_NUL.txt");
        assert_eq!(dir_name("Console"), "Console");
    }
}
