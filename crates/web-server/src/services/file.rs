use std::marker::Unpin;

use rocket::tokio::io::AsyncRead;
use web_api_types::{FileId, GroupId};

use crate::Result;

/// File storage interface.
///
/// Every file belongs to a group.
/// Group files are stored in a directory (or under a key prefix) named after the group id.
pub trait FileSaver: Send + Sync {
    async fn save_file(&self, group_id: GroupId, id: FileId, reader: impl AsyncRead + Unpin) -> Result<()>;
    async fn open_file(&self, group_id: GroupId, id: FileId) -> Result<(Option<usize>, impl AsyncRead + Send)>;
    async fn exists(&self, group_id: GroupId, id: FileId) -> Result<bool>;
    async fn delete_file(&self, group_id: GroupId, id: FileId) -> Result<()>;
    /// Deletes all group files.
    async fn delete_group_files(&self, group_id: GroupId) -> Result<()>;

    /// Opens the file stored before sync device groups were introduced.
    // TODO(#222): remove when all clients have migrated their files to groups.
    async fn open_legacy_file(&self, id: FileId) -> Result<(Option<usize>, impl AsyncRead + Send)>;
    /// Deletes the file stored before sync device groups were introduced.
    // TODO(#222): remove when all clients have migrated their files to groups.
    async fn delete_legacy_file(&self, id: FileId) -> Result<()>;
}

#[cfg(any(feature = "fs", test))]
mod fs {
    use std::io;
    use std::path::{Path, PathBuf};

    use rocket::tokio::fs::{File, create_dir_all, remove_dir_all, remove_file};
    use rocket::tokio::io::{AsyncRead, copy};
    use web_api_types::{FileId, GroupId};

    use crate::services::FileSaver;
    use crate::{Error, Result};

    #[derive(Debug)]
    pub struct Fs {
        dest: PathBuf,
    }

    impl Fs {
        pub fn new(dest: PathBuf) -> Self {
            Self { dest }
        }
    }

    impl Fs {
        fn group_dir(&self, group_id: GroupId) -> PathBuf {
            self.dest.join(group_id.to_string())
        }

        fn file_path(&self, group_id: GroupId, id: FileId) -> PathBuf {
            self.group_dir(group_id).join(id.to_string())
        }

        fn legacy_file_path(&self, id: FileId) -> PathBuf {
            self.dest.join(id.to_string())
        }

        async fn open(path: &Path) -> Result<(Option<usize>, File)> {
            // TODO: use buf reader.
            let data = File::open(path).await.map_err(not_found)?;
            let size = data
                .metadata()
                .await
                .ok()
                .map(|metadata| usize::try_from(metadata.len()).expect("file size should fit in usize"));

            Ok((size, data))
        }
    }

    fn not_found(err: io::Error) -> Error {
        if err.kind() == io::ErrorKind::NotFound {
            Error::NotFound
        } else {
            Error::Io(err)
        }
    }

    impl FileSaver for Fs {
        #[instrument(ret, skip(reader))]
        async fn save_file(&self, group_id: GroupId, id: FileId, mut reader: impl AsyncRead + Unpin) -> Result<()> {
            create_dir_all(self.group_dir(group_id)).await?;

            let mut file = File::create(self.file_path(group_id, id)).await?;

            copy(&mut reader, &mut file).await?;

            Ok(())
        }

        #[instrument(err)]
        async fn exists(&self, group_id: GroupId, id: FileId) -> Result<bool> {
            Ok(self.file_path(group_id, id).exists())
        }

        #[instrument(err)]
        async fn open_file(&self, group_id: GroupId, id: FileId) -> Result<(Option<usize>, impl AsyncRead + Send)> {
            Self::open(&self.file_path(group_id, id)).await
        }

        #[instrument(err)]
        async fn delete_file(&self, group_id: GroupId, id: FileId) -> Result<()> {
            remove_file(self.file_path(group_id, id)).await.map_err(not_found)
        }

        #[instrument(err)]
        async fn delete_group_files(&self, group_id: GroupId) -> Result<()> {
            match remove_dir_all(self.group_dir(group_id)).await {
                Ok(()) => Ok(()),
                // The group does not have any files.
                Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(err) => Err(err.into()),
            }
        }

        #[instrument(err)]
        async fn open_legacy_file(&self, id: FileId) -> Result<(Option<usize>, impl AsyncRead + Send)> {
            Self::open(&self.legacy_file_path(id)).await
        }

        #[instrument(err)]
        async fn delete_legacy_file(&self, id: FileId) -> Result<()> {
            remove_file(self.legacy_file_path(id)).await.map_err(not_found)
        }
    }
}

#[cfg(any(feature = "fs", test))]
pub use fs::Fs;

#[cfg(all(feature = "tigris", not(feature = "fs"), not(test)))]
mod tigris {
    use std::fmt;

    use aws_config::SdkConfig;
    use aws_sdk_s3::Client;
    use aws_sdk_s3::types::{Delete, ObjectIdentifier};
    use rocket::tokio::io::{AsyncRead, AsyncReadExt};
    use web_api_types::{FileId, GroupId};

    use crate::services::FileSaver;
    use crate::{Error, Result};

    pub struct Tigris {
        client: Client,
        bucket: String,
    }

