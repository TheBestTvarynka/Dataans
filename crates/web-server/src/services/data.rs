use std::num::NonZeroUsize;
use std::sync::Arc;

use sha2::{Digest, Sha256};
use uuid::Uuid;
use web_api_types::{BlockChecksum, Blocks, GroupId, Operation, OperationId};

use crate::Result;
use crate::db::{Operation as OperationModel, OperationsDb};

pub struct Data<D> {
    db: Arc<D>,
}

impl<D> Data<D> {
    pub fn new(db: Arc<D>) -> Self {
        Self { db }
    }
}

impl<D: OperationsDb> Data<D> {
    pub async fn blocks(&self, group_id: GroupId, items_per_block: NonZeroUsize) -> Result<Blocks> {
        let checksums = self.db.checksums(group_id.into()).await?;

        let blocks = checksums
            .chunks(items_per_block.get())
            .map(|checksums| {
                let mut hasher = Sha256::new();

                for checksum in checksums {
                    hasher.update(checksum);
                }

                BlockChecksum::from(hasher.finalize().to_vec())
            })
            .collect::<Vec<_>>();

        Ok(Blocks::from(blocks))
    }

    pub async fn operations(&self, group_id: GroupId, operations_to_skip: usize) -> Result<Vec<Operation>> {
        let operations = self.db.operations(group_id.into(), operations_to_skip).await?;

        Ok(operations
            .into_iter()
            .map(|operation| Operation {
                id: operation.id.into(),
                group_id: operation.group_id.into(),
                created_at: operation.created_at.into(),
                data: operation.data.map(Into::into),
                checksum: operation.checksum.into(),
            })
            .collect())
    }

    pub async fn add_operations(&self, group_id: GroupId, operations: Vec<Operation>) -> Result<()> {
        let operations_models: Vec<OperationModel> = operations
            .into_iter()
            .map(|operation| OperationModel {
                id: operation.id.into(),
                group_id: operation.group_id.into(),
                created_at: operation.created_at.into(),
                data: operation.data.map(Into::into),
                checksum: operation.checksum.into(),
            })
            .collect();

        self.db.add_operations(group_id.into(), &operations_models).await?;

        Ok(())
    }

    /// Wipes out bodies of the group operations.
    ///
    /// Read more: [Sync Device Groups][1], section "Purging".
    ///
    /// [1]: ../../../../doc/sync_groups.md#purging
    pub async fn purge_operations(&self, group_id: GroupId, operation_ids: Vec<OperationId>) -> Result<()> {
        let operation_ids = operation_ids.into_iter().map(Uuid::from).collect::<Vec<_>>();

        self.db.purge_operations(group_id.into(), &operation_ids).await?;

        Ok(())
    }
}
