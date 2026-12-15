use reqwest::StatusCode;
use secrecy::ExposeSecret;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::server::{
    TOKEN_KEY, TestServer, create_group, group_keys, group_token, operation, random_keys, random_master_key,
};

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
async fn token_about_to_expire_is_reissued(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let keys = random_keys();
    let id = Uuid::new_v4().into();
    client.create_group(id, keys.clone()).await.unwrap();
    // The token is still valid, but expires in less than a day.
    let old_token = group_token(TOKEN_KEY, id, OffsetDateTime::now_utc() + Duration::hours(12));

    let group = client.group(id, keys, Some(old_token.clone()));
    group.blocks(10).await.unwrap();

    assert_ne!(group.token().unwrap().expose_secret(), old_token.expose_secret());
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn token_of_another_group_is_reissued(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let keys = random_keys();
    let id = Uuid::new_v4().into();
    client.create_group(id, keys.clone()).await.unwrap();
    let another_group = create_group(&client).await;
    let another_group_operation = operation(0);
    another_group
        .upload_operations(std::slice::from_ref(&another_group_operation))
        .await
        .unwrap();

    // The stored token is valid but grants access to another group.
    let group = client.group(id, keys, another_group.token());

    assert!(group.operations(0).await.unwrap().is_empty());
    assert_ne!(
        group.token().unwrap().expose_secret(),
        another_group.token().unwrap().expose_secret()
    );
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
        OffsetDateTime::now_utc() + Duration::days(7),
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
        .create_group(id, group_keys(&name, &random_master_key()))
        .await
        .unwrap();
    let expired_token = group_token(TOKEN_KEY, id, OffsetDateTime::now_utc() - Duration::minutes(1));

    // The same group name but another password.
    let group = client.group(id, group_keys(&name, &random_master_key()), Some(expired_token));
    let error = group.blocks(10).await.unwrap_err();

    assert_eq!(error.status(), Some(StatusCode::UNAUTHORIZED));
}
