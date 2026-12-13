//! Web server integration tests.
//!
//! Every test runs the full web server (all routes, request guards, services, and database layer) against a fresh PostgreSQL database created by [sqlx::test].
//! The `DATABASE_URL` env var must point to a PostgreSQL server where the test user can create databases.

mod data;
mod file;
mod group;
mod version;

use std::path::PathBuf;

use rocket::http::{ContentType, Header, Status};
use rocket::local::asynchronous::{Client, LocalRequest, LocalResponse};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;
use web_api_types::{
    AuthenticationKey, CreateGroup, GROUP_TOKEN_HEADER, GroupAccess, GroupId, GroupNameHash, Operation, VERSION_HEADER,
};

use crate::routes::SERVER_VERSION;
use crate::services::{Fs, TokenService};
use crate::{WebServerState, build_rocket};

const TOKEN_KEY: &[u8] = b"test-group-token-signing-key-0123456789";

struct TestServer {
    client: Client,
    files_dir: PathBuf,
}

impl TestServer {
    async fn new(pool: PgPool) -> Self {
        let files_dir = std::env::temp_dir().join(format!("dataans-web-server-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&files_dir).unwrap();

        let state = WebServerState::with(
            String::new(),
            String::new(),
            pool,
            Fs::new(files_dir.clone()),
            TokenService::new(TOKEN_KEY).unwrap(),
        );
        let client = Client::tracked(build_rocket(state)).await.unwrap();

        Self { client, files_dir }
    }

    /// Creates a request with the valid client version header.
    fn get(&self, uri: impl Into<String>) -> LocalRequest<'_> {
        self.client.get(uri.into()).header(version_header())
    }

    fn post(&self, uri: impl Into<String>) -> LocalRequest<'_> {
        self.client.post(uri.into()).header(version_header())
    }

    fn delete(&self, uri: impl Into<String>) -> LocalRequest<'_> {
        self.client.delete(uri.into()).header(version_header())
    }

    /// Registers a new group and returns its access info.
    async fn create_group(&self) -> TestGroup {
        let group = TestGroup::random();

        let response = self.post("/group").json(&group.create_request()).dispatch().await;
        assert_eq!(response.status(), Status::Ok);

        let access = response.into_json::<GroupAccess>().await.unwrap();
        assert_eq!(Uuid::from(access.id), group.id);

        TestGroup {
            token: access.token.into(),
            ..group
        }
    }

    async fn upload_operations(&self, group: &TestGroup, operations: &[Operation]) -> LocalResponse<'_> {
        self.post(format!("/data/{}/operation", group.id))
            .header(group.token_header())
            .json(&operations)
            .dispatch()
            .await
    }

    async fn operations(&self, group: &TestGroup, operations_to_skip: usize) -> Vec<Operation> {
        let response = self
            .get(format!(
                "/data/{}/operation?operations_to_skip={operations_to_skip}",
                group.id
            ))
            .header(group.token_header())
            .dispatch()
            .await;
        assert_eq!(response.status(), Status::Ok);

        response.into_json().await.unwrap()
    }

    async fn upload_file(&self, group: &TestGroup, file_id: Uuid, data: &[u8]) -> LocalResponse<'_> {
        self.post(format!("/file/{}/{file_id}", group.id))
            .header(group.token_header())
            .header(ContentType::Binary)
            .body(data)
            .dispatch()
            .await
    }

    async fn download_file(&self, group: &TestGroup, file_id: Uuid) -> LocalResponse<'_> {
        self.get(format!("/file/{}/{file_id}", group.id))
            .header(group.token_header())
            .dispatch()
            .await
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.files_dir);
    }
}

struct TestGroup {
    id: Uuid,
    name_hash: Vec<u8>,
    authentication_key: Vec<u8>,
    token: String,
}

impl TestGroup {
    fn random() -> Self {
        Self {
            id: Uuid::new_v4(),
            name_hash: Uuid::new_v4().as_bytes().to_vec(),
            authentication_key: Uuid::new_v4().as_bytes().to_vec(),
            token: String::new(),
        }
    }

    fn create_request(&self) -> CreateGroup {
        CreateGroup {
            id: GroupId::from(self.id),
            name_hash: GroupNameHash::from(self.name_hash.clone()),
            authentication_key: AuthenticationKey::from(self.authentication_key.clone()),
        }
    }

    fn token_header(&self) -> Header<'static> {
        Header::new(GROUP_TOKEN_HEADER, self.token.clone())
    }
}

fn version_header() -> Header<'static> {
    Header::new(VERSION_HEADER, SERVER_VERSION)
}

/// Creates an operation with a random body.
///
/// Operations are created one second apart from each other, so their order is deterministic.
fn operation(group_id: Uuid, index: i64) -> Operation {
    let data = Uuid::new_v4().as_bytes().to_vec();

    Operation {
        id: Uuid::new_v4().into(),
        group_id: group_id.into(),
        created_at: (OffsetDateTime::UNIX_EPOCH + time::Duration::seconds(index)).into(),
        checksum: data.iter().rev().copied().collect::<Vec<_>>().into(),
        data: data.into(),
    }
}
