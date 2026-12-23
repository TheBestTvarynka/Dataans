//! Migration of the data created before sync device groups were introduced.
//!
//! The database migration renames old tables to `legacy_*`. This module moves their data into groups:
//!
//! 1. The user chooses an action for every legacy space: move it into a group or delete it permanently.
//! 2. The database is backed up.
//! 3. The legacy operations history is converted into the new one (see [convert]).
//! 4. Files are copied to new places, and converted operations are applied to the local database.
//! 5. Old local files and legacy tables are removed.
//!
//! These steps do not need the sync server. The rest is a part of the synchronization:
//!
//! 1. Files that do not exist on this device are downloaded and decrypted with the old encryption key.
//! 2. The usual group synchronization uploads operations and files.
//! 3. Legacy files are deleted from the sync server. The migrated file is deleted only after it is uploaded to its group.
//!
//! The migration can be interrupted at any moment: the next run skips everything that is already done.
//!
//! Read more: [Sync Device Groups][1], section "Migration".
//!
//! [1]: ../../../../../doc/sync_groups.md#migration

// The legacy encryption key is deprecated everywhere except this module.
#![allow(deprecated)]

mod convert;
mod db;
mod model;

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use common::error::CommandError;
use common::group::Id as GroupId;
use common::migration::{
    LegacySpace, LegacySpaceAction, MigrationProgress, MigrationReport, MigrationStage, MigrationStatus,
};
use common::space::{Avatar, Id as SpaceId};
use common::{DEFAULT_SPACE_AVATAR_ID, DEFAULT_SPACE_AVATAR_PATH};
use dataans_crypto::legacy::LegacyEncryptionKey;
use dataans_crypto::secrecy::zeroize::Zeroizing;
use futures::lock::Mutex;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer};
use sqlx::SqlitePool;
use thiserror::Error;
use uuid::Uuid;
use web_client::{Client, StatusCode};

use self::convert::{Conversion, FileUses, TargetGroup, convert};
use self::db::{MigrationDb, MissingFile};
use self::model::LegacyData;
use crate::dataans::DataansError;
use crate::dataans::db::{DbError, OperationDb, OperationLogger, OperationRecord, RemoteOperation};
use crate::dataans::keyring::Keyring;
use crate::dataans::service::remove_files;
use crate::dataans::service::web::PROFILE_FILE_NAME;
use crate::dataans::sync::has_status;

const BACKUP_FILE_NAME: &str = "dataans.before-groups.sqlite";

