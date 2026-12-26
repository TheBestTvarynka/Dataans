use std::path::Path;
use std::sync::Arc;

use common::error::CommandError;
use common::group::{Color, CreateGroup, Group, Id as GroupId, Name as GroupName, Password};
use dataans_crypto::secrecy::ExposeSecret;
use dataans_crypto::{GroupKeys, MasterKey};
use thiserror::Error;
use time::OffsetDateTime;
use uuid::Uuid;
use web_client::{Client, StatusCode};

use crate::dataans::DataansError;
use crate::dataans::db::model::Group as GroupModel;
use crate::dataans::db::{Db, DbError};
use crate::dataans::keyring::Keyring;
use crate::dataans::service::remove_files;
use crate::dataans::sync::has_status;

#[derive(Debug, Error)]
pub enum GroupServiceError {
    #[error(transparent)]
    DbError(DbError),

    #[error("not found")]
    NotFound,

    #[error("group name must not be empty")]
    EmptyName,

    #[error("group password must not be empty")]
    EmptyPassword,

    #[error("group with the same name already exists")]
    AlreadyExists,

    #[error("failed to derive the group master key: {0}")]
    KeyDerivation(String),

    #[error("invalid group name or password")]
    InvalidCredentials,

    #[error("invalid group color: {0}")]
    InvalidColor(Color),

    #[error("the device is already in the group")]
    AlreadyJoined,

    #[error("sync server request failed: {0}")]
    Client(web_client::Error),
}

impl From<DbError> for GroupServiceError {
    fn from(err: DbError) -> Self {
        match err {
            DbError::SqlxError(sqlx::Error::RowNotFound) => Self::NotFound,
            DbError::SqlxError(sqlx::Error::Database(error)) if error.is_unique_violation() => Self::AlreadyExists,
            err => Self::DbError(err),
        }
    }
}

impl From<GroupServiceError> for CommandError {
    fn from(error: GroupServiceError) -> Self {
        DataansError::GroupService(error).into()
    }
}

type GroupServiceResult<T> = Result<T, GroupServiceError>;

/// Sync device groups management.
///
/// Read more: [Sync Device Groups][1], section "Groups lifecycle".
///
/// [1]: ../../../../../doc/sync_groups.md#groups-lifecycle
pub struct GroupService<D> {
    db: Arc<D>,
    keyring: Arc<Keyring>,
    files_path: Arc<Path>,
}

impl<D: Db> GroupService<D> {
    pub fn new(db: Arc<D>, keyring: Arc<Keyring>, files_path: Arc<Path>) -> Self {
        Self {
            db,
            keyring,
            files_path,
        }
    }

    /// Loads all groups keys into the keyring.
    pub async fn load_keys(&self) -> GroupServiceResult<()> {
        for group in self.db.groups().await? {
            self.keyring.add(group.id.into(), &group.name, &group.master_key);
        }

        Ok(())
    }

    /// Returns all groups.
    ///
    /// INVARIANT: Groups are sorted by creation time from the oldest to the newest.
    pub async fn groups(&self) -> GroupServiceResult<Vec<Group>> {
        let mut groups = self.db.groups().await?;
        // The database does not guarantee any rows order.
        groups.sort_by_key(|group| (group.created_at, group.id));

        Ok(groups.into_iter().map(Group::from).collect())
    }

    /// Creates a new group.
    ///
    /// The group password is not stored: the group master key is derived from it and stored instead.
    pub async fn create_group(&self, group: CreateGroup) -> GroupServiceResult<Group> {
        let (name, master_key) = self.derive_group_key(group).await?;

        self.add_group(name, master_key).await
    }

    /// Adds the group with the already derived master key.
    pub(crate) async fn add_group(&self, name: GroupName, master_key: MasterKey) -> GroupServiceResult<Group> {
        let now = OffsetDateTime::now_utc();

        self.insert_group(Uuid::new_v4(), name, master_key, now, now).await
    }

    /// Adds the device to the existing group registered on the sync server.
    ///
    /// The group data is downloaded during the group synchronization.
    pub async fn join_group(&self, client: &Arc<Client>, group: CreateGroup) -> GroupServiceResult<Group> {
        let (name, master_key) = self.derive_group_key(group).await?;

        self.join_group_with_key(client, name, master_key).await
    }

    /// Joins the group with the already derived master key.
    pub(crate) async fn join_group_with_key(
        &self,
        client: &Arc<Client>,
        name: GroupName,
        master_key: MasterKey,
    ) -> GroupServiceResult<Group> {
        let keys = Arc::new(GroupKeys::from_master_key(name.as_ref(), &master_key));

        let group_client = client.join_group(keys).await.map_err(|error| {
            if has_status(&error, StatusCode::UNAUTHORIZED) {
                GroupServiceError::InvalidCredentials
            } else {
                GroupServiceError::Client(error)
            }
        })?;
        let id = Uuid::from(group_client.id());

        if self.db.groups().await?.iter().any(|group| group.id == id) {
            return Err(GroupServiceError::AlreadyJoined);
        }

        // The group color may be changed on other devices before this device joins the group.
        // The group has never been updated on this device, so any remote color change must win.
        let group = self
            .insert_group(
                id,
                name,
                master_key,
                OffsetDateTime::now_utc(),
                OffsetDateTime::UNIX_EPOCH,
            )
            .await?;

        info!(group_id = ?group.id, "Joined the sync device group");

        Ok(group)
    }

