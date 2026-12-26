use std::path::Path;
use std::sync::Arc;

use common::error::CommandError;
use common::note::FileId;
use common::space::{Avatar, CreateSpaceOwned, DeleteSpace, Id as SpaceId, OwnedSpace, UpdateSpace, sort_spaces};
use common::{CreationDate, DEFAULT_SPACE_AVATAR_ID, DEFAULT_SPACE_AVATAR_PATH};
use futures::future::try_join_all;
use futures::try_join;
use thiserror::Error;
use time::OffsetDateTime;

use crate::dataans::DataansError;
use crate::dataans::db::model::{File as FileModel, Space as SpaceModel};
use crate::dataans::db::{Db, DbError};
use crate::dataans::service::remove_files;

#[derive(Debug, Error)]
pub enum SpaceServiceError {
    #[error(transparent)]
    DbError(DbError),

    #[error("not found")]
    NotFound,

    #[error("sync device group not found")]
    GroupNotFound,

    #[error("space avatar file must belong to the space")]
    InvalidAvatar,
}

impl From<DbError> for SpaceServiceError {
    fn from(err: DbError) -> Self {
        if let DbError::SqlxError(sqlx::Error::RowNotFound) = err {
            Self::NotFound
        } else {
            Self::DbError(err)
        }
    }
}

impl From<SpaceServiceError> for CommandError {
    fn from(error: SpaceServiceError) -> Self {
        DataansError::SpaceService(error).into()
    }
}

type SpaceServiceResult<T> = Result<T, SpaceServiceError>;

pub struct SpaceService<D> {
    db: Arc<D>,
    files_path: Arc<Path>,
}

impl<D: Db> SpaceService<D> {
    pub fn new(db: Arc<D>, files_path: Arc<Path>) -> Self {
        Self { db, files_path }
    }

    /// Creates a new space with the default avatar.
    pub async fn create_space(&self, space: CreateSpaceOwned) -> SpaceServiceResult<OwnedSpace> {
        let CreateSpaceOwned { id, name, group_id } = space;

        match self.db.group_by_id(group_id).await {
            Ok(_) => {}
            Err(DbError::SqlxError(sqlx::Error::RowNotFound)) => return Err(SpaceServiceError::GroupNotFound),
            Err(err) => return Err(err.into()),
        }

        let created_at = OffsetDateTime::now_utc();

        self.db
            .create_space(&SpaceModel::new(
                id.inner(),
                group_id.inner(),
                name.clone().into(),
                None,
                created_at,
                created_at,
            ))
            .await?;

        // The operation time is used as the space creation time.
        self.space_by_id(id).await
    }

    /// Updates the space name.
    ///
    /// The space avatar is set by [SpaceService::set_space_avatar].
    /// Nothing is changed if the name is the same.
    pub async fn update_space(&self, space_data: UpdateSpace<'static>) -> SpaceServiceResult<OwnedSpace> {
        let UpdateSpace { id: space_id, name } = space_data;

        let space = self.db.space_by_id(space_id).await?;

        let name = String::from(name);
        if space.name != name {
            self.db
                .update_space(&SpaceModel {
                    name,
                    updated_at: OffsetDateTime::now_utc(),
                    ..space
                })
                .await?;
        }

        self.space_by_id(space_id).await
    }

    /// Sets the space avatar.
    ///
    /// `None` avatar id means the default avatar. The avatar file must belong to the space.
    /// Nothing is changed if the avatar is the same.
    pub async fn set_space_avatar(
        &self,
        space_id: SpaceId,
        avatar_id: Option<FileId>,
    ) -> SpaceServiceResult<OwnedSpace> {
        let space = self.db.space_by_id(space_id).await?;

        if let Some(avatar_id) = avatar_id {
            let file = match self.db.file_by_id(avatar_id).await {
                Ok(file) => file,
                Err(DbError::SqlxError(sqlx::Error::RowNotFound)) => return Err(SpaceServiceError::InvalidAvatar),
                Err(err) => return Err(err.into()),
            };

            if file.space_id != space.id {
                return Err(SpaceServiceError::InvalidAvatar);
            }
        }

        if space.avatar_id != avatar_id.map(|avatar_id| avatar_id.inner()) {
            self.db.set_space_avatar(space_id, avatar_id).await?;
        }

        self.space_by_id(space_id).await
    }

    pub async fn delete_space(&self, id: DeleteSpace) -> SpaceServiceResult<()> {
        let DeleteSpace { id } = id;

        Ok(self.db.remove_space(id).await?)
    }

    /// Purges the space: wipes out the space, all its notes and files, and all their operations.
    ///
    /// Read more: [Sync Device Groups][1], section "Purging".
    ///
    /// [1]: ../../../../../doc/sync_groups.md#purging
    pub async fn purge_space(&self, space_id: SpaceId) -> SpaceServiceResult<()> {
        let purged = self.db.purge_space(space_id).await?;

        remove_files(&self.files_path, purged.files.iter().map(|file| file.path.as_str()));

        Ok(())
    }

    pub async fn map_model_space_to_space(
        space: SpaceModel,
        newest_note: CreationDate,
        db: &D,
    ) -> SpaceServiceResult<OwnedSpace> {
        let SpaceModel {
            id,
            group_id,
            name,
            avatar_id,
            created_at,
            updated_at,
            is_deleted: _,
        } = space;

        let avatar = match avatar_id {
            Some(avatar_id) => {
                let FileModel {
                    id: avatar_id,
                    space_id: _,
                    name: _,
                    path: avatar_path,
                    created_at: _,
                    updated_at: _,
                    is_deleted: _,
                    is_uploaded: _,
                } = db.file_by_id(avatar_id.into()).await?;

                Avatar::new(avatar_id.into(), avatar_path)
            }
            None => default_avatar(),
        };

        Ok(OwnedSpace {
            id: id.into(),
            group_id: group_id.into(),
            name: name.into(),
            avatar,
            created_at: created_at.into(),
            updated_at: updated_at.into(),
            newest_note,
        })
    }

    /// Returns all spaces.
    ///
    /// INVARIANT: Spaces are sorted by [sort_spaces].
    pub async fn spaces(&self) -> SpaceServiceResult<Vec<OwnedSpace>> {
        let (spaces, newest_notes) = try_join!(self.db.spaces(), self.db.spaces_newest_note())?;

        let mut spaces = try_join_all(spaces.into_iter().map(|space| {
            // A space created between the two queries is not in `newest_notes`, but then it has no notes yet.
            let newest_note = newest_notes
                .get(&SpaceId::from(space.id))
                .copied()
                .unwrap_or(space.created_at);
            Self::map_model_space_to_space(space, newest_note.into(), &*self.db)
        }))
        .await?;
        sort_spaces(&mut spaces);

        Ok(spaces)
    }

    pub async fn space_by_id(&self, space_id: SpaceId) -> SpaceServiceResult<OwnedSpace> {
        let (space, newest_note) = try_join!(self.db.space_by_id(space_id), self.db.space_newest_note(space_id))?;

        Self::map_model_space_to_space(space, newest_note.into(), &*self.db).await
    }
}

/// The default space avatar.
///
/// The default avatar is not a file: it is a bundled image.
fn default_avatar() -> Avatar<'static> {
    Avatar::new(DEFAULT_SPACE_AVATAR_ID.into(), DEFAULT_SPACE_AVATAR_PATH)
}
