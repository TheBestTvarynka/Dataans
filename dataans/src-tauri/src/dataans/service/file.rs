use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{fs, io};

use arboard::Clipboard;
use common::note::{File, FileId, FileStatus};
use common::space::Id as SpaceId;
use image::{ImageBuffer, Rgba};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::dataans::DataansError;
use crate::dataans::db::Db;
use crate::dataans::db::model::File as FileModel;
use crate::dataans::service::remove_files;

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

    pub async fn file_by_id(&self, file_id: FileId) -> Result<File, DataansError> {
        let FileModel {
            id,
            space_id: _,
            name,
            path,
            created_at: _,
            updated_at: _,
            is_deleted: _,
            is_uploaded,
        } = self.db.file_by_id(file_id).await?;

        let path = self.files_path.join(path);
        let status = FileStatus::status_for_file(&path, is_uploaded);

        Ok(File {
            id: id.into(),
            name,
            path,
            status,
        })
    }

    pub async fn upload_file(
        &self,
        space_id: SpaceId,
        id: FileId,
        name: String,
        data: &[u8],
    ) -> Result<File, DataansError> {
        let file_name = format!("{id}_{name}");

        let file_path = self.files_path.join(&file_name);

        fs::write(&file_path, data)?;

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

        let avatar_path = self.files_path.join(&name);

        fs::copy(avatar_file, &avatar_path)?;

        let now = OffsetDateTime::now_utc();
        self.add_new_file(FileModel::new(
            id,
            space_id.inner(),
            name.clone(),
            name.clone(),
            now,
            now,
        ))
        .await?;

        let status = FileStatus::status_for_file(&avatar_path, false);

        Ok(File {
            id: id.into(),
            name: name.clone(),
            path: name.into(),
            status,
        })
    }

    pub async fn gen_random_avatar(&self, space_id: SpaceId) -> Result<File, DataansError> {
        let avatar = avatar_generator::generate::avatar();

        let avatar_id = Uuid::new_v4();
        let avatar_name = format!("{avatar_id}.png");

        let avatar_path = self.files_path.join(&avatar_name);

        avatar
            .save(&avatar_path)
            .map_err(|err| DataansError::ImageGeneration(err.to_string()))?;
        info!("Avatar image path: {:?}", avatar_path);

        let now = OffsetDateTime::now_utc();
        self.add_new_file(FileModel::new(
            avatar_id,
            space_id.inner(),
            avatar_name.clone(),
            avatar_name.clone(),
            now,
            now,
        ))
        .await?;

        let status = FileStatus::status_for_file(&avatar_path, false);

        Ok(File {
            id: avatar_id.into(),
            name: avatar_name.clone(),
            path: avatar_name.into(),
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

        let image_path = self.files_path.join(&name);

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
            name.clone(),
            now,
            now,
        ))
        .await?;

        let status = FileStatus::status_for_file(&image_path, false);

        Ok(File {
            id: id.into(),
            name: name.clone(),
            path: name.into(),
            status,
        })
    }
}
