use reqwest::StatusCode;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;
use web_api_types::AuthenticationKey;
use web_client::GroupCredentials;

use crate::server::{TOKEN_KEY, TestServer, group_token, random_credentials};

#[sqlx::test(migrations = "../web-server/migrations")]
async fn missing_token_is_issued(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let credentials = random_credentials();
    let id = Uuid::new_v4().into();
    client.create_group(id, credentials.clone()).await.unwrap();

    let group = client.group(id, credentials, None);
    group.blocks(10).await.unwrap();

    assert!(group.token().is_some());
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn stored_token_is_reused(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let credentials = random_credentials();
    let id = Uuid::new_v4().into();
    let token = client.create_group(id, credentials).await.unwrap().token().unwrap();

    // Invalid credentials prove that the token is not reissued.
    let group = client.group(id, random_credentials(), Some(token.clone()));
    group.blocks(10).await.unwrap();

    assert_eq!(group.token().unwrap().as_ref(), token.as_ref());
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn expired_token_is_reissued(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let credentials = random_credentials();
    let id = Uuid::new_v4().into();
    client.create_group(id, credentials.clone()).await.unwrap();
    let expired_token = group_token(TOKEN_KEY, id, OffsetDateTime::now_utc() - Duration::minutes(1));

    let group = client.group(id, credentials, Some(expired_token.clone()));
    group.blocks(10).await.unwrap();

    assert_ne!(group.token().unwrap().as_ref(), expired_token.as_ref());
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn rejected_token_is_reissued(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let credentials = random_credentials();
    let id = Uuid::new_v4().into();
    client.create_group(id, credentials.clone()).await.unwrap();
    // The token looks valid for the client, but the sync server rejects it.
    // For example, the sync server signing key was rotated.
    let rejected_token = group_token(
        b"another-group-token-signing-key-0123456789",
        id,
        OffsetDateTime::now_utc() + Duration::hours(1),
    );

    let group = client.group(id, credentials, Some(rejected_token.clone()));
    group.blocks(10).await.unwrap();

    assert_ne!(group.token().unwrap().as_ref(), rejected_token.as_ref());
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn reissue_token_with_invalid_credentials_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let credentials = random_credentials();
    let id = Uuid::new_v4().into();
    client.create_group(id, credentials.clone()).await.unwrap();
    let expired_token = group_token(TOKEN_KEY, id, OffsetDateTime::now_utc() - Duration::minutes(1));

    let group = client.group(
        id,
        GroupCredentials {
            authentication_key: AuthenticationKey::from(b"invalid key".to_vec()),
            ..credentials
        },
        Some(expired_token),
    );
    let error = group.blocks(10).await.unwrap_err();

    assert_eq!(error.status(), Some(StatusCode::UNAUTHORIZED));
}
