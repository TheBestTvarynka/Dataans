use rocket::http::{Header, Status};
use sqlx::PgPool;
use web_api_types::VERSION_HEADER;

use super::*;

#[sqlx::test]
async fn request_without_version_is_rejected(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = TestGroup::random();

    let response = server
        .client
        .post("/group")
        .json(&group.create_request())
        .dispatch()
        .await;

    assert_eq!(response.status(), Status::BadRequest);
}

#[sqlx::test]
async fn request_with_incompatible_version_is_rejected(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = TestGroup::random();

    for version in ["0.0", "999.0", "0.4.0", ""] {
        let response = server
            .client
            .post("/group")
            .header(Header::new(VERSION_HEADER, version))
            .json(&group.create_request())
            .dispatch()
            .await;

        assert_eq!(response.status(), Status::BadRequest, "version: {version}");
    }
}

#[sqlx::test]
async fn health_check_does_not_require_version(pool: PgPool) {
    let server = TestServer::new(pool).await;

    let response = server.client.get("/health").dispatch().await;

    assert_eq!(response.status(), Status::Ok);
}