    impl fmt::Debug for Tigris {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.debug_struct("Tigris")
                .field("client", &"<...>")
                .field("bucket", &self.bucket)
                .finish()
        }
    }

    impl Tigris {
        pub fn new(config: SdkConfig, bucket: String) -> Self {
            Self {
                client: Client::new(&config),
                bucket,
            }
        }
    }

    fn file_key(group_id: GroupId, id: FileId) -> String {
        format!("{group_id}/{id}")
    }

    fn group_prefix(group_id: GroupId) -> String {
        format!("{group_id}/")
    }

    fn legacy_file_key(id: FileId) -> String {
        id.to_string()
    }

    impl Tigris {
        async fn put(&self, key: String, mut reader: impl AsyncRead + Unpin) -> Result<()> {
            let mut data = Vec::new();
            reader.read_to_end(&mut data).await?;

            let object = self
                .client
                .put_object()
                .bucket(&self.bucket)
                .key(key)
                // I hate the `aws_sdk_s3` body API.
                // https://github.com/awslabs/aws-sdk-rust/discussions/361
                .body(data.into())
                .send()
                .await
                .map_err(|err| {
                    error!(error = ?err, "Failed to save file to S3");
                    Error::FileSaver(err.to_string())
                })?;

            trace!(?object, "File has been saved to S3");

            Ok(())
        }

        async fn head(&self, key: String) -> Result<bool> {
            let head_object = self.client.head_object().bucket(&self.bucket).key(key).send().await;

            match head_object {
                Ok(_) => Ok(true),
                Err(err) => match err.as_service_error() {
                    Some(service_error) if service_error.is_not_found() => Ok(false),
                    _ => Err(Error::FileSaver(err.to_string())),
                },
            }
        }

        async fn get(&self, key: String) -> Result<(Option<usize>, impl AsyncRead + Send + use<>)> {
            let object = self
                .client
                .get_object()
                .bucket(&self.bucket)
                .key(key)
                .send()
                .await
                .map_err(|err| match err.as_service_error() {
                    Some(service_error) if service_error.is_no_such_key() => Error::NotFound,
                    _ => {
                        error!(error = ?err, "Failed to open file from S3");
                        Error::FileSaver(err.to_string())
                    }
                })?;
            let data = object.body.into_async_read();
            let size = object
                .content_length
                .map(|len| usize::try_from(len).expect("file size should fit in"));

            Ok((size, data))
        }

        async fn delete(&self, key: String) -> Result<()> {
            // S3 does not report missing objects on deletion, so the existence is checked explicitly.
            if !self.head(key.clone()).await? {
                return Err(Error::NotFound);
            }

            self.client
                .delete_object()
                .bucket(&self.bucket)
                .key(key)
                .send()
                .await
                .map_err(|err| {
                    error!(error = ?err, "Failed to delete file from S3");
                    Error::FileSaver(err.to_string())
                })?;

            Ok(())
        }
    }

    impl FileSaver for Tigris {
        #[instrument(ret, skip(reader))]
        async fn save_file(&self, group_id: GroupId, id: FileId, reader: impl AsyncRead + Unpin) -> Result<()> {
            self.put(file_key(group_id, id), reader).await
        }

        #[instrument(err)]
        async fn exists(&self, group_id: GroupId, id: FileId) -> Result<bool> {
            self.head(file_key(group_id, id)).await
        }

        #[instrument(err)]
        async fn open_file(&self, group_id: GroupId, id: FileId) -> Result<(Option<usize>, impl AsyncRead + Send)> {
            self.get(file_key(group_id, id)).await
        }

        #[instrument(err)]
        async fn delete_file(&self, group_id: GroupId, id: FileId) -> Result<()> {
            self.delete(file_key(group_id, id)).await
        }

        #[instrument(err)]
        async fn delete_group_files(&self, group_id: GroupId) -> Result<()> {
            let mut pages = self
                .client
                .list_objects_v2()
                .bucket(&self.bucket)
                .prefix(group_prefix(group_id))
                .into_paginator()
                .send();

            // A page contains at most 1000 keys, which is the `DeleteObjects` request limit.
            while let Some(page) = pages.next().await {
                let page = page.map_err(|err| {
                    error!(error = ?err, "Failed to list group files in S3");
                    Error::FileSaver(err.to_string())
                })?;

                let objects = page
                    .contents()
                    .iter()
                    .filter_map(|object| object.key())
                    .map(|key| ObjectIdentifier::builder().key(key).build())
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(|err| Error::FileSaver(err.to_string()))?;

                if objects.is_empty() {
                    continue;
                }

                let delete = Delete::builder()
                    .set_objects(Some(objects))
                    .quiet(true)
                    .build()
                    .map_err(|err| Error::FileSaver(err.to_string()))?;

                let output = self
                    .client
                    .delete_objects()
                    .bucket(&self.bucket)
                    .delete(delete)
                    .send()
                    .await
                    .map_err(|err| {
                        error!(error = ?err, "Failed to delete group files from S3");
                        Error::FileSaver(err.to_string())
                    })?;

                if !output.errors().is_empty() {
                    error!(errors = ?output.errors(), "Failed to delete some group files from S3");

                    return Err(Error::FileSaver("failed to delete some group files".into()));
                }
            }

            Ok(())
        }

        #[instrument(err)]
        async fn open_legacy_file(&self, id: FileId) -> Result<(Option<usize>, impl AsyncRead + Send)> {
            self.get(legacy_file_key(id)).await
        }

        #[instrument(err)]
        async fn delete_legacy_file(&self, id: FileId) -> Result<()> {
            self.delete(legacy_file_key(id)).await
        }
    }
}

#[cfg(all(feature = "tigris", not(feature = "fs"), not(test)))]
pub use tigris::Tigris;
