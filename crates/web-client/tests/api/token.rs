use reqwest::StatusCode;
use secrecy::ExposeSecret;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;
use web_client::GroupKeys;

use crate::server::{TOKEN_KEY, TestServer, group_token, random_keys, random_master_key};

#[sqlx::test(migrations = "../web-server/migrations")]
async fn missing_token_is_issued(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let keys = random_keys();
    let id = Uuid::new_v4().into();
    client.create_group(id, keys.clone()).await.unwrap();

    let group = client.group(id, keys, None);
    group.blocks(10).await.unwrap();

    assert!(group.token().is_some());
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn stored_token_is_reused(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let keys = random_keys();
    let id = Uuid::new_v4().into();
    let token = client.create_group(id, keys).await.unwrap().token().unwrap();

    // Invalid keys prove that the token is not reissued.
    let group = client.group(id, random_keys(), Some(token.clone()));
    group.blocks(10).await.unwrap();

    assert_eq!(group.token().unwrap().expose_secret(), token.expose_secret());
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn expired_token_is_reissued(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let keys = random_keys();
    let id = Uuid::new_v4().into();
    client.create_group(id, keys.clone()).await.unwrap();
    let expired_token = group_token(TOKEN_KEY, id, OffsetDateTime::now_utc() - Duration::minutes(1));

    let group = client.group(id, keys, Some(expired_token.clone()));
    group.blocks(10).await.unwrap();

    assert_ne!(group.token().unwrap().expose_secret(), expired_token.expose_secret());
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn rejected_token_is_reissued(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let keys = random_keys();
    let id = Uuid::new_v4().into();
    client.create_group(id, keys.clone()).await.unwrap();
    // The token looks valid for the client, but the sync server rejects it.
    // For example, the sync server signing key was rotated.
    let rejected_token = group_token(
        b"another-group-token-signing-key-0123456789",
        id,
        OffsetDateTime::now_utc() + Duration::hours(1),
    );

    let group = client.group(id, keys, Some(rejected_token.clone()));
    group.blocks(10).await.unwrap();

    assert_ne!(group.token().unwrap().expose_secret(), rejected_token.expose_secret());
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn reissue_token_with_invalid_keys_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let name = Uuid::new_v4().to_string();
    let id = Uuid::new_v4().into();
    client
        .create_group(id, GroupKeys::new(&name, &random_master_key()))
        .await
        .unwrap();
    let expired_token = group_token(TOKEN_KEY, id, OffsetDateTime::now_utc() - Duration::minutes(1));

    // The same group name but another password.
    let group = client.group(id, GroupKeys::new(&name, &random_master_key()), Some(expired_token));
    let error = group.blocks(10).await.unwrap_err();

    assert_eq!(error.status(), Some(StatusCode::UNAUTHORIZED));
}
