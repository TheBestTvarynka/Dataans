use rocket::serde::json::Json;
use rocket::{State, delete, post};
use web_api_types::{AuthenticateGroup, CreateGroup, GroupAccess, GroupId, Result};

use crate::WebServerState;
use crate::routes::{ClientVersion, GroupContext, UserContext};

/// Registers a new group and returns its access token.
#[post("/", data = "<data>")]
pub async fn create_group(
    _u: UserContext,
    _v: ClientVersion,
    server: &State<WebServerState>,
    data: Json<CreateGroup>,
) -> Result<Json<GroupAccess>> {
    Ok(Json(server.group_service.create(data.into_inner()).await?))
}

/// Issues a new group access token in exchange for valid group credentials.
#[post("/auth", data = "<data>")]
pub async fn authenticate_group(
    _u: UserContext,
    _v: ClientVersion,
    server: &State<WebServerState>,
    data: Json<AuthenticateGroup>,
) -> Result<Json<GroupAccess>> {
    Ok(Json(server.group_service.authenticate(data.into_inner()).await?))
}

/// Deletes the group with all its operations and files.
#[delete("/<group_id>")]
pub async fn delete_group(
    _u: UserContext,
    _v: ClientVersion,
    group: GroupContext,
    server: &State<WebServerState>,
    group_id: GroupId,
) -> Result<()> {
    let group_id = group.authorize(group_id)?;

    Ok(server.group_service.delete(group_id).await?)
}
