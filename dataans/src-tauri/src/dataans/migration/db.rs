//! Database layer of the legacy data migration.

use std::collections::{HashMap, HashSet};

use common::group::{Id as GroupId, Name as GroupName};
use common::migration::LegacySpaceAction;
use common::note::FileId;
use common::space::Id as SpaceId;
use dataans_crypto::legacy::LegacyEncryptionKey;
use dataans_crypto::secrecy::ExposeSecret;
use dataans_crypto::secrecy::zeroize::Zeroizing;
use sqlx::{FromRow, SqlitePool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::model::{File, LegacyData, OperationRecord, Space};
use crate::dataans::db::DbError;

/// The migrated file that does not exist on this device.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct MissingFile {
    /// The legacy file id.
    #[sqlx(try_from = "Uuid")]
    pub id: FileId,
    /// The new file path.
    pub path: String,
}

/// Reads legacy tables and stores the migration state.
pub struct MigrationDb {
    pool: SqlitePool,
}

impl MigrationDb {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// Returns `true` if legacy tables exist and are not empty.
    pub async fn has_legacy_data(&self) -> Result<bool, DbError> {
        let (has_tables,): (bool,) = sqlx::query_as(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'legacy_spaces')",
        )
        .fetch_one(&self.pool)
        .await?;
        if !has_tables {
            return Ok(false);
        }

        let (has_data,): (bool,) =
            sqlx::query_as("SELECT EXISTS(SELECT 1 FROM legacy_spaces) OR EXISTS(SELECT 1 FROM legacy_files)")
                .fetch_one(&self.pool)
                .await?;