    /// Validates the group data and derives the group master key from the password.
    async fn derive_group_key(&self, group: CreateGroup) -> GroupServiceResult<(GroupName, MasterKey)> {
        let CreateGroup { name, password } = group;

        let name = String::from(name).trim().to_owned();
        if name.is_empty() {
            return Err(GroupServiceError::EmptyName);
        }
        if password.secret().expose_secret().is_empty() {
            return Err(GroupServiceError::EmptyPassword);
        }

        // The key derivation is slow, so the name is checked in advance.
        // The database still guarantees name uniqueness.
        if self.db.groups().await?.iter().any(|group| group.name == name) {
            return Err(GroupServiceError::AlreadyExists);
        }

        let master_key = derive_master_key(name.clone(), password).await?;

        Ok((name.into(), master_key))
    }

    /// Inserts the group with the default color.
    ///
    /// `updated_at` is the group color last-write-wins timestamp.
    async fn insert_group(
        &self,
        id: Uuid,
        name: GroupName,
        master_key: MasterKey,
        created_at: OffsetDateTime,
        updated_at: OffsetDateTime,
    ) -> GroupServiceResult<Group> {
        let group = GroupModel {
            id,
            name: name.into(),
            master_key,
            color: Color::default().into(),
            created_at,
            updated_at,
        };

        self.db.create_group(&group).await?;
        self.keyring.add(group.id.into(), &group.name, &group.master_key);

        debug!(group_id = ?group.id, "Added the sync device group");

        Ok(group.into())
    }

    /// Sets the group color.
    ///
    /// The color must be a CSS hex color in the `#rrggbb` format.
    pub async fn set_group_color(&self, group_id: GroupId, color: Color) -> GroupServiceResult<()> {
        if !color.is_valid() {
            return Err(GroupServiceError::InvalidColor(color));
        }

        self.db.set_group_color(group_id, &color).await?;

        Ok(())
    }

    /// Leaves the group: removes the group and all its data (spaces, notes, operations, files) locally.
    ///
    /// The group data on the sync server is not changed, so the device can join the group again later.
    pub async fn leave_group(&self, group_id: GroupId) -> GroupServiceResult<()> {
        let files = self.db.remove_group(group_id).await?;
        self.keyring.remove(group_id);

        remove_files(&self.files_path, files.iter().map(String::as_str));

        info!(?group_id, "Left the sync device group");

        Ok(())
    }

    /// Deletes (purges) the group on the sync server, then leaves it.
    ///
    /// The deleted group cannot be recreated from other devices' local history: they fail to synchronize it.
    /// If the sync server does not have the group (e.g., it was never synchronized or is already deleted),
    /// the group is only removed locally.
    /// The local data is kept if the sync server request fails.
    ///
    /// Read more: [Sync Device Groups][1], section "Groups lifecycle".
    ///
    /// [1]: ../../../../../doc/sync_groups.md#groups-lifecycle
    pub async fn delete_group(&self, client: &Arc<Client>, group_id: GroupId) -> GroupServiceResult<()> {
        let keys = self.keyring.get(group_id).ok_or(GroupServiceError::NotFound)?;

        match client.join_group(keys).await {
            Ok(group_client) if Uuid::from(group_client.id()) == group_id.inner() => {
                match group_client.delete().await {
                    Ok(()) => info!(?group_id, "Deleted the sync device group on the sync server"),
                    // Another device has deleted the group concurrently.
                    Err(error) if has_status(&error, StatusCode::GONE) => {
                        debug!(?group_id, "The group is already deleted on the sync server");
                    }
                    Err(error) => return Err(GroupServiceError::Client(error)),
                }
            }
            // The group name and password belong to another group, so this group is not on the sync server.
            Ok(_) => debug!(?group_id, "The group is not registered on the sync server"),
            // The sync server does not know the group (never synchronized or already deleted).
            Err(error) if has_status(&error, StatusCode::UNAUTHORIZED) => {
                debug!(?group_id, "The group is not registered on the sync server");
            }
            Err(error) => return Err(GroupServiceError::Client(error)),
        }

        self.leave_group(group_id).await
    }
}

#[cfg(test)]
impl<D: Db> GroupService<D> {
    /// Returns `true` if the group keys are loaded.
    pub fn has_keys(&self, group_id: GroupId) -> bool {
        self.keyring.get(group_id).is_some()
    }

    /// Returns the stored group master key.
    pub async fn master_key(&self, group_id: GroupId) -> MasterKey {
        self.db.group_by_id(group_id).await.unwrap().master_key
    }
}

/// Derives the group master key from the group name and password.
///
/// The derivation is intentionally slow, so it runs outside of the async runtime threads.
async fn derive_master_key(name: String, password: Password) -> GroupServiceResult<MasterKey> {
    tauri::async_runtime::spawn_blocking(move || MasterKey::derive(&name, password.secret()))
        .await
        .map_err(|error| GroupServiceError::KeyDerivation(error.to_string()))
}
