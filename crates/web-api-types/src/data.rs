use derive_more::{AsRef, From, Into};
use serde::{Deserialize, Serialize};

use crate::{CreationDate, GroupId, OperationChecksumValue, OperationData, OperationId};

/// Operation that belongs to a sync device group.
///
/// A purged operation does not have a body.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Operation {
    pub id: OperationId,
    pub group_id: GroupId,
    pub created_at: CreationDate,
    pub data: Option<OperationData>,
    pub checksum: OperationChecksumValue,
}

/// Operations purging request.
///
/// All operations must belong to the group from the request path.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurgeOperations {
    pub operation_ids: Vec<OperationId>,
}

#[derive(Debug, Serialize, Deserialize, AsRef, From, Into)]
pub struct BlockChecksum(pub Vec<u8>);

#[derive(Debug, Serialize, Deserialize, AsRef, From, Into)]
pub struct Blocks(pub Vec<BlockChecksum>);