        Ok(has_data)
    }

    /// Loads all legacy data needed for the migration.
    pub async fn legacy_data(&self) -> Result<LegacyData, DbError> {
        let mut transaction = self.pool.begin().await?;

        let spaces: Vec<Space> =
            sqlx::query_as("SELECT id, name, avatar_id, created_at, updated_at, is_deleted FROM legacy_spaces")
                .fetch_all(&mut *transaction)
                .await?;
        let files: Vec<File> =
            sqlx::query_as("SELECT id, name, path, created_at, updated_at, is_deleted FROM legacy_files")
                .fetch_all(&mut *transaction)
                .await?;
        let operations: Vec<(Uuid, OffsetDateTime, String)> =
            sqlx::query_as("SELECT id, created_at, operation FROM legacy_operations")
                .fetch_all(&mut *transaction)
                .await?;

        let mut operations = operations
            .into_iter()
            .map(|(id, created_at, operation)| {
                Ok(OperationRecord {
                    id,
                    created_at,
                    operation: serde_json::from_str(&operation)?,
                })
            })
            .collect::<Result<Vec<_>, DbError>>()?;
        operations.sort_by_key(|operation| (operation.created_at, operation.id));

        Ok(LegacyData {
            spaces: spaces.into_iter().map(|space| (space.id, space)).collect(),
            files: files.into_iter().map(|file| (file.id, file)).collect(),
            operations,
        })
    }

    /// Returns names of all legacy spaces.
    pub async fn space_names(&self) -> Result<HashMap<SpaceId, String>, DbError> {
        let names: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, name FROM legacy_spaces")
            .fetch_all(&self.pool)
            .await?;

        Ok(names.into_iter().map(|(id, name)| (id.into(), name)).collect())
    }

    /// Returns the amount of non-deleted notes in every legacy space. Empty spaces are skipped.
    pub async fn notes_count(&self) -> Result<HashMap<SpaceId, usize>, DbError> {
        let notes: Vec<(Uuid, i64)> =
            sqlx::query_as("SELECT space_id, COUNT(*) FROM legacy_notes WHERE is_deleted = FALSE GROUP BY space_id")
                .fetch_all(&self.pool)
                .await?;

        Ok(notes
            .into_iter()
            .map(|(space_id, notes)| (space_id.into(), usize::try_from(notes).unwrap_or_default()))
            .collect())
    }

    /// Returns groups of legacy spaces that already exist in the new tables.
    pub async fn existing_spaces(&self) -> Result<HashMap<SpaceId, GroupId>, DbError> {
        let spaces: Vec<(Uuid, Uuid)> =
            sqlx::query_as("SELECT id, group_id FROM spaces WHERE id IN (SELECT id FROM legacy_spaces)")
                .fetch_all(&self.pool)
                .await?;

        Ok(spaces
            .into_iter()
            .map(|(space_id, group_id)| (space_id.into(), group_id.into()))
            .collect())
    }

    pub async fn group_names(&self) -> Result<HashMap<GroupId, GroupName>, DbError> {
        let names: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, name FROM groups")
            .fetch_all(&self.pool)
            .await?;

        Ok(names.into_iter().map(|(id, name)| (id.into(), name.into())).collect())
    }

    /// Returns paths of all files in groups.
    pub async fn file_paths(&self) -> Result<HashSet<String>, DbError> {
        let paths: Vec<(String,)> = sqlx::query_as("SELECT path FROM files").fetch_all(&self.pool).await?;

        Ok(paths.into_iter().map(|(path,)| path).collect())
    }

    /// Returns chosen actions. Spaces without an action are skipped.
    pub async fn actions(&self) -> Result<HashMap<SpaceId, LegacySpaceAction>, DbError> {
        let actions: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as("SELECT space_id, group_id FROM legacy_space_actions")
            .fetch_all(&self.pool)
            .await?;

        Ok(actions
            .into_iter()
            .map(|(space_id, group_id)| {
                let action = match group_id {
                    Some(group_id) => LegacySpaceAction::MoveToGroup(group_id.into()),
                    None => LegacySpaceAction::Delete,
                };

                (space_id.into(), action)
            })
            .collect())
    }

    /// Sets the action for all given spaces. `None` clears it.
    pub async fn set_actions(&self, space_ids: &[SpaceId], action: Option<LegacySpaceAction>) -> Result<(), DbError> {
        let mut transaction = self.pool.begin().await?;

        for space_id in space_ids {
            let query = match action {
                Some(action) => {
                    let group_id = match action {
                        LegacySpaceAction::MoveToGroup(group_id) => Some(group_id.inner()),
                        LegacySpaceAction::Delete => None,
                    };

                    sqlx::query("INSERT OR REPLACE INTO legacy_space_actions (space_id, group_id) VALUES (?1, ?2)")
                        .bind(space_id.inner())
                        .bind(group_id)
                }
                None => sqlx::query("DELETE FROM legacy_space_actions WHERE space_id = ?1").bind(space_id.inner()),
            };
            query.execute(&mut *transaction).await?;
        }

        transaction.commit().await?;

        Ok(())
    }

    pub async fn is_started(&self) -> Result<bool, DbError> {
        let (is_started,): (bool,) = sqlx::query_as("SELECT is_started FROM legacy_migration")
            .fetch_one(&self.pool)
            .await?;

        Ok(is_started)
    }

    pub async fn set_started(&self) -> Result<(), DbError> {
        sqlx::query("UPDATE legacy_migration SET is_started = TRUE")
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    /// Writes the copy of the database to the `path`. The file must not exist.
    pub async fn back_up(&self, path: &str) -> Result<(), DbError> {
        sqlx::query("VACUUM INTO ?1").bind(path).execute(&self.pool).await?;

        Ok(())
    }

    /// Drops legacy tables and remembers what is left to do on the sync server.
    ///
    /// `server_files` must be deleted from the sync server, and `missing_files` must be downloaded from it before that.
    pub async fn finish(&self, server_files: &[FileId], missing_files: &[MissingFile]) -> Result<(), DbError> {
        let mut transaction = self.pool.begin().await?;

        for id in server_files {
            sqlx::query("INSERT OR IGNORE INTO legacy_server_files (id) VALUES (?1)")
                .bind(id.inner())
                .execute(&mut *transaction)
                .await?;
        }
        for MissingFile { id, path } in missing_files {
            sqlx::query("INSERT OR IGNORE INTO legacy_missing_files (id, path) VALUES (?1, ?2)")
                .bind(id.inner())
                .bind(path)
                .execute(&mut *transaction)
                .await?;
        }

        // Legacy tables reference each other, so dependent tables are dropped first.
        sqlx::raw_sql(
            "DROP TABLE legacy_notes_files;
            DROP TABLE legacy_notes;
            DROP TABLE legacy_spaces;
            DROP TABLE legacy_files;
            DROP TABLE legacy_operations;
            DELETE FROM legacy_space_actions;",
        )
        .execute(&mut *transaction)
        .await?;
        if missing_files.is_empty() {
            sqlx::query(FORGET_KEY).execute(&mut *transaction).await?;
        }

        transaction.commit().await?;

        Ok(())
    }

    /// Saves the legacy encryption key if it is not saved yet.
    pub async fn save_key(&self, key: &LegacyEncryptionKey) -> Result<(), DbError> {
        sqlx::query("UPDATE legacy_migration SET secret_key = ?1 WHERE secret_key IS NULL")
            .bind(key.expose_secret().as_slice())
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    pub async fn key(&self) -> Result<Option<LegacyEncryptionKey>, DbError> {
        let (key,): (Option<Vec<u8>>,) = sqlx::query_as("SELECT secret_key FROM legacy_migration")
            .fetch_one(&self.pool)
            .await?;

        let key = key
            .map(Zeroizing::new)
            .map(|key| LegacyEncryptionKey::from_slice(&key))
            .transpose()
            .map_err(|error| sqlx::Error::ColumnDecode {
                index: "secret_key".to_owned(),
                source: Box::new(error),
            })?;

        Ok(key)
    }

    pub async fn forget_key(&self) -> Result<(), DbError> {
        sqlx::query(FORGET_KEY).execute(&self.pool).await?;

        Ok(())
    }

    pub async fn missing_files(&self) -> Result<Vec<MissingFile>, DbError> {
        let files = sqlx::query_as("SELECT id, path FROM legacy_missing_files")
            .fetch_all(&self.pool)
            .await?;

        Ok(files)
    }

    /// Forgets missing files that do not exist in groups anymore.
    pub async fn forget_removed_missing_files(&self) -> Result<(), DbError> {
        sqlx::query(
            "DELETE FROM legacy_missing_files WHERE path NOT IN (SELECT path FROM files WHERE is_deleted = FALSE)",
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    pub async fn remove_missing_file(&self, file: &MissingFile) -> Result<(), DbError> {
        sqlx::query("DELETE FROM legacy_missing_files WHERE id = ?1 AND path = ?2")
            .bind(file.id.inner())
            .bind(&file.path)
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    /// Returns legacy files that are not needed on the sync server anymore.
    ///
    /// Files that are not downloaded or not uploaded to their groups yet are skipped.
    pub async fn server_files_to_delete(&self) -> Result<Vec<FileId>, DbError> {
        let files: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM legacy_server_files
            WHERE id NOT IN (SELECT id FROM legacy_missing_files)
                AND id NOT IN (SELECT id FROM files WHERE is_deleted = FALSE AND is_uploaded = FALSE)",
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(files.into_iter().map(|(id,)| id.into()).collect())
    }

    pub async fn remove_server_file(&self, id: FileId) -> Result<(), DbError> {
        sqlx::query("DELETE FROM legacy_server_files WHERE id = ?1")
            .bind(id.inner())
            .execute(&self.pool)
            .await?;

        Ok(())
    }
}

const FORGET_KEY: &str = "UPDATE legacy_migration SET secret_key = NULL";
