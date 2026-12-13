use rocket::http::{ContentType, Header, Status};
use sqlx::PgPool;
use web_api_types::GROUP_TOKEN_HEADER;

use super::*;

async fn exists<'s>(server: &'s TestServer, group: &TestGroup, file_id: Uuid) -> LocalResponse<'s> {
    server
        .get(format!("/group/file/{file_id}/exists"))
        .header(group.token_header())
        .dispatch()
        .await
}

async fn delete(server: &TestServer, group: &TestGroup, file_id: Uuid) -> Status {
    server
        .delete(format!("/group/file/{file_id}"))
        .header(group.token_header())
        .dispatch()
        .await
        .status()
}

#[sqlx::test]
async fn upload_download_and_delete_file(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let file_id = Uuid::new_v4();
    let data = b"encrypted file data";

    let response = exists(&server, &group, file_id).await;
    assert_eq!(response.status(), Status::Ok);
    assert!(!response.into_json::<bool>().await.unwrap());

    let response = server.upload_file(&group, file_id, data).await;
    assert_eq!(response.status(), Status::Ok);
    // Files are stored in the group directory.
    assert!(
        server
            .files_dir
            .join(group.id.to_string())
            .join(file_id.to_string())
            .exists()
    );

    let response = exists(&server, &group, file_id).await;
    assert!(response.into_json::<bool>().await.unwrap());

    let response = server.download_file(&group, file_id).await;
    assert_eq!(response.status(), Status::Ok);
    assert_eq!(response.into_bytes().await.unwrap(), data);

    assert_eq!(delete(&server, &group, file_id).await, Status::Ok);

    let response = exists(&server, &group, file_id).await;
    assert!(!response.into_json::<bool>().await.unwrap());
    let response = server.download_file(&group, file_id).await;
    assert_eq!(response.status(), Status::NotFound);
}

#[sqlx::test]
async fn missing_file_is_not_found(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;

    let response = server.download_file(&group, Uuid::new_v4()).await;
    assert_eq!(response.status(), Status::NotFound);

    assert_eq!(delete(&server, &group, Uuid::new_v4()).await, Status::NotFound);
}

#[sqlx::test]
async fn file_is_isolated_within_its_group(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let other_group = server.create_group().await;
    let file_id = Uuid::new_v4();
    let response = server.upload_file(&group, file_id, b"data").await;
    assert_eq!(response.status(), Status::Ok);

    // The file is not visible in another group.
    let response = exists(&server, &other_group, file_id).await;
    assert!(!response.into_json::<bool>().await.unwrap());
    let response = server.download_file(&other_group, file_id).await;
    assert_eq!(response.status(), Status::NotFound);
    assert_eq!(delete(&server, &other_group, file_id).await, Status::NotFound);

    let response = server.download_file(&group, file_id).await;
    assert_eq!(response.status(), Status::Ok);
}

#[sqlx::test]
async fn file_access_without_valid_token_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let file_id = Uuid::new_v4();
    let response = server.upload_file(&group, file_id, b"data").await;
    assert_eq!(response.status(), Status::Ok);

    let uri = format!("/group/file/{file_id}");
    let exists_uri = format!("/group/file/{file_id}/exists");

    // Without token.
    let response = server
        .post(uri.clone())
        .header(ContentType::Binary)
        .body("other data")
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Unauthorized);
    assert_eq!(server.get(uri.clone()).dispatch().await.status(), Status::Unauthorized);
    assert_eq!(
        server.get(exists_uri.clone()).dispatch().await.status(),
        Status::Unauthorized
    );
    assert_eq!(
        server.delete(uri.clone()).dispatch().await.status(),
        Status::Unauthorized
    );

    // With an invalid token.
    let invalid_token = || Header::new(GROUP_TOKEN_HEADER, "not a token");
    let response = server
        .post(uri.clone())
        .header(invalid_token())
        .header(ContentType::Binary)
        .body("other data")
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Unauthorized);
    for request in [
        server.get(uri.clone()),
        server.get(exists_uri.clone()),
        server.delete(uri.clone()),
    ] {
        let response = request.header(invalid_token()).dispatch().await;
        assert_eq!(response.status(), Status::Unauthorized);
    }

    // The file is untouched.
    let response = server.download_file(&group, file_id).await;
    assert_eq!(response.into_bytes().await.unwrap(), b"data");
}

#[sqlx::test]
async fn legacy_file_download_and_delete(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let file_id = Uuid::new_v4();
    // Files uploaded before sync device groups are stored in the root directory.
    std::fs::write(server.files_dir.join(file_id.to_string()), b"legacy data").unwrap();

    // Legacy endpoints do not require a group token.
    let response = server.get(format!("/file/{file_id}")).dispatch().await;
    assert_eq!(response.status(), Status::Ok);
    assert_eq!(response.into_bytes().await.unwrap(), b"legacy data");

    let response = server.delete(format!("/file/{file_id}")).dispatch().await;
    assert_eq!(response.status(), Status::Ok);
    assert!(!server.files_dir.join(file_id.to_string()).exists());
}

#[sqlx::test]
async fn legacy_missing_file_is_not_found(pool: PgPool) {
    let server = TestServer::new(pool).await;

    let response = server.get(format!("/file/{}", Uuid::new_v4())).dispatch().await;
    assert_eq!(response.status(), Status::NotFound);

    let response = server.delete(format!("/file/{}", Uuid::new_v4())).dispatch().await;
    assert_eq!(response.status(), Status::NotFound);
}

#[sqlx::test]
async fn legacy_file_access_without_version_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let file_id = Uuid::new_v4();
    std::fs::write(server.files_dir.join(file_id.to_string()), b"legacy data").unwrap();

    let response = server.client.get(format!("/file/{file_id}")).dispatch().await;
    assert_eq!(response.status(), Status::BadRequest);

    let response = server.client.delete(format!("/file/{file_id}")).dispatch().await;
    assert_eq!(response.status(), Status::BadRequest);
    assert!(server.files_dir.join(file_id.to_string()).exists());
}
