use reqwest::StatusCode;
use secrecy::SecretString;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use web_client::{Client, Error};

use crate::server::{TestServer, auth_token};

#[sqlx::test(migrations = "../web-server/migrations")]
async fn health(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();

    client.health().await.unwrap();
    client.auth_health().await.unwrap();
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn sync_server_url_without_trailing_slash(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let mut url = server.url.clone();
    url.set_path("");
    let url = format!("{}api", url).parse().unwrap();

    let client = Client::new(url, auth_token(OffsetDateTime::now_utc() + Duration::hours(1))).unwrap();

    // The client appends the slash, so endpoints are joined to the `api` path instead of replacing it.
    let error = client.health().await.unwrap_err();
    assert_eq!(error.status(), Some(StatusCode::NOT_FOUND));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn expired_auth_token_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = Client::new(
        server.url.clone(),
        auth_token(OffsetDateTime::now_utc() - Duration::minutes(1)),
    )
    .unwrap();

    assert!(matches!(client.auth_health().await, Err(Error::AuthTokenExpired(_))));
}

#[test]
fn malformed_auth_token_fails() {
    let url = "http://localhost/".parse().unwrap();

    assert!(matches!(
        Client::new(url, SecretString::from("not a jwt")),
        Err(Error::InvalidAuthToken(_))
    ));
}
