//! Files synchronization.
//!
//! Files are not stored in the local database but directly on the disk.
//! The device iterates over all group files and determines which ones need to be uploaded or downloaded:
//!
//! * The file is uploaded and exists locally: nothing to do.
//! * The file is not uploaded and exists locally: upload it.
//! * The file is uploaded and does not exist locally: download it.
//! * The file is not uploaded and does not exist locally: the file was created on another device.
//!   Download it if the other device has already uploaded it.
//!
//! Read more: [Sync server][1], section "Files sync".
//!
//! [1]: ../../../../../../doc/sync_server.md#files-sync

use common::event::DataEvent;
use common::note::FileStatus;
use futures::{StreamExt, stream};
use tauri::Runtime;

use super::{SyncError, SyncResult, Synchronizer};
use crate::dataans::db::{File, OperationDb};

/// Maximum amount of files uploaded or downloaded at the same time.
const MAX_CONCURRENT_FILES: usize = 4;

impl<D: OperationDb, R: Runtime> Synchronizer<'_, D, R> {
    /// Uploads new local group files and downloads missing ones.
    pub(super) async fn synchronize_files(&self) -> SyncResult<()> {
        let files = self.db.group_files(self.group_id).await?;

        let results = stream::iter(files)
            .map(|file| self.synchronize_file(file))
            .buffer_unordered(MAX_CONCURRENT_FILES)
            .collect::<Vec<_>>()
            .await;

        results.into_iter().collect()
    }

    async fn synchronize_file(&self, file: File) -> SyncResult<()> {
        let path = self.files_path.join(&file.path);
        let file_id = web_api_types::FileId::from(file.id);

        let status = match (file.is_uploaded, tokio::fs::try_exists(&path).await?) {
            (true, true) => return Ok(()),
            (false, true) => {
                trace!(?file.id, "Uploading the file");

                let data = tokio::fs::read(&path).await?;
                self.client.upload_file(file_id, &data).await?;
                self.db.mark_file_as_uploaded(file.id.into()).await?;

                FileStatus::ExistAndUploaded
            }
            (true, false) => {
                trace!(?file.id, "Downloading the file");

                self.download_file(file_id, &path).await?;

                FileStatus::ExistAndUploaded
            }
            (false, false) => {
                // The file was created on another device. That device may not have uploaded it yet.
                if self.client.file_exists(file_id).await? {
                    trace!(?file.id, "Downloading the file");

                    self.download_file(file_id, &path).await?;
                    self.db.mark_file_as_uploaded(file.id.into()).await?;

                    FileStatus::ExistAndUploaded
                } else {
                    debug!(?file.id, "The file is not uploaded by another device yet");

                    FileStatus::NotExistAndNotUploaded
                }
            }
        };

        self.emit(DataEvent::FileStatusUpdated(file.id.into(), status))
    }

    async fn download_file(&self, file_id: web_api_types::FileId, path: &std::path::Path) -> SyncResult<()> {
        let data = self.client.download_file(file_id).await?;

        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::write(path, data).await.map_err(SyncError::from)
    }
}
