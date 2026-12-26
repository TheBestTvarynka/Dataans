use std::sync::Arc;

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use rocket::tokio::task::spawn_blocking;
use secrecy::ExposeSecret;
use web_api_types::{AuthenticateGroup, AuthenticationKey, CreateGroup, GroupAccess, GroupId, GroupToken};

use crate::db::{DbError, GroupDb, NewGroup};
use crate::services::{FileSaver, TokenService};
use crate::{Error, Result};

/// Sync device groups service.
///
/// Read more: [Sync Device Groups][1].
///
/// [1]: ../../../../doc/sync_groups.md
pub struct GroupService<D, S> {
    db: Arc<D>,
    file_saver: Arc<S>,
    token_service: TokenService,
}

impl<D, S> GroupService<D, S> {
    pub fn new(db: Arc<D>, file_saver: Arc<S>, token_service: TokenService) -> Self {
        Self {
            db,
            file_saver,
            token_service,
        }
    }
}

impl<D: GroupDb, S: FileSaver> GroupService<D, S> {
    /// Registers a new group and issues its access token.
    #[instrument(err, skip(self))]
    pub async fn create(&self, group: CreateGroup) -> Result<GroupAccess> {
        let CreateGroup {
            id,
            name_hash,
            authentication_key,
        } = group;

        let key_hash = hash_key(authentication_key).await?;

        match self
            .db
            .create_group(&NewGroup {
                id: id.into(),
                name_hash: name_hash.into(),
                key_hash,
            })
            .await
        {
            Ok(()) => {}
            Err(DbError::GroupAlreadyExists) => {
                let is_deleted = self
                    .db
                    .group_by_id(id.into())
                    .await?
                    .is_some_and(|group| group.is_deleted);

                return Err(if is_deleted {
                    Error::Gone("group is deleted")
                } else {
                    Error::Conflict("group with the same id or name already exists")
                });
            }
            Err(err) => return Err(err.into()),
        }

        debug!(group_id = %id, "Group created");

        Ok(GroupAccess {
            id,
            token: self.token_service.issue(id)?,
        })
    }

    /// Checks the group authentication key and issues a new group access token.
    #[instrument(err, skip(self))]
    pub async fn authenticate(&self, credentials: AuthenticateGroup) -> Result<GroupAccess> {
        const INVALID_CREDENTIALS: Error = Error::Unauthorized("invalid group credentials");

        let AuthenticateGroup {
            name_hash,
            authentication_key,
        } = credentials;

        let Some(group) = self.db.group_by_name_hash(name_hash.as_ref()).await? else {
            return Err(INVALID_CREDENTIALS);
        };
        let key_hash = group
            .key_hash
            .ok_or(Error::Internal("active group does not have a key hash"))?;

        if !verify_key(authentication_key, key_hash).await? {
            return Err(INVALID_CREDENTIALS);
        }

        let id = group.id.into();

        Ok(GroupAccess {
            id,
            token: self.token_service.issue(id)?,
        })
    }

    /// Verifies the group access token and checks that the group is not deleted.
    ///
    /// Returns the group id from the token.
    pub async fn authorize(&self, token: &GroupToken) -> Result<GroupId> {
        let group_id = self.token_service.verify(token)?;

        match self.db.group_by_id(group_id.into()).await? {
            Some(group) if !group.is_deleted => Ok(group_id),
            Some(_) => Err(Error::Gone("group is deleted")),
            // The token is signed by this server, so the group must exist.
            None => Err(Error::Unauthorized("group does not exist")),
        }
    }

    /// Deletes the group with all its operations and files.
    ///
    /// The group row is kept so the group cannot be recreated from other devices' local history.
    #[instrument(err, skip(self))]
    pub async fn delete(&self, group_id: GroupId) -> Result<()> {
        // Files are removed first, so a failed deletion can be retried while the group is still active.
        self.file_saver.delete_group_files(group_id).await?;

        self.db.delete_group(group_id.into()).await?;

        Ok(())
    }
}

async fn hash_key(key: AuthenticationKey) -> Result<Vec<u8>> {
    // Argon2 hashing is CPU-intensive, so it must not block the async runtime.
    spawn_blocking(move || {
        let hash: PasswordHash = Argon2::default()
            .hash_password(key.expose_secret())
            .map_err(|_| Error::Internal("failed to hash the authentication key"))?;

        Ok(hash.to_string().into_bytes())
    })
    .await
    .map_err(|_| Error::Internal("authentication key hashing task failed"))?
}

async fn verify_key(key: AuthenticationKey, key_hash: Vec<u8>) -> Result<bool> {
    spawn_blocking(move || {
        let key_hash =
            String::from_utf8(key_hash).map_err(|_| Error::Internal("key hash is not a valid UTF-8 string"))?;
        let key_hash = PasswordHash::new(&key_hash).map_err(|_| Error::Internal("invalid key hash format"))?;

        Ok(Argon2::default()
            .verify_password(key.expose_secret(), &key_hash)
            .is_ok())
    })
    .await
    .map_err(|_| Error::Internal("authentication key verification task failed"))?
}
