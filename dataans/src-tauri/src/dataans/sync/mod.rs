//! The data synchronization algorithm implementation.
//!
//! # How it works
//!
//! ## General principle
//!
//! The user has some local database state. Alongside user's data, the app also
//! tracks all user operations like note creation, updating, space deletion, etc.
//! During the sync process all these operations are synchronized.
//!
//! Every sync device group has its own operations history, encryption key, and access token.
//! Groups are synchronized independently: failing to synchronize one group does not affect other groups.
//! Read more: [Sync Device Groups][1].
//!
//! ## Conflict resolution strategy
//!
//! Every object (like a note, a space, or a file) has a corresponding timestamp. During
//! the operation applying, the object with the latest timestamp wins (i.e. last write wins).
//!
//! ## Sync algorithm
//!
//! ### Blocks
//!
//! The naive approach would be to request all operations the server has, and then compare them
//! to local ones, and find the difference. But there can be a lot of operations. So, there is
//! a small optimization: _synchronization blocks_ (or just _blocks_).
//!
//! The synchronization block checksum is a hash of N consecutive operation checksums (see [BlockHasher]).
//! Operations are sorted by creation time and id on both sides.
//! If the server and the device have a block with the same checksum, then there is no need to sync
//! operations that belong to this block.
//!
//! ### Steps
//!
//! 1. **Register the group.** The device authenticates in the group and receives the group token.
//!    If the sync server does not know the group, the device registers it.
//! 2. **Compare blocks.** The device skips operations of the leading blocks that have the same checksums.
//! 3. **Fetch operations.** The device requests the rest of the server operations and finds the difference.
//! 4. **Store incoming stubs.** Purged remote operations are stored without bodies.
//! 5. **Apply operations** and **upload operations** concurrently.
//!    `Purge*` operations are applied first, so other operations of purged entities are purged instead of applied.
//! 6. **Report purges.** After the successful upload, the device reports operations purged before the sync started
//!    and deletes purged files from the sync server.
//!    An operation purged while the sync is running waits for the next sync,
//!    because its `Purge*` operation may not be uploaded yet.
//! 7. **Sync files.** The device uploads new local files and downloads missing ones.
//!
//! [1]: ../../../../../doc/sync_groups.md#updated-sync-algorithm

mod files;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use common::event::{DATA_EVENT, DataEvent};
use common::group::Id as GroupId;
use dataans_crypto::{BlockHasher, GroupKeys};
use futures::try_join;
use tauri::{AppHandle, Emitter, Runtime};
use thiserror::Error;
use uuid::Uuid;
use web_api_types::{CreationDate, OperationId};
use web_client::{Client, GroupClient, OperationBody, PlainOperation};

use crate::dataans::db::{DbError, OperationDb, OperationRecordOwned, RemoteOperation, StoredOperation};
use crate::dataans::service::remove_files;

/// Amount of operations in one sync block.
const OPERATIONS_PER_BLOCK: usize = 16;

/// Maximum amount of operations uploaded in one request.
const UPLOAD_BATCH_LEN: usize = 256;

/// Maximum total payload size (in bytes) of operations uploaded in one request.
///
/// Encrypted operations are serialized as JSON arrays of numbers (up to 4 bytes per byte),
/// and the sync server accepts JSON bodies up to 1 MiB.
const UPLOAD_BATCH_SIZE: usize = 128 * 1024;

/// Maximum amount of operation ids reported as purged in one request.
const PURGE_BATCH_LEN: usize = 1024;

