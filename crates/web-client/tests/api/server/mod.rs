//! Test sync server.
//!
//! Every test spawns a real `web-server` instance listening on a random local port.
//! The server uses a fresh PostgreSQL database created by [sqlx::test] and a temporary directory as file storage.
//! The `DATABASE_URL` env var must point to a PostgreSQL server where the test user can create databases.

use std::net::Ipv4Addr;
use std::path::PathBuf;

use base64ct::{Base64UrlUnpadded, Encoding};
use jsonwebtoken::{EncodingKey, Header, encode};
use rocket::config::LogLevel;
use rocket::fairing::AdHoc;
use rocket::{Config, Shutdown};
use secrecy::SecretString;
use serde::Serialize;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use tokio::sync::oneshot;
use url::Url;
use uuid::Uuid;
use web_api_types::{GroupId, GroupToken};
use web_client::{Client, GroupClient, GroupKeys, MasterKey, PlainOperation};
use web_server::WebServerState;
use web_server::services::{Fs, TokenService};

/// The group token signing key of the test server.
pub const TOKEN_KEY: &[u8] = b"test-group-token-signing-key-0123456789";

pub struct TestServer {
    pub url: Url,
    pub files_dir: PathBuf,
    shutdown: Shutdown,
}

impl TestServer {
    pub async fn spawn(pool: PgPool) -> Self {
        let files_dir = std::env::temp_dir().join(format!("dataans-web-client-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&files_dir).unwrap();

        let state = WebServerState::with(
            String::new(),
            String::new(),
            pool,
            Fs::new(files_dir.clone()),
            TokenService::new(TOKEN_KEY).unwrap(),
        );
        let config = Config {
            address: Ipv4Addr::LOCALHOST.into(),
            // The OS assigns a free port.
            port: 0,
            log_level: LogLevel::Off,
            ..Config::debug_default()
        };

        let (port_sender, port_receiver) = oneshot::channel();
        let rocket = web_server::build_rocket(state)
            .configure(config)
            .attach(AdHoc::on_liftoff("Port", |rocket| {
                Box::pin(async move {
                    // The configured port is replaced with the bound one on liftoff.
                    let _ = port_sender.send(rocket.config().port);
                })
            }))
            .ignite()
            .await
            .unwrap();
        let shutdown = rocket.shutdown();
        tokio::spawn(rocket.launch());

        let port = port_receiver.await.unwrap();

        Self {
            url: format!("http://{}:{port}/", Ipv4Addr::LOCALHOST).parse().unwrap(),
            files_dir,
            shutdown,
        }
    }

    /// Creates a client with a valid authentication token.
    pub fn client(&self) -> Client {
        Client::new(
            self.url.clone(),
            auth_token(OffsetDateTime::now_utc() + Duration::hours(1)),
        )
        .unwrap()
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.shutdown.clone().notify();
        let _ = std::fs::remove_dir_all(&self.files_dir);
    }
}

/// Creates a dummy Cloudflare Access token.
///
/// The test server does not verify it, but the client needs its expiration time.
pub fn auth_token(expires_at: OffsetDateTime) -> SecretString {
    let header = Base64UrlUnpadded::encode_string(br#"{"alg":"none","typ":"JWT"}"#);
    let body = Base64UrlUnpadded::encode_string(format!(r#"{{"exp":{}}}"#, expires_at.unix_timestamp()).as_bytes());

    format!("{header}.{body}.dev").into()
}

/// Creates a group token signed with `key`.
pub fn group_token(key: &[u8], group_id: GroupId, expires_at: OffsetDateTime) -> GroupToken {
    #[derive(Serialize)]
    struct Claims {
        group_id: Uuid,
        iat: i64,
        exp: i64,
    }

    let claims = Claims {
        group_id: group_id.into(),
        iat: (expires_at - Duration::hours(24)).unix_timestamp(),
        exp: expires_at.unix_timestamp(),
    };

    encode(&Header::default(), &claims, &EncodingKey::from_secret(key).unwrap())
        .unwrap()
        .into()
}

pub fn random_master_key() -> MasterKey {
    let key = [*Uuid::new_v4().as_bytes(), *Uuid::new_v4().as_bytes()].concat();

    MasterKey::from_slice(&key).unwrap()
}

/// Derives group keys from a random group name and master key.
///
/// [MasterKey::derive] is not used because it is too slow for tests.
pub fn random_keys() -> GroupKeys {
    GroupKeys::new(&Uuid::new_v4().to_string(), &random_master_key())
}

/// Registers a new group with random keys.
pub async fn create_group(client: &Client) -> GroupClient {
    client.create_group(Uuid::new_v4().into(), random_keys()).await.unwrap()
}

/// Creates an operation with a random body.
///
/// Operations are created one second apart from each other, so their order is deterministic.
pub fn operation(group: &GroupClient, index: i64) -> PlainOperation {
    let data = Uuid::new_v4().as_bytes().to_vec();

    PlainOperation {
        id: Uuid::new_v4().into(),
        created_at: (OffsetDateTime::UNIX_EPOCH + Duration::seconds(index)).into(),
        checksum: group.keys().checksum_key().checksum(&data).to_vec().into(),
        data: Some(data),
    }
}
