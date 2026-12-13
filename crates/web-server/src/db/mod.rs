mod model;
mod postgres;

pub use model::*;
pub use postgres::PostgresDb;
use thiserror::Error;
use uuid::Uuid;

#[derive(Error, Debug)]
pub enum DbError {
    #[error("sqlx error: {0}")]
    SqlxError(#[from] sqlx::Error),

    #[error("invalid operation: {0}")]
    InvalidOperation(&'static str),

    #[error("group with the same id or name hash already exists")]
    GroupAlreadyExists,

    #[error("group is deleted")]
    GroupDeleted,
}

/// Sync device groups database interface.
pub trait GroupDb: Send + Sync {
    /// Creates a new group.
    ///
    /// Returns [DbError::GroupAlreadyExists] if a group with the same id or name hash already exists (including deleted groups).
    async fn create_group(&self, group: &NewGroup) -> Result<(), DbError>;
    /// Returns the group by its id, including deleted groups.
    async fn group_by_id(&self, group_id: Uuid) -> Result<Option<Group>, DbError>;
    /// Returns the active (not deleted) group by its name hash.
    async fn group_by_name_hash(&self, name_hash: &[u8]) -> Result<Option<Group>, DbError>;
    /// Deletes the group.
    ///
    /// The group row is kept, but its name hash and key hash are wiped out, so the group can never be recreated.
    /// All group operations are removed.
    async fn delete_group(&self, group_id: Uuid) -> Result<(), DbError>;
}

/// Operations database interface.
pub trait OperationsDb: Send + Sync {
    /// Returns group operations checksums ordered by creation time.
    async fn checksums(&self, group_id: Uuid) -> Result<Vec<Vec<u8>>, DbError>;
    /// Returns a list of group operations, skipping the first `operations_to_skip` operations.
    ///
    /// The resulting operations are ordered by creation time.
    async fn operations(&self, group_id: Uuid, operations_to_skip: usize) -> Result<Vec<Operation>, DbError>;
    /// Adds operations to the group.
    ///
    /// Already existing operations are skipped when their checksums match.
    async fn add_operations(&self, group_id: Uuid, operations: &[Operation]) -> Result<(), DbError>;
    /// Wipes out bodies of the group operations.
    ///
    /// Operation ids, checksums, and creation times are kept.
    /// Fails without changes if at least one operation does not exist in the group.
    async fn purge_operations(&self, group_id: Uuid, operation_ids: &[Uuid]) -> Result<(), DbError>;
}