#[derive(Debug, Error)]
pub enum SyncError {
    #[error("local database error")]
    Db(#[from] DbError),

    #[error("sync server request failed")]
    Client(#[from] web_client::Error),

    #[error("file system error")]
    Io(#[from] std::io::Error),

    #[error("failed to emit the data event")]
    Event(#[from] tauri::Error),

    /// The sync server has another group with the same name.
    ///
    /// Read more: [Sync Device Groups][1], section "Group name duplicates".
    ///
    /// [1]: ../../../../../doc/sync_groups.md#group-name-duplicates
    #[error("the sync server has another group with the same name: the group must be renamed")]
    GroupNameTaken,

    /// The group is deleted (purged) on the sync server.
    #[error("the group is deleted on the sync server")]
    GroupDeleted,

    #[error("invalid remote operation {0}: {1}")]
    InvalidOperation(Uuid, &'static str),

    #[error("the group is already being synchronized")]
    InProgress,
}

impl SyncError {
    /// Returns `true` if the user must sign in again to continue synchronization.
    pub fn is_sign_in_required(&self) -> bool {
        match self {
            SyncError::Client(web_client::Error::AuthTokenExpired(_)) => true,
            // Cloudflare Access redirects requests with invalid tokens to the sign-in page.
            SyncError::Client(error) => error.status().is_some_and(|status| status.is_redirection()),
            _ => false,
        }
    }
}

pub type SyncResult<T> = Result<T, SyncError>;

/// Synchronizes one sync device group.
#[instrument(err, skip(db, client, keys, files_path, app))]
pub async fn sync_group<D: OperationDb, R: Runtime>(
    db: &D,
    client: &Arc<Client>,
    group_id: GroupId,
    keys: Arc<GroupKeys>,
    files_path: &Path,
    app: &AppHandle<R>,
) -> SyncResult<()> {
    let client = register_group(client, group_id, keys).await?;

    Synchronizer {
        db,
        client,
        group_id,
        files_path,
        app,
    }
    .synchronize()
    .await
}

/// Authenticates in the group or registers it on the sync server.
///
/// Returns the group client with a fresh group token.
async fn register_group(client: &Arc<Client>, group_id: GroupId, keys: Arc<GroupKeys>) -> SyncResult<GroupClient> {
    let web_group_id = web_api_types::GroupId::from(group_id.inner());

    match client.join_group(Arc::clone(&keys)).await {
        Ok(group_client) if group_client.id() == web_group_id => return Ok(group_client),
        // The group with the same name and password is registered by another device.
        Ok(_) => return Err(SyncError::GroupNameTaken),
        // The sync server does not know the group (or its name belongs to another group).
        Err(error) if has_status(&error, UNAUTHORIZED) => {}
        Err(error) => return Err(error.into()),
    }

    debug!(?group_id, "Registering the group on the sync server");

    match client.create_group(web_group_id, keys).await {
        Ok(group_client) => {
            info!(?group_id, "Registered the group on the sync server");

            Ok(group_client)
        }
        Err(error) if has_status(&error, CONFLICT) => Err(SyncError::GroupNameTaken),
        Err(error) if has_status(&error, GONE) => Err(SyncError::GroupDeleted),
        Err(error) => Err(error.into()),
    }
}

/// Operations the device and the sync server do not share.
#[derive(Default)]
struct Difference<'a> {
    /// Local operations the sync server does not have.
    to_upload: Vec<&'a StoredOperation>,
    /// Remote operations the device does not have.
    to_apply: Vec<RemoteOperation>,
    /// Remote purged operations that are not purged locally.
    stubs: Vec<PlainOperation>,
}

/// Does all the synchronization work of one group.
struct Synchronizer<'a, D, R: Runtime> {
    db: &'a D,
    client: GroupClient,
    group_id: GroupId,
    files_path: &'a Path,
    app: &'a AppHandle<R>,
}

impl<D: OperationDb, R: Runtime> Synchronizer<'_, D, R> {
    async fn synchronize(&self) -> SyncResult<()> {
        let (local_operations, purged_files) =
            try_join!(self.db.operations(self.group_id), self.db.purged_files(self.group_id))?;
        // Purges made during the sync are reported on the next sync (see module docs).
        let unreported_purges = local_operations
            .iter()
            .filter(|operation| operation.is_purged && !operation.purge_reported)
            .map(|operation| operation.id)
            .collect::<Vec<_>>();

        let difference = self.difference(&local_operations).await?;
        trace!(
            to_upload = difference.to_upload.len(),
            to_apply = difference.to_apply.len(),
            stubs = difference.stubs.len(),
            "Found the difference"
        );

        for stub in &difference.stubs {
            let OperationBody::Purged(checksum) = &stub.body else {
                unreachable!("stubs contain only purged operations");
            };

            self.db
                .store_purged_operation(self.group_id, stub.id.into(), *stub.created_at.as_ref(), checksum)
                .await?;
        }

        let (applied, uploaded) = futures::join!(
            self.apply_operations(difference.to_apply),
            self.upload_operations(&difference.to_upload)
        );

        // No operations must be purged on the sync server till the corresponding purge operation is uploaded.
        let reported = match &uploaded {
            Ok(()) => self.report_purges(&unreported_purges, &purged_files).await,
            Err(_) => Ok(()),
        };

        // Files are synchronized even if operations synchronization failed: applied operations may need new files.
        let files = self.synchronize_files().await;

        applied.and(uploaded).and(reported).and(files)
    }

    /// Compares local and remote operations and finds the difference.
    async fn difference<'o>(&self, local_operations: &'o [StoredOperation]) -> SyncResult<Difference<'o>> {
        let remote_blocks = self.client.blocks(OPERATIONS_PER_BLOCK).await?;

        let local_blocks = local_operations.chunks(OPERATIONS_PER_BLOCK).map(|operations| {
            let mut hasher = BlockHasher::default();
            for operation in operations {
                hasher.update(&operation.checksum);
            }

            hasher.finalize()
        });
        let shared_blocks = local_blocks
            .zip(remote_blocks.0.iter())
            .take_while(|(local, remote)| local.as_slice() == remote.0.as_slice())
            .count();

        let local_blocks_count = local_operations.len().div_ceil(OPERATIONS_PER_BLOCK);
        if shared_blocks == local_blocks_count && shared_blocks == remote_blocks.0.len() {
            debug!(group_id = ?self.group_id, "All blocks are equal, nothing to synchronize");

            return Ok(Difference::default());
        }

        // INVARIANT: Shared blocks contain the same operations in the same order.
        let shared_operations = shared_blocks * OPERATIONS_PER_BLOCK;
        let local_operations = &local_operations[shared_operations.min(local_operations.len())..];
        let remote_operations = self.client.operations(shared_operations).await?;

        let local_ids = local_operations
            .iter()
            .map(|operation| (operation.id, operation))
            .collect::<HashMap<_, _>>();
        let remote_ids = remote_operations
            .iter()
            .map(|operation| Uuid::from(operation.id))
            .collect::<HashSet<_>>();

        let mut difference = Difference {
            to_upload: local_operations
                .iter()
                .filter(|operation| !remote_ids.contains(&operation.id))
                .collect(),
            ..Default::default()
        };

        for remote_operation in remote_operations {
            let id = Uuid::from(remote_operation.id);
            let local_operation = local_ids.get(&id);

            match remote_operation.body {
                OperationBody::Purged(_) => {
                    if local_operation.is_none_or(|operation| !operation.is_purged) {
                        difference.stubs.push(remote_operation);
                    }
                }
                OperationBody::Data(payload) => {
                    if local_operation.is_none() {
                        difference.to_apply.push(remote_operation_record(
                            self.client.keys(),
                            id,
                            payload,
                            &remote_operation.created_at,
                        )?);
                    }
                }
            }
        }

        Ok(difference)
    }

