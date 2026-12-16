use std::path::Path;
use std::sync::Arc;

use common::error::CommandError;
use common::group::{CreateGroup, Group, Id as GroupId, Name, Password};
use dataans_crypto::MasterKey;
use dataans_crypto::secrecy::ExposeSecret;
use thiserror::Error;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::dataans::DataansError;
use crate::dataans::db::model::Group as GroupModel;
use crate::dataans::db::{Db, DbError};
use crate::dataans::keyring::Keyring;
use crate::dataans::service::remove_files;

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

        Ok(groups.into_iter().map(map_group).collect())
    }

    /// Creates a new group.
    ///
    /// The group password is not stored: the group master key is derived from it and stored instead.
    pub async fn create_group(&self, group: CreateGroup) -> GroupServiceResult<Group> {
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

        self.add_group(name, master_key).await
    }

    /// Adds the group with the already derived master key.
    pub(crate) async fn add_group(&self, name: String, master_key: MasterKey) -> GroupServiceResult<Group> {
        let group = GroupModel {
            id: Uuid::new_v4(),
            name,
            master_key,
            created_at: OffsetDateTime::now_utc(),
        };

        self.db.create_group(&group).await?;
        self.keyring.add(group.id.into(), &group.name, &group.master_key);

        info!(group_id = ?group.id, "Created a new sync device group");

        Ok(map_group(group))
    }

    /// Removes the group and all its data locally.
    ///
    /// The device leaves the group: the group data on the sync server is not changed.
    pub async fn delete_group(&self, group_id: GroupId) -> GroupServiceResult<()> {
        let files = self.db.remove_group(group_id).await?;
        self.keyring.remove(group_id);

        remove_files(&self.files_path, files.iter().map(String::as_str));

        info!(?group_id, "Removed the sync device group locally");

        Ok(())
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

fn map_group(group: GroupModel) -> Group {
    let GroupModel {
        id,
        name,
        master_key: _,
        created_at,
    } = group;

    Group {
        id: id.into(),
        name: Name::from(name),
        created_at: created_at.into(),
    }
}
