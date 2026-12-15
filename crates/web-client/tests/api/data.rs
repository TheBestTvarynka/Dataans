use reqwest::StatusCode;
use sqlx::PgPool;
use uuid::Uuid;
use web_client::dataans_crypto::CryptoError;
use web_client::{Error, OperationBody, PlainOperation};

use crate::server::{TestServer, create_group, data, group_keys, operation, random_master_key};

#[sqlx::test(migrations = "../web-server/migrations")]
async fn upload_and_fetch_operations(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;
    let operations = (0..5).map(operation).collect::<Vec<_>>();

    group.upload_operations(&operations).await.unwrap();

    let fetched = group.operations(0).await.unwrap();
    assert_eq!(fetched.len(), operations.len());
    for (fetched, uploaded) in fetched.iter().zip(&operations) {
        assert_eq!(fetched.id, uploaded.id);
        assert_eq!(fetched.body, uploaded.body);
    }

    let fetched = group.operations(3).await.unwrap();
    assert_eq!(fetched.len(), 2);
    assert_eq!(fetched[0].id, operations[3].id);
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn operations_are_encrypted(pool: PgPool) {
    let server = TestServer::spawn(pool.clone()).await;
    let group = create_group(&server.client()).await;
    let operation = operation(0);
    let data = data(&operation);

    group.upload_operations(std::slice::from_ref(&operation)).await.unwrap();

    let (stored, checksum): (Vec<u8>, Vec<u8>) = sqlx::query_as("select data, checksum from operation where id = $1")
        .bind(Uuid::from(operation.id))
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!stored.windows(data.len()).any(|window| window == data));
    // The checksum is computed over the unencrypted body with the checksum key.
    assert_eq!(
        checksum,
        group.keys().checksum_key().checksum(data).as_bytes().as_slice()
    );
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn operations_are_shared_between_devices(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let name = Uuid::new_v4().to_string();
    let master_key = random_master_key();
    let group = client
        .create_group(Uuid::new_v4().into(), group_keys(&name, &master_key))
        .await
        .unwrap();
    let operation = operation(0);
    group.upload_operations(std::slice::from_ref(&operation)).await.unwrap();

    // Another device knows the group name and password.
    let another_device = client.join_group(group_keys(&name, &master_key)).await.unwrap();

    assert_eq!(another_device.operations(0).await.unwrap()[0].body, operation.body);
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn operations_decryption_with_another_key_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let group = create_group(&client).await;
    group.upload_operations(&[operation(0)]).await.unwrap();

    // The token is valid, but the encryption key is not.
    let another_keys = group_keys("another", &random_master_key());
    let error = client
        .group(group.id(), another_keys, group.token())
        .operations(0)
        .await
        .unwrap_err();

    assert!(matches!(error, Error::Crypto(CryptoError::Decryption(_))));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn operation_with_invalid_checksum_fails(pool: PgPool) {
    let server = TestServer::spawn(pool.clone()).await;
    let group = create_group(&server.client()).await;
    let operation = operation(0);
    group.upload_operations(std::slice::from_ref(&operation)).await.unwrap();

    // The client always computes valid checksums, so the stored one is altered directly.
    let checksum = group.keys().checksum_key().checksum(b"another operation");
    sqlx::query("update operation set checksum = $1 where id = $2")
        .bind(checksum.as_bytes().as_slice())
        .bind(Uuid::from(operation.id))
        .execute(&pool)
        .await
        .unwrap();

    let error = group.operations(0).await.unwrap_err();

    assert!(matches!(error, Error::ChecksumMismatch(id) if id == operation.id));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn upload_purged_operation_stub(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;
    let checksum = group.keys().checksum_key().checksum(b"purged operation");
    let stub = PlainOperation {
        body: OperationBody::Purged(checksum),
        ..operation(0)
    };

    group.upload_operations(std::slice::from_ref(&stub)).await.unwrap();

    assert_eq!(
        group.operations(0).await.unwrap()[0].body,
        OperationBody::Purged(checksum)
    );
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn operations_of_another_group_are_not_visible(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let group = create_group(&client).await;
    let another_group = create_group(&client).await;
    group.upload_operations(&[operation(0)]).await.unwrap();

    assert!(another_group.operations(0).await.unwrap().is_empty());
    assert!(another_group.blocks(10).await.unwrap().0.is_empty());
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn upload_operation_existing_in_another_group_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let group = create_group(&client).await;
    let another_group = create_group(&client).await;
    let operation = operation(0);
    group.upload_operations(std::slice::from_ref(&operation)).await.unwrap();

    let error = another_group.upload_operations(&[operation]).await.unwrap_err();

    assert_eq!(error.status(), Some(StatusCode::BAD_REQUEST));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn blocks(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;
    assert!(group.blocks(2).await.unwrap().0.is_empty());

    let operations = (0..5).map(operation).collect::<Vec<_>>();
    group.upload_operations(&operations).await.unwrap();

    assert_eq!(group.blocks(2).await.unwrap().0.len(), 3);
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn purge_operations(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;
    let operations = (0..3).map(operation).collect::<Vec<_>>();
    group.upload_operations(&operations).await.unwrap();

    group.purge_operations(vec![operations[1].id]).await.unwrap();

    let fetched = group.operations(0).await.unwrap();
    assert_eq!(fetched.len(), 3);
    assert_eq!(fetched[0].body, operations[0].body);
    // The purged operation keeps its id and checksum but loses its body.
    assert_eq!(fetched[1].id, operations[1].id);
    let checksum = group.keys().checksum_key().checksum(data(&operations[1]));
    assert_eq!(fetched[1].body, OperationBody::Purged(checksum));
    assert_eq!(fetched[2].body, operations[2].body);
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn purge_operation_of_another_group_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let group = create_group(&client).await;
    let another_group = create_group(&client).await;
    let operation = operation(0);
    group.upload_operations(std::slice::from_ref(&operation)).await.unwrap();

    let error = another_group.purge_operations(vec![operation.id]).await.unwrap_err();

    assert_eq!(error.status(), Some(StatusCode::BAD_REQUEST));
    assert_eq!(group.operations(0).await.unwrap()[0].body, operation.body);
}