    /// Applies remote operations to the local database.
    ///
    /// `Purge*` operations are applied first: the `purged` table must contain all purged entities before other
    /// operations are applied.
    async fn apply_operations(&self, mut operations: Vec<RemoteOperation>) -> SyncResult<()> {
        operations.sort_by_key(|operation| (operation.record.created_at, operation.record.id));
        let (purges, others): (Vec<_>, Vec<_>) = operations
            .into_iter()
            .partition(|operation| operation.record.operation.is_purge());

        for operation in purges.iter().chain(&others) {
            let applied = self
                .db
                .apply_operation(self.group_id, operation, self.files_path)
                .await
                .inspect_err(|error| {
                    error!(%error, operation_id = ?operation.record.id, "Failed to apply the operation");
                })?;

            remove_files(
                self.files_path,
                applied.purged_files.iter().map(|file| file.path.as_str()),
            );
            for event in applied.events {
                self.app.emit(DATA_EVENT, event)?;
            }
        }

        Ok(())
    }

    /// Uploads local operations to the sync server.
    ///
    /// Purged operations are uploaded as stubs: without bodies, but with checksums.
    async fn upload_operations(&self, operations: &[&StoredOperation]) -> SyncResult<()> {
        let mut batch = Vec::new();
        let mut batch_size = 0;

        for operation in operations {
            let body = match &operation.payload {
                Some(payload) => OperationBody::Data(payload.as_bytes().to_vec()),
                None => OperationBody::Purged(operation.checksum),
            };
            let size = match &body {
                OperationBody::Data(data) => data.len(),
                OperationBody::Purged(_) => 0,
            };

            if !batch.is_empty() && (UPLOAD_BATCH_LEN <= batch.len() || UPLOAD_BATCH_SIZE < batch_size + size) {
                self.client.upload_operations(&batch).await?;
                batch.clear();
                batch_size = 0;
            }

            batch.push(PlainOperation {
                id: OperationId::from(operation.id),
                created_at: CreationDate::from(operation.created_at),
                body,
            });
            batch_size += size;
        }

        if !batch.is_empty() {
            self.client.upload_operations(&batch).await?;
        }

        Ok(())
    }

