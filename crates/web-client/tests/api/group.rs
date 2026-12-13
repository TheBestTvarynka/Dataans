use reqwest::StatusCode;
use sqlx::PgPool;
use uuid::Uuid;
use web_client::{Error, GroupKeys};

use crate::server::{TestServer, create_group, random_keys, random_master_key};

#[sqlx::test(migrations = "../web-server/migrations")]
async fn create_group_issues_token(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let id = Uuid::new_v4().into();

    let group = client.create_group(id, random_keys()).await.unwrap();

    assert_eq!(group.id(), id);
    assert!(group.token().is_some());
    group.blocks(10).await.unwrap();
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn create_group_with_existing_name_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let keys = random_keys();
    client.create_group(Uuid::new_v4().into(), keys.clone()).await.unwrap();

    let error = client.create_group(Uuid::new_v4().into(), keys).await.unwrap_err();

    assert_eq!(error.status(), Some(StatusCode::CONFLICT));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn join_group(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let keys = random_keys();
    let group = client.create_group(Uuid::new_v4().into(), keys.clone()).await.unwrap();

    let joined = client.join_group(keys).await.unwrap();

    assert_eq!(joined.id(), group.id());
    joined.blocks(10).await.unwrap();
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn join_group_with_invalid_key_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let name = Uuid::new_v4().to_string();
    client
        .create_group(Uuid::new_v4().into(), GroupKeys::new(&name, &random_master_key()))
        .await
        .unwrap();

    // The same group name but another password.
    let error = client
        .join_group(GroupKeys::new(&name, &random_master_key()))
        .await
        .unwrap_err();

    assert_eq!(error.status(), Some(StatusCode::UNAUTHORIZED));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn join_unknown_group_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;

    let error = server.client().join_group(random_keys()).await.unwrap_err();

    assert_eq!(error.status(), Some(StatusCode::UNAUTHORIZED));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn delete_group(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let group = create_group(&client).await;
    let same_group = group.clone();

    group.delete().await.unwrap();

    // The token of the deleted group is rejected.
    let error = same_group.blocks(10).await.unwrap_err();
    assert_eq!(error.status(), Some(StatusCode::GONE));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn delete_group_twice_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;
    let same_group = group.clone();
    group.delete().await.unwrap();

    let error = same_group.delete().await.unwrap_err();

    assert_eq!(error.status(), Some(StatusCode::GONE));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn deleted_group_cannot_be_recreated(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let keys = random_keys();
    let id = Uuid::new_v4().into();
    client
        .create_group(id, keys.clone())
        .await
        .unwrap()
        .delete()
        .await
        .unwrap();

    let error = client.create_group(id, keys).await.unwrap_err();

    assert_eq!(error.status(), Some(StatusCode::GONE));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn reissue_token_for_replaced_group_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let keys = random_keys();
    let deleted_id = Uuid::new_v4().into();
    client
        .create_group(deleted_id, keys.clone())
        .await
        .unwrap()
        .delete()
        .await
        .unwrap();
    // The name of the deleted group is reused by a new group with the same password.
    let new_group = client.create_group(Uuid::new_v4().into(), keys.clone()).await.unwrap();

    // The device does not know that the group was deleted and has no token for it.
    let deleted_group = client.group(deleted_id, keys, None);
    let error = deleted_group.blocks(10).await.unwrap_err();

    // The client must not access another group with the same keys.
    assert!(matches!(
        error,
        Error::GroupMismatch { expected, actual } if expected == deleted_id && actual == new_group.id()
    ));
    assert!(deleted_group.token().is_none());
}
