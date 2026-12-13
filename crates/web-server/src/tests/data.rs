use rocket::http::Status;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use web_api_types::{Blocks, OperationId, PurgeOperations};

use super::*;

fn ids(operations: &[Operation]) -> Vec<Uuid> {
    operations.iter().map(|operation| operation.id.into()).collect()
}

async fn blocks(server: &TestServer, group: &TestGroup, items_per_block: usize) -> Vec<Vec<u8>> {
    let response = server
        .get(format!("/data/{}/block?items_per_block={items_per_block}", group.id))
        .header(group.token_header())
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Ok);

    response
        .into_json::<Blocks>()
        .await
        .unwrap()
        .0
        .into_iter()
        .map(Into::into)
        .collect()
}

async fn purge(server: &TestServer, group: &TestGroup, operation_ids: &[Uuid]) -> Status {
    server
        .post(format!("/data/{}/operation/purge", group.id))
        .header(group.token_header())
        .json(&PurgeOperations {
            operation_ids: operation_ids.iter().copied().map(OperationId::from).collect(),
        })
        .dispatch()
        .await
        .status()
}

#[sqlx::test]
async fn upload_and_query_operations(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let other_group = server.create_group().await;

    let operations = [operation(group.id, 3), operation(group.id, 1), operation(group.id, 2)];
    let response = server.upload_operations(&group, &operations).await;
    assert_eq!(response.status(), Status::Ok);
    let response = server
        .upload_operations(&other_group, &[operation(other_group.id, 0)])
        .await;
    assert_eq!(response.status(), Status::Ok);

    // Operations are ordered by creation time, and only the group operations are returned.
    let expected = [&operations[1], &operations[2], &operations[0]];
    let received = server.operations(&group, 0).await;
    assert_eq!(received.len(), expected.len());
    for (received, expected) in received.iter().zip(expected) {
        assert_eq!(received.id, expected.id);
        assert_eq!(Uuid::from(received.group_id), group.id);
        assert_eq!(received.data.as_ref(), expected.data.as_ref());
        assert_eq!(received.checksum.as_ref(), expected.checksum.as_ref());
        assert_eq!(received.created_at.as_ref(), expected.created_at.as_ref());
    }

    let received = server.operations(&group, 2).await;
    assert_eq!(ids(&received), vec![Uuid::from(operations[0].id)]);

    let received = server.operations(&group, 10).await;
    assert!(received.is_empty());
}

#[sqlx::test]
async fn reupload_same_operation_is_allowed(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let operation = operation(group.id, 1);

    for _ in 0..2 {
        let response = server.upload_operations(&group, std::slice::from_ref(&operation)).await;
        assert_eq!(response.status(), Status::Ok);
    }

    assert_eq!(ids(&server.operations(&group, 0).await), vec![Uuid::from(operation.id)]);
}

#[sqlx::test]
async fn reupload_operation_with_different_checksum_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let original = operation(group.id, 1);
    let response = server.upload_operations(&group, std::slice::from_ref(&original)).await;
    assert_eq!(response.status(), Status::Ok);

    let mut modified = operation(group.id, 1);
    modified.id = original.id;
    let response = server
        .upload_operations(&group, &[operation(group.id, 2), modified])
        .await;
    assert_eq!(response.status(), Status::BadRequest);

    // The whole batch is rejected.
    assert_eq!(ids(&server.operations(&group, 0).await), vec![Uuid::from(original.id)]);
}

#[sqlx::test]
async fn upload_operation_of_another_group_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let other_group = server.create_group().await;

    // The operation group id does not match the group from the request path.
    let response = server
        .upload_operations(&group, &[operation(group.id, 1), operation(other_group.id, 2)])
        .await;
    assert_eq!(response.status(), Status::BadRequest);
    assert!(server.operations(&group, 0).await.is_empty());
    assert!(server.operations(&other_group, 0).await.is_empty());
}

#[sqlx::test]
async fn upload_operation_existing_in_another_group_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let other_group = server.create_group().await;
    let original = operation(other_group.id, 1);
    let response = server
        .upload_operations(&other_group, std::slice::from_ref(&original))
        .await;
    assert_eq!(response.status(), Status::Ok);

    let mut duplicate = operation(group.id, 1);
    duplicate.id = original.id;
    duplicate.checksum = original.checksum.as_ref().clone().into();
    let response = server.upload_operations(&group, &[duplicate]).await;

    assert_eq!(response.status(), Status::BadRequest);
    assert!(server.operations(&group, 0).await.is_empty());
}

