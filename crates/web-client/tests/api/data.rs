use reqwest::StatusCode;
use sqlx::PgPool;
use uuid::Uuid;

use crate::server::{TestServer, create_group, operation};

#[sqlx::test(migrations = "../web-server/migrations")]
async fn upload_and_fetch_operations(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;
    let operations = (0..5).map(|index| operation(group.id(), index)).collect::<Vec<_>>();

    group.upload_operations(&operations).await.unwrap();

    let fetched = group.operations(0).await.unwrap();
    assert_eq!(fetched.len(), operations.len());
    for (fetched, uploaded) in fetched.iter().zip(&operations) {
        assert_eq!(fetched.id, uploaded.id);
        assert_eq!(fetched.data, uploaded.data);
    }

    let fetched = group.operations(3).await.unwrap();
    assert_eq!(fetched.len(), 2);
    assert_eq!(fetched[0].id, operations[3].id);
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn operations_of_another_group_are_not_visible(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let group = create_group(&client).await;
    let another_group = create_group(&client).await;
    group.upload_operations(&[operation(group.id(), 0)]).await.unwrap();

    assert!(another_group.operations(0).await.unwrap().is_empty());
    assert!(another_group.blocks(10).await.unwrap().0.is_empty());
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn upload_operation_of_another_group_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;

    let error = group
        .upload_operations(&[operation(Uuid::new_v4().into(), 0)])
        .await
        .unwrap_err();

    assert_eq!(error.status(), Some(StatusCode::BAD_REQUEST));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn blocks(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;
    assert!(group.blocks(2).await.unwrap().0.is_empty());

    let operations = (0..5).map(|index| operation(group.id(), index)).collect::<Vec<_>>();
    group.upload_operations(&operations).await.unwrap();

    assert_eq!(group.blocks(2).await.unwrap().0.len(), 3);
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn purge_operations(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;
    let operations = (0..3).map(|index| operation(group.id(), index)).collect::<Vec<_>>();
    group.upload_operations(&operations).await.unwrap();

    group.purge_operations(vec![operations[1].id]).await.unwrap();

    let fetched = group.operations(0).await.unwrap();
    assert_eq!(fetched.len(), 3);
    assert!(fetched[0].data.is_some());
    // The purged operation keeps its id and checksum but loses its body.
    assert_eq!(fetched[1].id, operations[1].id);
    assert_eq!(fetched[1].checksum.as_ref(), operations[1].checksum.as_ref());
    assert!(fetched[1].data.is_none());
    assert!(fetched[2].data.is_some());
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn purge_operation_of_another_group_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let group = create_group(&client).await;
    let another_group = create_group(&client).await;
    let operation = operation(group.id(), 0);
    group.upload_operations(std::slice::from_ref(&operation)).await.unwrap();

    let error = another_group.purge_operations(vec![operation.id]).await.unwrap_err();

    assert_eq!(error.status(), Some(StatusCode::BAD_REQUEST));
    assert!(group.operations(0).await.unwrap()[0].data.is_some());
}
