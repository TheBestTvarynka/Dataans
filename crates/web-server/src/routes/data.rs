use std::num::NonZeroUsize;

use rocket::serde::json::Json;
use rocket::{State, get, post};
use web_api_types::{Blocks, Operation, PurgeOperations, Result};

use crate::routes::{ClientVersion, GroupContext, UserContext};
use crate::{Error, WebServerState};

#[get("/block?<items_per_block>")]
pub async fn blocks(
    _u: UserContext,
    _v: ClientVersion,
    group: GroupContext,
    server: &State<WebServerState>,
    items_per_block: usize,
) -> Result<Json<Blocks>> {
    let items_per_block = NonZeroUsize::new(items_per_block).ok_or(Error::InvalidData("items per block"))?;

    Ok(Json(
        server
            .data_service
            .blocks(group.group_id.into(), items_per_block)
            .await?,
    ))
}

#[get("/operation?<operations_to_skip>")]
pub async fn operations(
    _u: UserContext,
    _v: ClientVersion,
    group: GroupContext,
    server: &State<WebServerState>,
    operations_to_skip: usize,
) -> Result<Json<Vec<Operation>>> {
    Ok(Json(
        server
            .data_service
            .operations(group.group_id.into(), operations_to_skip)
            .await?,
    ))
}

/// Uploads operations to the token's group.
///
/// Every operation must belong to the token's group.
#[post("/operation", data = "<data>")]
pub async fn add_operations(
    _u: UserContext,
    _v: ClientVersion,
    group: GroupContext,
    server: &State<WebServerState>,
    data: Json<Vec<Operation>>,
) -> Result<()> {
    Ok(server
        .data_service
        .add_operations(group.group_id.into(), data.into_inner())
        .await?)
}

/// Wipes out bodies of the token's group operations.
#[post("/operation/purge", data = "<data>")]
pub async fn purge_operations(
    _u: UserContext,
    _v: ClientVersion,
    group: GroupContext,
    server: &State<WebServerState>,
    data: Json<PurgeOperations>,
) -> Result<()> {
    Ok(server
        .data_service
        .purge_operations(group.group_id.into(), data.into_inner().operation_ids)
        .await?)
}
