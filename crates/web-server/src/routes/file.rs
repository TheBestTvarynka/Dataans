use rocket::data::{Data, ToByteUnit};
use rocket::http::{ContentType, Header, Status};
use rocket::serde::json::Json;
use rocket::tokio::io::AsyncRead;
use rocket::{Response, State, delete, get, post};
use web_api_types::{FileId, GroupId, Result};

use crate::WebServerState;
use crate::routes::{ClientVersion, GroupContext, UserContext};
use crate::services::FileSaver;

#[post("/<group_id>/<id>", data = "<data>")]
pub async fn upload(
    _u: UserContext,
    _v: ClientVersion,
    group: GroupContext,
    server: &State<WebServerState>,
    group_id: GroupId,
    id: FileId,
    data: Data<'_>,
) -> Result<()> {
    let group_id = group.authorize(group_id)?;

    server
        .file_saver
        .save_file(group_id, id.into(), data.open(2.gigabytes()))
        .await?;

    Ok(())
}

#[get("/<group_id>/<id>/exists")]
pub async fn exists(
    _u: UserContext,
    _v: ClientVersion,
    group: GroupContext,
    server: &State<WebServerState>,
    group_id: GroupId,
    id: FileId,
) -> Result<Json<bool>> {
    let group_id = group.authorize(group_id)?;

    Ok(Json(server.file_saver.exists(group_id, id.into()).await?))
}

#[get("/<group_id>/<id>")]
pub async fn download(
    _u: UserContext,
    _v: ClientVersion,
    group: GroupContext,
    server: &State<WebServerState>,
    group_id: GroupId,
    id: FileId,
) -> Result<Resp<'_>> {
    let group_id = group.authorize(group_id)?;

    let (size, data) = server.file_saver.open_file(group_id, id.into()).await?;

    Ok(file_response(size, data))
}

#[delete("/<group_id>/<id>")]
pub async fn delete(
    _u: UserContext,
    _v: ClientVersion,
    group: GroupContext,
    server: &State<WebServerState>,
    group_id: GroupId,
    id: FileId,
) -> Result<()> {
    let group_id = group.authorize(group_id)?;

    Ok(server.file_saver.delete_file(group_id, id.into()).await?)
}

/// Downloads the file stored before sync device groups were introduced.
///
/// The client needs it to migrate existing files to groups.
// TODO(#222): remove when all clients have migrated their files to groups.
#[deprecated = "files must be downloaded from their groups"]
#[get("/<id>")]
pub async fn download_legacy(
    _u: UserContext,
    _v: ClientVersion,
    server: &State<WebServerState>,
    id: FileId,
) -> Result<Resp<'_>> {
    let (size, data) = server.file_saver.open_legacy_file(id.into()).await?;

    Ok(file_response(size, data))
}

/// Deletes the file stored before sync device groups were introduced.
///
/// The client needs it to migrate existing files to groups.
// TODO(#222): remove when all clients have migrated their files to groups.
#[deprecated = "files must be deleted from their groups"]
#[delete("/<id>")]
pub async fn delete_legacy(
    _u: UserContext,
    _v: ClientVersion,
    server: &State<WebServerState>,
    id: FileId,
) -> Result<()> {
    Ok(server.file_saver.delete_legacy_file(id.into()).await?)
}

pub struct Resp<'r>(Response<'r>);

impl<'r, 'o: 'r> rocket::response::Responder<'r, 'o> for Resp<'o> {
    fn respond_to(self, _req: &'r rocket::request::Request<'_>) -> rocket::response::Result<'o> {
        Ok(self.0)
    }
}

fn file_response<'r>(size: Option<usize>, data: impl AsyncRead + Send + 'r) -> Resp<'r> {
    let mut response_builder = Response::build();
    response_builder.status(Status::Ok).header(ContentType::Binary);

    if let Some(size) = size {
        response_builder.header(Header::new("Content-Length", size.to_string()));
    }

    Resp(response_builder.streamed_body(data).finalize())
}
