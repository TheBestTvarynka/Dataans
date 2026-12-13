use std::collections::HashSet;

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::model::*;
use super::{DbError, GroupDb, OperationsDb};

pub struct PostgresDb {
    pool: PgPool,
}

impl PostgresDb {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// Locks the group row until the end of the transaction and checks that the group is not deleted.
///
/// A shared lock is enough for operations modification: it only prevents concurrent group deletion.
async fn lock_active_group(connection: &mut PgConnection, group_id: Uuid) -> Result<(), DbError> {
    let is_deleted = sqlx::query_scalar!("select is_deleted from groups where id = $1 for share", group_id)
        .fetch_one(&mut *connection)
        .await?;

    if is_deleted {
        return Err(DbError::GroupDeleted);
    }

    Ok(())
}

impl GroupDb for PostgresDb {
    async fn create_group(&self, group: &NewGroup) -> Result<(), DbError> {
        let NewGroup {
            id,
            name_hash,
            key_hash,
        } = group;

        sqlx::query!(
            "insert into groups (id, name_hash, key_hash, is_deleted) values ($1, $2, $3, false)",
            id,
            name_hash,
            key_hash
        )
        .execute(&self.pool)
        .await
        .map_err(|err| match err {
            sqlx::Error::Database(ref db_err) if db_err.is_unique_violation() => DbError::GroupAlreadyExists,
            err => DbError::SqlxError(err),
        })?;

        Ok(())
    }

    async fn group_by_id(&self, group_id: Uuid) -> Result<Option<Group>, DbError> {
        let group = sqlx::query_as!(
            Group,
            "select id, name_hash, key_hash, is_deleted from groups where id = $1",
            group_id
        )
        .fetch_optional(&self.pool)
        .await?;

        Ok(group)
    }

    async fn group_by_name_hash(&self, name_hash: &[u8]) -> Result<Option<Group>, DbError> {
        let group = sqlx::query_as!(
            Group,
            "select id, name_hash, key_hash, is_deleted from groups where name_hash = $1 and not is_deleted",
            name_hash
        )
        .fetch_optional(&self.pool)
        .await?;

        Ok(group)
    }

    async fn delete_group(&self, group_id: Uuid) -> Result<(), DbError> {
        let mut transaction = self.pool.begin().await?;

        // The exclusive lock waits for all in-progress operations uploading and purging in this group.
        let is_deleted = sqlx::query_scalar!("select is_deleted from groups where id = $1 for update", group_id)
            .fetch_one(&mut *transaction)
            .await?;

        if is_deleted {
            return Err(DbError::GroupDeleted);
        }

        let deleted_operations = sqlx::query!("delete from operation where group_id = $1", group_id)
            .execute(&mut *transaction)
            .await?
            .rows_affected();

        sqlx::query!(
            "update groups set is_deleted = true, name_hash = null, key_hash = null where id = $1",
            group_id
        )
        .execute(&mut *transaction)
        .await?;

        transaction.commit().await?;

        debug!(%group_id, deleted_operations, "Group deleted");

        Ok(())
    }
}

impl OperationsDb for PostgresDb {
    async fn checksums(&self, group_id: Uuid) -> Result<Vec<Vec<u8>>, DbError> {
        let checksums = sqlx::query_scalar!(
            "select checksum from operation where group_id = $1 order by created_at",
            group_id
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(checksums)
    }

    async fn operations(&self, group_id: Uuid, operations_to_skip: usize) -> Result<Vec<Operation>, DbError> {
        let operations = sqlx::query_as!(
            Operation,
            "select id, group_id, created_at, data, checksum from operation where group_id = $1 order by created_at offset $2",
            group_id,
            i64::try_from(operations_to_skip).expect("usize -> i64 conversion should not fail"),
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(operations)
    }

    async fn add_operations(&self, group_id: Uuid, operations: &[Operation]) -> Result<(), DbError> {
        let mut transaction = self.pool.begin().await?;

        lock_active_group(&mut transaction, group_id).await?;

        // TODO: replace with `join_all`.
        for operation in operations {
            let Operation {
                id,
                group_id: operation_group_id,
                created_at,
                data,
                checksum,
            } = operation;

            if *operation_group_id != group_id {
                return Err(DbError::InvalidOperation("operation belongs to another group"));
            }

            let existing_operation = sqlx::query!("select group_id, checksum from operation where id = $1", id)
                .fetch_optional(&mut *transaction)
                .await?;

            if let Some(existing_operation) = existing_operation {
                warn!(operation_id = %id, "Operation reuploading detected. It is allowed but unwanted behaviour");

                if existing_operation.group_id != group_id {
                    error!(operation_id = %id, %group_id, existing_group_id = %existing_operation.group_id, "Operation already exists in another group");

                    return Err(DbError::InvalidOperation(
                        "operation with the same id already exists in another group",
                    ));
                }

                if existing_operation.checksum != *checksum {
                    error!(
                        operation_id = %id,
                        ?checksum,
                        existing_checksum = ?existing_operation.checksum,
                        "Provided operation checksum does not match existing operation checksum"
                    );

                    return Err(DbError::InvalidOperation(
                        "operation with the same id but different checksum already exists",
                    ));
                }
            } else {
                sqlx::query!(
                    "insert into operation (id, group_id, created_at, data, checksum) values ($1, $2, $3, $4, $5)",
                    id,
                    group_id,
                    created_at,
                    data.as_deref(),
                    checksum
                )
                .execute(&mut *transaction)
                .await?;
            }
        }

        transaction.commit().await?;

        Ok(())
    }

    async fn purge_operations(&self, group_id: Uuid, operation_ids: &[Uuid]) -> Result<(), DbError> {
        let operation_ids = operation_ids
            .iter()
            .copied()
            .collect::<HashSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();

        let mut transaction = self.pool.begin().await?;

        lock_active_group(&mut transaction, group_id).await?;

        let purged_operations = sqlx::query!(
            "update operation set data = null where group_id = $1 and id = any($2)",
            group_id,
            &operation_ids
        )
        .execute(&mut *transaction)
        .await?
        .rows_affected();

        if purged_operations != u64::try_from(operation_ids.len()).expect("usize -> u64 conversion should not fail") {
            // The transaction is rolled back on drop.
            return Err(DbError::InvalidOperation("operation does not exist in the group"));
        }

        transaction.commit().await?;

        Ok(())
    }
}
