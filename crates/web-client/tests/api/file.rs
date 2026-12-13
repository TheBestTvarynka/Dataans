use reqwest::StatusCode;
use sqlx::PgPool;
use uuid::Uuid;
use web_api_types::FileId;

use crate::server::{TestServer, create_group};

#[sqlx::test(migrations = "../web-server/migrations")]
async fn file_lifecycle(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;
    let id = FileId::from(Uuid::new_v4());
    let data = b"encrypted file data".to_vec();

    assert!(!group.file_exists(id).await.unwrap());

    group.upload_file(id, data.clone()).await.unwrap();
    assert!(group.file_exists(id).await.unwrap());
    assert_eq!(group.download_file(id).await.unwrap(), data);

    group.delete_file(id).await.unwrap();
    assert!(!group.file_exists(id).await.unwrap());
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn download_missing_file_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;

    let error = group.download_file(Uuid::new_v4().into()).await.unwrap_err();

    assert_eq!(error.status(), Some(StatusCode::NOT_FOUND));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn delete_missing_file_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;

    let error = group.delete_file(Uuid::new_v4().into()).await.unwrap_err();

    assert_eq!(error.status(), Some(StatusCode::NOT_FOUND));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn file_of_another_group_is_not_accessible(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let group = create_group(&client).await;
    let another_group = create_group(&client).await;
    let id = FileId::from(Uuid::new_v4());
    group.upload_file(id, b"data".to_vec()).await.unwrap();

    assert!(!another_group.file_exists(id).await.unwrap());
    let error = another_group.download_file(id).await.unwrap_err();
    assert_eq!(error.status(), Some(StatusCode::NOT_FOUND));
    let error = another_group.delete_file(id).await.unwrap_err();
    assert_eq!(error.status(), Some(StatusCode::NOT_FOUND));

    assert!(group.file_exists(id).await.unwrap());
}

#[sqlx::test(migrations = "../web-server/migrations")]
#[allow(deprecated)]
async fn legacy_file(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let id = Uuid::new_v4();
    let data = b"legacy file data".to_vec();
    // Files uploaded before sync device groups are stored in the storage root.
    std::fs::write(server.files_dir.join(id.to_string()), &data).unwrap();

    assert_eq!(client.download_legacy_file(id.into()).await.unwrap(), data);
    client.delete_legacy_file(id.into()).await.unwrap();

    let error = client.download_legacy_file(id.into()).await.unwrap_err();
    assert_eq!(error.status(), Some(StatusCode::NOT_FOUND));
    let error = client.delete_legacy_file(id.into()).await.unwrap_err();
    assert_eq!(error.status(), Some(StatusCode::NOT_FOUND));
}