#[derive(Debug, Error)]
pub enum MigrationError {
    #[error(transparent)]
    Db(#[from] DbError),

    #[error("file system error: {0}")]
    Io(#[from] std::io::Error),

    #[error("there is no legacy data to migrate")]
    NothingToMigrate,

    #[error("the migration is already running")]
    InProgress,

    #[error("the migration is already started: chosen actions cannot be changed")]
    AlreadyStarted,

    #[error("choose an action for every space: {0} spaces left")]
    MissingActions(usize),

    #[error("legacy space {0} does not exist")]
    UnknownSpace(Uuid),

    #[error("sync device group {0} does not exist")]
    UnknownGroup(GroupId),

    /// The space was migrated on another device and synchronized to this one.
    #[error("space '{0}' already exists in a group: its legacy copy can only be deleted")]
    AlreadyMigrated(String),
}

impl From<MigrationError> for CommandError {
    fn from(error: MigrationError) -> Self {
        DataansError::Migration(error).into()
    }
}

type MigrationResult<T> = Result<T, MigrationError>;

/// The old profile part needed for the migration.
#[derive(Deserialize)]
struct LegacyProfile {
    #[serde(default, deserialize_with = "deserialize_key")]
    secret_key: Option<LegacyEncryptionKey>,
}

/// Deserializes the key, so its bytes never leave the secret type.
fn deserialize_key<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<LegacyEncryptionKey>, D::Error> {
    Option::<Vec<u8>>::deserialize(deserializer)?
        .map(Zeroizing::new)
        .map(|key| LegacyEncryptionKey::from_slice(&key))
        .transpose()
        .map_err(D::Error::custom)
}

pub struct MigrationService {
    db: MigrationDb,
    operation_logger: Arc<OperationLogger>,
    keyring: Arc<Keyring>,
    files_path: Arc<Path>,
    backups_path: PathBuf,
    /// Locked while the migration is running or its state is being changed.
    lock: Mutex<()>,
}

impl MigrationService {
    pub fn new(
        pool: SqlitePool,
        operation_logger: Arc<OperationLogger>,
        keyring: Arc<Keyring>,
        files_path: Arc<Path>,
        backups_path: PathBuf,
    ) -> Self {
        Self {
            db: MigrationDb::new(pool),
            operation_logger,
            keyring,
            files_path,
            backups_path,
            lock: Mutex::new(()),
        }
    }

    /// Returns `true` if there is legacy data.
    ///
    /// New installations have empty legacy tables, and the finished migration drops them.
    pub async fn is_needed(&self) -> MigrationResult<bool> {
        Ok(self.db.has_legacy_data().await?)
    }

    /// Saves the encryption key used before sync device groups.
    ///
    /// New profiles do not have the key, so it is lost when the user signs in again.
    /// The key is needed to decrypt files that exist only on the sync server.
    pub async fn save_legacy_key(&self, profile_path: &Path) -> MigrationResult<()> {
        let profile_path = profile_path.join(PROFILE_FILE_NAME);
        if !self.is_needed().await? || !profile_path.exists() {
            return Ok(());
        }

        let profile = Zeroizing::new(tokio::fs::read(&profile_path).await?);
        let LegacyProfile { secret_key } = serde_json::from_slice(&profile).map_err(DbError::from)?;

        if let Some(secret_key) = secret_key {
            self.db.save_key(&secret_key).await?;
        }

        Ok(())
    }

    /// Returns `None` if there is nothing to migrate.
    pub async fn status(&self) -> MigrationResult<Option<MigrationStatus>> {
        if !self.is_needed().await? {
            return Ok(None);
        }

        let data = self.db.legacy_data().await?;
        let actions = self.db.actions().await?;
        let existing_spaces = self.db.existing_spaces().await?;
        let notes = self.db.notes_count().await?;

        let uses = FileUses::collect(&data, |_| true);
        let space_files = uses.space_files();
        let unused_files = data
            .files
            .values()
            .filter(|file| !file.is_deleted && !file.is_default_avatar() && !uses.is_used(file.id))
            .count();

        let mut spaces = data
            .spaces
            .values()
            .map(|space| LegacySpace {
                id: space.id,
                name: space.name.clone().into(),
                avatar: match data.files.get(&space.avatar_id) {
                    Some(file) if !file.is_default_avatar() => Avatar::new(file.id, file.path.clone()),
                    _ => Avatar::new(DEFAULT_SPACE_AVATAR_ID.into(), DEFAULT_SPACE_AVATAR_PATH),
                },
                is_deleted: space.is_deleted,
                notes: notes.get(&space.id).copied().unwrap_or_default(),
                files: space_files.get(&space.id).copied().unwrap_or_default(),
                existing_group: existing_spaces.get(&space.id).copied(),
                action: actions.get(&space.id).copied(),
            })
            .collect::<Vec<_>>();
        // Deleted spaces are listed last.
        spaces.sort_by_cached_key(|space| (space.is_deleted, space.name.as_ref().to_lowercase(), space.id));

        Ok(Some(MigrationStatus {
            spaces,
            unused_files,
            is_started: self.db.is_started().await?,
        }))
    }

    /// Remembers the action for spaces. `None` clears it.
    ///
    /// The action cannot be changed after the migration is started, because the space may be already migrated.
    pub async fn set_actions(&self, space_ids: &[SpaceId], action: Option<LegacySpaceAction>) -> MigrationResult<()> {
        let _guard = self.lock.try_lock().ok_or(MigrationError::InProgress)?;

        if !self.is_needed().await? {
            return Err(MigrationError::NothingToMigrate);
        }

        if let Some(LegacySpaceAction::MoveToGroup(group_id)) = action
            && self.keyring.get(group_id).is_none()
        {
            return Err(MigrationError::UnknownGroup(group_id));
        }

        let is_started = self.db.is_started().await?;
        let actions = self.db.actions().await?;
        let existing_spaces = self.db.existing_spaces().await?;
        let space_names = self.db.space_names().await?;

        for space_id in space_ids {
            let name = space_names
                .get(space_id)
                .ok_or(MigrationError::UnknownSpace(space_id.inner()))?;

            // The action is lost only when the user leaves the chosen group. Then the user must choose again.
            if is_started && actions.contains_key(space_id) {
                return Err(MigrationError::AlreadyStarted);
            }
            if matches!(action, Some(LegacySpaceAction::MoveToGroup(_))) && existing_spaces.contains_key(space_id) {
                return Err(MigrationError::AlreadyMigrated(name.clone()));
            }
        }

        self.db.set_actions(space_ids, action).await?;

        Ok(())
    }

    /// Runs (or continues) the migration.
    pub async fn migrate(&self, on_progress: impl Fn(MigrationProgress)) -> MigrationResult<MigrationReport> {
        let _guard = self.lock.try_lock().ok_or(MigrationError::InProgress)?;

        let (data, groups) = self.prepare().await?;
        info!(spaces = groups.len(), "Started the legacy data migration");

        let Conversion { operations, files } = convert(&data, &groups);

        let mut missing_files = Vec::new();
        for (index, file) in files.iter().enumerate() {
            on_progress(MigrationProgress {
                stage: MigrationStage::Files,
                done: index,
                total: files.len(),
            });

            let is_copied = self.copy_file(&file.legacy_path, &file.path).await?;
            if !is_copied && !data.files[&file.legacy_id].is_deleted {
                missing_files.push(MissingFile {
                    id: file.legacy_id,
                    path: file.path.clone(),
                });
            }
        }

        let mut applied = HashSet::new();
        for group_id in groups.values().map(|group| group.id).collect::<HashSet<_>>() {
            let operations = self.operation_logger.operations(group_id).await?;
            applied.extend(operations.into_iter().map(|operation| operation.id));
        }

        let total = operations.len();
        let mut percent = None;
        for (index, operation) in operations.into_iter().enumerate() {
            // There can be a lot of operations, so the progress is not reported for each of them.
            let new_percent = Some(index * 100 / total);
            if percent != new_percent {
                percent = new_percent;
                on_progress(MigrationProgress {
                    stage: MigrationStage::Operations,
                    done: index,
                    total,
                });
            }

            if !applied.contains(&operation.id) {
                self.apply(operation).await?;
            }
        }

        // The database does not reference old files anymore.
        self.remove_legacy_files(&data).await?;
        let server_files = data
            .files
            .values()
            .filter(|file| !file.is_default_avatar())
            .map(|file| file.id)
            .collect::<Vec<_>>();
        self.db.finish(&server_files, &missing_files).await?;

        let report = MigrationReport {
            files: files.len(),
            missing_files: missing_files.len(),
        };
        info!(?report, "Finished the legacy data migration");

        Ok(report)
    }

    /// Checks that the migration can be started, backs up the database, and loads the legacy data.
    ///
    /// Returns target groups of all migrated spaces.
    async fn prepare(&self) -> MigrationResult<(LegacyData, HashMap<SpaceId, TargetGroup>)> {
        if !self.is_needed().await? {
            return Err(MigrationError::NothingToMigrate);
        }

        let data = self.db.legacy_data().await?;
        let actions = self.db.actions().await?;

        let missing_actions = data.spaces.keys().filter(|id| !actions.contains_key(*id)).count();
        if missing_actions != 0 {
            return Err(MigrationError::MissingActions(missing_actions));
        }

        let group_names = self.db.group_names().await?;
        let groups = actions
            .into_iter()
            .filter_map(|(space_id, action)| match action {
                LegacySpaceAction::MoveToGroup(id) => Some((space_id, id)),
                LegacySpaceAction::Delete => None,
            })
            .map(|(space_id, id)| {
                let name = group_names.get(&id).cloned().ok_or(MigrationError::UnknownGroup(id))?;

                Ok((space_id, TargetGroup { id, name }))
            })
            .collect::<MigrationResult<HashMap<_, _>>>()?;

        if !self.db.is_started().await? {
            // The space could be synchronized from another device after the user had chosen the action.
            let existing_spaces = self.db.existing_spaces().await?;
            if let Some(space_id) = groups.keys().find(|id| existing_spaces.contains_key(*id)) {
                return Err(MigrationError::AlreadyMigrated(data.spaces[space_id].name.clone()));
            }

            self.back_up().await?;
            self.db.set_started().await?;
        }

        Ok((data, groups))
    }

    async fn back_up(&self) -> MigrationResult<()> {
        tokio::fs::create_dir_all(&self.backups_path).await?;

        let backup = self.backups_path.join(BACKUP_FILE_NAME);
        // The migration is not started yet, so the existing backup is left by the failed start.
        if tokio::fs::try_exists(&backup).await? {
            tokio::fs::remove_file(&backup).await?;
        }

        self.db
            .back_up(
                backup.to_str().ok_or_else(|| {
                    std::io::Error::new(std::io::ErrorKind::InvalidFilename, "backup path is not UTF-8")
                })?,
            )
            .await?;
        info!(?backup, "Backed up the database");

        Ok(())
    }

    /// Copies the file to its new place. The old file is removed at the end of the migration.
    ///
    /// Returns `false` if the file does not exist on this device.
    async fn copy_file(&self, legacy_path: &str, path: &str) -> MigrationResult<bool> {
        let source = self.files_path.join(legacy_path);
        let destination = self.files_path.join(path);

        if tokio::fs::try_exists(&destination).await? {
            return Ok(true);
        }
        if !tokio::fs::try_exists(&source).await? {
            return Ok(false);
        }

        write_atomically(&destination, async |temp| {
            tokio::fs::copy(&source, temp).await?;

            Ok(())
        })
        .await?;

        Ok(true)
    }

    async fn apply(&self, operation: convert::ConvertedOperation) -> MigrationResult<()> {
        let convert::ConvertedOperation {
            id,
            group_id,
            created_at,
            operation,
        } = operation;

        let record = OperationRecord {
            id,
            created_at,
            operation,
        };
        let payload = serde_json::to_string(&record).map_err(DbError::from)?;
        let checksum = self
            .keyring
            .get(group_id)
            .ok_or(MigrationError::UnknownGroup(group_id))?
            .checksum_key()
            .checksum(payload.as_bytes());

        self.operation_logger
            .apply_operation(
                group_id,
                &RemoteOperation {
                    record,
                    payload,
                    checksum,
                },
                &self.files_path,
            )
            .await
            .inspect_err(|error| error!(%error, operation_id = ?id, "Failed to apply the converted operation"))?;

        Ok(())
    }

    /// Removes local legacy files that are not used in groups.
    ///
    /// Embedded images stay in their places. The space synchronized from another device can also use them.
    async fn remove_legacy_files(&self, data: &LegacyData) -> MigrationResult<()> {
        let used_paths = self.db.file_paths().await?;

        remove_files(
            &self.files_path,
            data.files
                .values()
                .map(|file| file.path.as_str())
                // Files outside of the app directory are never removed.
                .filter(|path| is_relative(path) && !used_paths.contains(*path)),
        );

        Ok(())
    }

    /// Downloads migrated files that do not exist on this device.
    ///
    /// The group synchronization uploads them again encrypted with the group key.
    /// A failed file does not stop the synchronization: the download is retried next time.
    pub async fn download_missing_files(&self, client: &Client) -> MigrationResult<()> {
        // Files removed from groups after the migration are not needed anymore.
        self.db.forget_removed_missing_files().await?;
        let files = self.db.missing_files().await?;
        if files.is_empty() {
            return Ok(());
        }

        let Some(key) = self.db.key().await? else {
            warn!(
                files = files.len(),
                "Legacy files cannot be decrypted without the old encryption key: they are kept on the sync server"
            );

            return Ok(());
        };

        for file in files {
            let MissingFile { id, path } = &file;
            let data = match client.download_legacy_file(id.inner().into()).await {
                Ok(data) => data,
                Err(error) => {
                    warn!(%error, ?id, "Failed to download the legacy file");

                    continue;
                }
            };
            let data = match key.decrypt(&data) {
                Ok(data) => data,
                Err(error) => {
                    warn!(%error, ?id, "Failed to decrypt the legacy file");

                    continue;
                }
            };

            write_atomically(&self.files_path.join(path), async |temp| {
                tokio::fs::write(temp, &data).await
            })
            .await?;
            self.db.remove_missing_file(&file).await?;
        }

        if self.db.missing_files().await?.is_empty() {
            self.db.forget_key().await?;
        }

        Ok(())
    }

    /// Deletes legacy files from the sync server.
    ///
    /// The migrated file is deleted only after it is uploaded to its group.
    /// A failed file does not stop the synchronization: the deletion is retried next time.
    pub async fn delete_server_files(&self, client: &Client) -> MigrationResult<()> {
        for id in self.db.server_files_to_delete().await? {
            match client.delete_legacy_file(id.inner().into()).await {
                Ok(()) => {}
                // The file was never uploaded, or another device has already deleted it.
                Err(error) if has_status(&error, StatusCode::NOT_FOUND) => {}
                Err(error) => {
                    warn!(%error, ?id, "Failed to delete the legacy file from the sync server");

                    continue;
                }
            }

            self.db.remove_server_file(id).await?;
        }

        Ok(())
    }
}

/// Writes the file to the temporary path and then moves it to the `destination`.
///
/// So, the interrupted migration never leaves a partially written file.
async fn write_atomically(
    destination: &Path,
    write: impl AsyncFnOnce(&Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let mut temp = destination.as_os_str().to_owned();
    temp.push(".part");
    let temp = PathBuf::from(temp);

    write(&temp).await?;

    tokio::fs::rename(&temp, destination).await
}

/// Returns `true` if the path does not leave its base directory.
fn is_relative(path: &str) -> bool {
    Path::new(path)
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
}
