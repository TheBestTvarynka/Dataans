use rocket::http::{Header, Status};
use sqlx::PgPool;
use web_api_types::{AuthenticateGroup, AuthenticationKey, GROUP_TOKEN_HEADER, GroupAccess, GroupNameHash};

use super::*;

fn authenticate_request(name_hash: &[u8], authentication_key: &[u8]) -> AuthenticateGroup {
    AuthenticateGroup {
        name_hash: GroupNameHash::from(name_hash.to_vec()),
        authentication_key: AuthenticationKey::from(authentication_key.to_vec()),
    }
}

#[sqlx::test]
async fn create_group(pool: PgPool) {
    let server = TestServer::new(pool.clone()).await;

    let group = server.create_group().await;

    let (name_hash, key_hash, is_deleted): (Option<Vec<u8>>, Option<Vec<u8>>, bool) =
        sqlx::query_as("select name_hash, key_hash, is_deleted from groups where id = $1")
            .bind(group.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(name_hash.unwrap(), group.name_hash);
    // The authentication key is never stored as is.
    let key_hash = String::from_utf8(key_hash.unwrap()).unwrap();
    assert!(key_hash.starts_with("$argon2"));
    assert!(!is_deleted);

    // The issued token grants access to the group.
    let response = server
        .get(format!("/data/{}/block?items_per_block=10", group.id))
        .header(group.token_header())
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Ok);
}

#[sqlx::test]
async fn create_group_with_existing_id_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;

    let mut duplicate = TestGroup::random();
    duplicate.id = group.id;
    let response = server.post("/group").json(&duplicate.create_request()).dispatch().await;

    assert_eq!(response.status(), Status::Conflict);
}

#[sqlx::test]
async fn create_group_with_existing_name_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;

    let mut duplicate = TestGroup::random();
    duplicate.name_hash = group.name_hash.clone();
    let response = server.post("/group").json(&duplicate.create_request()).dispatch().await;

    assert_eq!(response.status(), Status::Conflict);
}

#[sqlx::test]
async fn create_deleted_group_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let response = server
        .delete(format!("/group/{}", group.id))
        .header(group.token_header())
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Ok);

    // Other devices must not be able to recreate the deleted group from their local history.
    let response = server.post("/group").json(&group.create_request()).dispatch().await;
    assert_eq!(response.status(), Status::Gone);

    // But the group name can be reused for a new group.
    let mut new_group = TestGroup::random();
    new_group.name_hash = group.name_hash.clone();
    let response = server.post("/group").json(&new_group.create_request()).dispatch().await;
    assert_eq!(response.status(), Status::Ok);
}

#[sqlx::test]
async fn create_group_with_malformed_body_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;

    let response = server
        .post("/group")
        .header(rocket::http::ContentType::JSON)
        .body(r#"{"id":"not a uuid"}"#)
        .dispatch()
        .await;

    assert_eq!(response.status(), Status::UnprocessableEntity);
}

#[sqlx::test]
async fn authenticate_group(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;

    let response = server
        .post("/group/auth")
        .json(&authenticate_request(&group.name_hash, &group.authentication_key))
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Ok);
    let access = response.into_json::<GroupAccess>().await.unwrap();
    assert_eq!(Uuid::from(access.id), group.id);

    let token: String = access.token.into();
    let response = server
        .get(format!("/data/{}/block?items_per_block=10", group.id))
        .header(Header::new(GROUP_TOKEN_HEADER, token))
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Ok);
}

#[sqlx::test]
async fn authenticate_group_with_invalid_key_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;

    let response = server
        .post("/group/auth")
        .json(&authenticate_request(&group.name_hash, b"invalid key"))
        .dispatch()
        .await;

    assert_eq!(response.status(), Status::Unauthorized);
}

#[sqlx::test]
async fn authenticate_unknown_group_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;

    let response = server
        .post("/group/auth")
        .json(&authenticate_request(b"unknown group", &group.authentication_key))
        .dispatch()
        .await;

    assert_eq!(response.status(), Status::Unauthorized);
}

#[sqlx::test]
async fn authenticate_deleted_group_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let response = server
        .delete(format!("/group/{}", group.id))
        .header(group.token_header())
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Ok);

    let response = server
        .post("/group/auth")
        .json(&authenticate_request(&group.name_hash, &group.authentication_key))
        .dispatch()
        .await;

    assert_eq!(response.status(), Status::Unauthorized);
}

#[sqlx::test]
async fn delete_group(pool: PgPool) {
    let server = TestServer::new(pool.clone()).await;
    let group = server.create_group().await;
    let other_group = server.create_group().await;

    let response = server
        .upload_operations(&group, &[operation(group.id, 1), operation(group.id, 2)])
        .await;
    assert_eq!(response.status(), Status::Ok);
    let response = server
        .upload_operations(&other_group, &[operation(other_group.id, 1)])
        .await;
    assert_eq!(response.status(), Status::Ok);
    let file_id = Uuid::new_v4();
    let response = server.upload_file(&group, file_id, b"file data").await;
    assert_eq!(response.status(), Status::Ok);

    let response = server
        .delete(format!("/group/{}", group.id))
        .header(group.token_header())
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Ok);

    // The group row is kept, but its credentials are wiped out.
    let (name_hash, key_hash, is_deleted): (Option<Vec<u8>>, Option<Vec<u8>>, bool) =
        sqlx::query_as("select name_hash, key_hash, is_deleted from groups where id = $1")
            .bind(group.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(name_hash.is_none());
    assert!(key_hash.is_none());
    assert!(is_deleted);

    // All group operations and files are removed.
    let (operations_count,): (i64,) = sqlx::query_as("select count(*) from operation where group_id = $1")
        .bind(group.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(operations_count, 0);
    assert!(!server.files_dir.join(group.id.to_string()).exists());

    // Other groups are not affected.
    assert_eq!(server.operations(&other_group, 0).await.len(), 1);

    // The old token is no longer accepted.
    let response = server
        .get(format!("/data/{}/operation?operations_to_skip=0", group.id))
        .header(group.token_header())
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Gone);
}

#[sqlx::test]
async fn delete_group_without_token_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;

    let response = server.delete(format!("/group/{}", group.id)).dispatch().await;

    assert_eq!(response.status(), Status::Unauthorized);
}

#[sqlx::test]
async fn delete_group_with_invalid_token_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;

    // Token signed with another key.
    let token: String = TokenService::new(b"another-group-token-signing-key-0123456789")
        .unwrap()
        .issue(group.id)
        .unwrap()
        .into();
    let response = server
        .delete(format!("/group/{}", group.id))
        .header(Header::new(GROUP_TOKEN_HEADER, token))
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Unauthorized);

    // Malformed token.
    let response = server
        .delete(format!("/group/{}", group.id))
        .header(Header::new(GROUP_TOKEN_HEADER, "not a token"))
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Unauthorized);
}

#[sqlx::test]
async fn delete_another_group_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let other_group = server.create_group().await;

    let response = server
        .delete(format!("/group/{}", other_group.id))
        .header(group.token_header())
        .dispatch()
        .await;

    assert_eq!(response.status(), Status::Forbidden);
}

#[sqlx::test]
async fn delete_deleted_group_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let response = server
        .delete(format!("/group/{}", group.id))
        .header(group.token_header())
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Ok);

    let response = server
        .delete(format!("/group/{}", group.id))
        .header(group.token_header())
        .dispatch()
        .await;

    assert_eq!(response.status(), Status::Gone);
}
