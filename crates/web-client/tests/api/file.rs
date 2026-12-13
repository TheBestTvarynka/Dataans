use reqwest::StatusCode;
use sqlx::PgPool;
use uuid::Uuid;
use web_api_types::FileId;
use web_client::dataans_crypto::CryptoError;
use web_client::{Error, GroupKeys};

use crate::server::{TestServer, create_group, random_master_key};

#[sqlx::test(migrations = "../web-server/migrations")]
async fn file_lifecycle(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;
    let id = FileId::from(Uuid::new_v4());
    let data = b"encrypted file data".to_vec();

    assert!(!group.file_exists(id).await.unwrap());

    group.upload_file(id, &data).await.unwrap();
    assert!(group.file_exists(id).await.unwrap());
    assert_eq!(group.download_file(id).await.unwrap(), data);

    group.delete_file(id).await.unwrap();
    assert!(!group.file_exists(id).await.unwrap());
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn files_are_encrypted(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;
    let id = Uuid::new_v4();
    let data = b"plain file data".to_vec();

    group.upload_file(id.into(), &data).await.unwrap();

    let group_id = Uuid::from(group.id()).to_string();
    let stored = std::fs::read(server.files_dir.join(group_id).join(id.to_string())).unwrap();
    assert!(!stored.windows(data.len()).any(|window| window == data));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn file_decryption_with_another_key_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let group = create_group(&client).await;
    let id = FileId::from(Uuid::new_v4());
    group.upload_file(id, b"data").await.unwrap();

    // The token is valid, but the encryption key is not.
    let another_keys = GroupKeys::new("another", &random_master_key());
    let error = client
        .group(group.id(), another_keys, group.token())
        .download_file(id)
        .await
        .unwrap_err();

    assert!(matches!(error, Error::Crypto(CryptoError::Decryption(_))));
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
    group.upload_file(id, b"data").await.unwrap();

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
