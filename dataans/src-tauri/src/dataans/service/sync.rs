use std::collections::HashSet;
use std::error::Error as _;
use std::path::Path;
use std::sync::{Arc, Mutex};

use common::error::CommandError;
use common::group::{Id as GroupId, Name as GroupName};
use futures::future::join_all;
use tauri::{AppHandle, Runtime};
use thiserror::Error;
use web_client::Client;

use crate::dataans::DataansError;
use crate::dataans::db::{Db, DbError, OperationLogger};
use crate::dataans::keyring::Keyring;
use crate::dataans::sync::{SyncError, sync_group};

#[derive(Debug, Error)]
pub enum SyncServiceError {
    #[error(transparent)]
    Db(#[from] DbError),

    /// The Cloudflare Access token is expired or invalid.
    #[error("the session is expired: sign in again")]
    SignInRequired,

    /// Some groups failed to synchronize. Other groups are synchronized successfully.
    #[error("failed to synchronize {}", failed_groups(.0))]
    Groups(Vec<(GroupName, SyncError)>),
}

impl From<SyncServiceError> for CommandError {
    fn from(error: SyncServiceError) -> Self {
        DataansError::SyncService(error).into()
    }
}

/// Formats failed groups with their error chains.
fn failed_groups(groups: &[(GroupName, SyncError)]) -> String {
    groups
        .iter()
        .map(|(name, error)| {
            let mut message = format!("'{name}': {error}");

            let mut source = error.source();
            while let Some(error) = source {
                message.push_str(": ");
                message.push_str(&error.to_string());
                source = error.source();
            }

            message
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Sync device groups synchronization.
///
/// Read more: [Sync Device Groups][1], section "Updated sync algorithm".
///
/// [1]: ../../../../../doc/sync_groups.md#updated-sync-algorithm
pub struct SyncService<D> {
    db: Arc<D>,
    operation_logger: Arc<OperationLogger>,
    keyring: Arc<Keyring>,
    files_path: Arc<Path>,
    /// Groups that are being synchronized right now.
    in_progress: Mutex<HashSet<GroupId>>,
}

impl<D: Db> SyncService<D> {
    pub fn new(
        db: Arc<D>,
        operation_logger: Arc<OperationLogger>,
        keyring: Arc<Keyring>,
        files_path: Arc<Path>,
    ) -> Self {
        Self {
            db,
            operation_logger,
            keyring,
            files_path,
            in_progress: Mutex::default(),
        }
    }

    /// Synchronizes all groups concurrently.
    ///
    /// Failing to synchronize one group does not affect other groups.
    pub async fn sync_all<R: Runtime>(&self, client: &Arc<Client>, app: &AppHandle<R>) -> Result<(), SyncServiceError> {
        let groups = self.db.groups().await?;

        self.sync_groups(
            client,
            groups
                .into_iter()
                .map(|group| (group.id.into(), group.name.into()))
                .collect(),
            app,
        )
        .await
    }

    /// Synchronizes one group.
    pub async fn sync_group<R: Runtime>(
        &self,
        client: &Arc<Client>,
        group_id: GroupId,
        app: &AppHandle<R>,
    ) -> Result<(), SyncServiceError> {
        let group = self.db.group_by_id(group_id).await?;

        self.sync_groups(client, vec![(group_id, group.name.into())], app).await
    }

    async fn sync_groups<R: Runtime>(
        &self,
        client: &Arc<Client>,
        groups: Vec<(GroupId, GroupName)>,
        app: &AppHandle<R>,
    ) -> Result<(), SyncServiceError> {
        let results = join_all(groups.into_iter().map(|(group_id, name)| async move {
            let result = self.sync_one(client, group_id, app).await;

            (name, result)
        }))
        .await;

        let failed = results
            .into_iter()
            .filter_map(|(name, result)| result.err().map(|error| (name, error)))
            .collect::<Vec<_>>();

        if failed.iter().any(|(_, error)| error.is_sign_in_required()) {
            return Err(SyncServiceError::SignInRequired);
        }
        if !failed.is_empty() {
            return Err(SyncServiceError::Groups(failed));
        }

        info!("Synchronization successful");

        Ok(())
    }

    async fn sync_one<R: Runtime>(
        &self,
        client: &Arc<Client>,
        group_id: GroupId,
        app: &AppHandle<R>,
    ) -> Result<(), SyncError> {
        let Some(_guard) = InProgress::start(&self.in_progress, group_id) else {
            return Err(SyncError::InProgress);
        };
        // The group may be removed while waiting.
        let keys = self.keyring.get(group_id).ok_or(DbError::UnknownGroup(group_id))?;

        sync_group(
            self.operation_logger.as_ref(),
            client,
            group_id,
            keys,
            &self.files_path,
            app,
        )
        .await
    }
}

#[cfg(test)]
impl<D> SyncService<D> {
    pub fn operation_logger(&self) -> &OperationLogger {
        &self.operation_logger
    }
}

/// Marks the group as being synchronized until dropped.
struct InProgress<'a> {
    groups: &'a Mutex<HashSet<GroupId>>,
    group_id: GroupId,
}

impl<'a> InProgress<'a> {
    /// Returns `None` if the group is already being synchronized.
    fn start(groups: &'a Mutex<HashSet<GroupId>>, group_id: GroupId) -> Option<Self> {
        let inserted = groups
            .lock()
            .expect("sync lock should not be poisoned")
            .insert(group_id);

        inserted.then_some(Self { groups, group_id })
    }
}

impl Drop for InProgress<'_> {
    fn drop(&mut self) {
        self.groups
            .lock()
            .expect("sync lock should not be poisoned")
            .remove(&self.group_id);
    }
}
