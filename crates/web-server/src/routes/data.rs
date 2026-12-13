use rocket::serde::json::Json;
use rocket::{State, get, post};
use web_api_types::{Blocks, GroupId, Operation, PurgeOperations, Result};

use crate::WebServerState;
use crate::routes::{ClientVersion, GroupContext, UserContext};

#[get("/<group_id>/block?<items_per_block>")]
pub async fn blocks(
    _u: UserContext,
    _v: ClientVersion,
    group: GroupContext,
    server: &State<WebServerState>,
    group_id: GroupId,
    items_per_block: usize,
) -> Result<Json<Blocks>> {
    let group_id = group.authorize(group_id)?;

    Ok(Json(server.data_service.blocks(group_id, items_per_block).await?))
}

#[get("/<group_id>/operation?<operations_to_skip>")]
pub async fn operations(
    _u: UserContext,
    _v: ClientVersion,
    group: GroupContext,
    server: &State<WebServerState>,
    group_id: GroupId,
    operations_to_skip: usize,
) -> Result<Json<Vec<Operation>>> {
    let group_id = group.authorize(group_id)?;

    Ok(Json(
        server.data_service.operations(group_id, operations_to_skip).await?,
    ))
}

/// Uploads group operations.
///
/// Every operation must belong to the group from the request path.
#[post("/<group_id>/operation", data = "<data>")]
pub async fn add_operations(
    _u: UserContext,
    _v: ClientVersion,
    group: GroupContext,
    server: &State<WebServerState>,
    group_id: GroupId,
    data: Json<Vec<Operation>>,
) -> Result<()> {
    let group_id = group.authorize(group_id)?;

    Ok(server.data_service.add_operations(group_id, data.into_inner()).await?)
}

/// Wipes out bodies of the group operations.
#[post("/<group_id>/operation/purge", data = "<data>")]
pub async fn purge_operations(
    _u: UserContext,
    _v: ClientVersion,
    group: GroupContext,
    server: &State<WebServerState>,
    group_id: GroupId,
    data: Json<PurgeOperations>,
) -> Result<()> {
    let group_id = group.authorize(group_id)?;

    Ok(server
        .data_service
        .purge_operations(group_id, data.into_inner().operation_ids)
        .await?)
}