    /// Reports purged operations to the sync server and deletes purged files from it.
    async fn report_purges(&self, operation_ids: &[Uuid], file_ids: &[common::note::FileId]) -> SyncResult<()> {
        for operation_ids in operation_ids.chunks(PURGE_BATCH_LEN) {
            self.client
                .purge_operations(operation_ids.iter().copied().map(OperationId::from).collect())
                .await?;
            self.db.mark_purges_reported(operation_ids).await?;
        }

        for file_id in file_ids {
            match self.client.delete_file(file_id.inner().into()).await {
                Ok(()) => {}
                // The file is not uploaded or already deleted by another device.
                Err(error) if has_status(&error, NOT_FOUND) => {}
                Err(error) => return Err(error.into()),
            }
        }
        self.db.forget_purged_files(file_ids).await?;

        if !operation_ids.is_empty() || !file_ids.is_empty() {
            debug!(
                group_id = ?self.group_id,
                operations = operation_ids.len(),
                files = file_ids.len(),
                "Reported purges"
            );
        }

        Ok(())
    }

    fn emit(&self, event: DataEvent) -> SyncResult<()> {
        Ok(self.app.emit(DATA_EVENT, event)?)
    }
}

/// Parses the remote operation payload.
fn remote_operation_record(
    keys: &GroupKeys,
    id: Uuid,
    payload: Vec<u8>,
    created_at: &CreationDate,
) -> SyncResult<RemoteOperation> {
    let payload = String::from_utf8(payload).map_err(|_| SyncError::InvalidOperation(id, "payload is not UTF-8"))?;
    let record = serde_json::from_str::<OperationRecordOwned>(&payload)
        .map_err(|_| SyncError::InvalidOperation(id, "payload is not an operation record"))?;

    // The payload is protected by the checksum, but the operation metadata is not.
    if record.id != id {
        return Err(SyncError::InvalidOperation(id, "payload belongs to another operation"));
    }
    if record.created_at != *created_at.as_ref() {
        warn!(
            operation_id = ?id,
            created_at = ?record.created_at,
            server_created_at = ?created_at.as_ref(),
            "Operation creation time differs from the sync server one"
        );
    }

    // The web client has verified the received checksum against the payload, so the computed checksum is the same.
    let checksum = keys.checksum_key().checksum(payload.as_bytes());

    Ok(RemoteOperation {
        record,
        payload,
        checksum,
    })
}

const UNAUTHORIZED: u16 = 401;
const NOT_FOUND: u16 = 404;
const CONFLICT: u16 = 409;
const GONE: u16 = 410;

/// Returns `true` if the sync server responded with the `status` code.
fn has_status(error: &web_client::Error, status: u16) -> bool {
    error.status().is_some_and(|actual| actual.as_u16() == status)
}