#[sqlx::test]
async fn operations_access_without_valid_token_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let other_group = server.create_group().await;

    // Without token.
    let response = server
        .get(format!("/data/{}/operation?operations_to_skip=0", group.id))
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Unauthorized);
    let response = server
        .post(format!("/data/{}/operation", group.id))
        .json(&[operation(group.id, 1)])
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Unauthorized);

    // With another group token.
    let response = server
        .get(format!("/data/{}/operation?operations_to_skip=0", group.id))
        .header(other_group.token_header())
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Forbidden);
    let response = server
        .post(format!("/data/{}/operation", group.id))
        .header(other_group.token_header())
        .json(&[operation(group.id, 1)])
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Forbidden);

    assert!(server.operations(&group, 0).await.is_empty());
}

#[sqlx::test]
async fn query_blocks(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let other_group = server.create_group().await;
    let operations = (1..=5).map(|i| operation(group.id, i)).collect::<Vec<_>>();
    let response = server.upload_operations(&group, &operations).await;
    assert_eq!(response.status(), Status::Ok);

    let expected = operations
        .chunks(2)
        .map(|chunk| {
            let mut hasher = Sha256::new();
            for operation in chunk {
                hasher.update(operation.checksum.as_ref());
            }
            hasher.finalize().to_vec()
        })
        .collect::<Vec<_>>();

    assert_eq!(blocks(&server, &group, 2).await, expected);
    assert!(blocks(&server, &other_group, 2).await.is_empty());
}

#[sqlx::test]
async fn query_blocks_without_valid_token_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let other_group = server.create_group().await;

    let response = server
        .get(format!("/data/{}/block?items_per_block=2", group.id))
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Unauthorized);

    let response = server
        .get(format!("/data/{}/block?items_per_block=2", group.id))
        .header(other_group.token_header())
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Forbidden);
}

#[sqlx::test]
async fn purge_operations(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let operations = (1..=3).map(|i| operation(group.id, i)).collect::<Vec<_>>();
    let response = server.upload_operations(&group, &operations).await;
    assert_eq!(response.status(), Status::Ok);
    let blocks_before = blocks(&server, &group, 2).await;

    let purged_ids = ids(&operations[..2]);
    // Duplicated ids are allowed.
    assert_eq!(
        purge(&server, &group, &[purged_ids[0], purged_ids[1], purged_ids[0]]).await,
        Status::Ok
    );

    let received = server.operations(&group, 0).await;
    assert_eq!(ids(&received), ids(&operations));
    for (received, original) in received.iter().zip(&operations) {
        // The body is wiped out, but the id, checksum, and creation time are kept.
        let is_purged = purged_ids.contains(&received.id.into());
        assert_eq!(received.data.as_ref().is_empty(), is_purged);
        assert_eq!(received.checksum.as_ref(), original.checksum.as_ref());
        assert_eq!(received.created_at.as_ref(), original.created_at.as_ref());
    }
    assert_eq!(blocks(&server, &group, 2).await, blocks_before);

    // Purging is idempotent.
    assert_eq!(purge(&server, &group, &purged_ids).await, Status::Ok);

    // Reuploading a purged operation does not restore its body.
    let response = server.upload_operations(&group, &operations).await;
    assert_eq!(response.status(), Status::Ok);
    let received = server.operations(&group, 0).await;
    assert!(received[0].data.as_ref().is_empty());
}

#[sqlx::test]
async fn purge_unknown_operation_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let operation = operation(group.id, 1);
    let response = server.upload_operations(&group, std::slice::from_ref(&operation)).await;
    assert_eq!(response.status(), Status::Ok);

    assert_eq!(
        purge(&server, &group, &[operation.id.into(), Uuid::new_v4()]).await,
        Status::BadRequest
    );

    // Nothing is purged.
    let received = server.operations(&group, 0).await;
    assert_eq!(received[0].data.as_ref(), operation.data.as_ref());
}

#[sqlx::test]
async fn purge_operation_of_another_group_fails(pool: PgPool) {
    let server = TestServer::new(pool).await;
    let group = server.create_group().await;
    let other_group = server.create_group().await;
    let operation = operation(other_group.id, 1);
    let response = server
        .upload_operations(&other_group, std::slice::from_ref(&operation))
        .await;
    assert_eq!(response.status(), Status::Ok);

    // The operation does not belong to the group.
    assert_eq!(purge(&server, &group, &[operation.id.into()]).await, Status::BadRequest);

    // The token does not grant access to the other group.
    let response = server
        .post(format!("/data/{}/operation/purge", other_group.id))
        .header(group.token_header())
        .json(&PurgeOperations {
            operation_ids: vec![operation.id],
        })
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Forbidden);

    // Without token.
    let response = server
        .post(format!("/data/{}/operation/purge", other_group.id))
        .json(&PurgeOperations {
            operation_ids: vec![operation.id],
        })
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Unauthorized);

    let received = server.operations(&other_group, 0).await;
    assert_eq!(received[0].data.as_ref(), operation.data.as_ref());
}
