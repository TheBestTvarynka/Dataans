use reqwest::StatusCode;
use sqlx::PgPool;
use uuid::Uuid;
use web_client::dataans_crypto::CryptoError;
use web_client::{Error, GroupKeys, PlainOperation};

use crate::server::{TestServer, create_group, operation, random_master_key};

#[sqlx::test(migrations = "../web-server/migrations")]
async fn upload_and_fetch_operations(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;
    let operations = (0..5).map(|index| operation(&group, index)).collect::<Vec<_>>();

    group.upload_operations(&operations).await.unwrap();

    let fetched = group.operations(0).await.unwrap();
    assert_eq!(fetched.len(), operations.len());
    for (fetched, uploaded) in fetched.iter().zip(&operations) {
        assert_eq!(fetched.id, uploaded.id);
        assert_eq!(fetched.data, uploaded.data);
        assert_eq!(fetched.checksum.as_ref(), uploaded.checksum.as_ref());
    }

    let fetched = group.operations(3).await.unwrap();
    assert_eq!(fetched.len(), 2);
    assert_eq!(fetched[0].id, operations[3].id);
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn operations_are_encrypted(pool: PgPool) {
    let server = TestServer::spawn(pool.clone()).await;
    let group = create_group(&server.client()).await;
    let operation = operation(&group, 0);
    let data = operation.data.clone().unwrap();

    group.upload_operations(std::slice::from_ref(&operation)).await.unwrap();

    let stored: Vec<u8> = sqlx::query_scalar("select data from operation where id = $1")
        .bind(Uuid::from(operation.id))
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!stored.windows(data.len()).any(|window| window == data));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn operations_are_shared_between_devices(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let name = Uuid::new_v4().to_string();
    let master_key = random_master_key();
    let group = client
        .create_group(Uuid::new_v4().into(), GroupKeys::new(&name, &master_key))
        .await
        .unwrap();
    let operation = operation(&group, 0);
    group.upload_operations(std::slice::from_ref(&operation)).await.unwrap();

    // Another device knows the group name and password.
    let another_device = client.join_group(GroupKeys::new(&name, &master_key)).await.unwrap();

    assert_eq!(another_device.operations(0).await.unwrap()[0].data, operation.data);
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn operations_decryption_with_another_key_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let group = create_group(&client).await;
    group.upload_operations(&[operation(&group, 0)]).await.unwrap();

    // The token is valid, but the encryption key is not.
    let another_keys = GroupKeys::new("another", &random_master_key());
    let error = client
        .group(group.id(), another_keys, group.token())
        .operations(0)
        .await
        .unwrap_err();

    assert!(matches!(error, Error::Crypto(CryptoError::Decryption(_))));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn operation_with_invalid_checksum_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;
    let mut operation = operation(&group, 0);
    operation.checksum = group
        .keys()
        .checksum_key()
        .checksum(b"another operation")
        .to_vec()
        .into();
    group.upload_operations(std::slice::from_ref(&operation)).await.unwrap();

    let error = group.operations(0).await.unwrap_err();

    assert!(matches!(error, Error::ChecksumMismatch(id) if id == operation.id));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn upload_purged_operation_stub(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;
    let stub = PlainOperation {
        data: None,
        ..operation(&group, 0)
    };

    group.upload_operations(std::slice::from_ref(&stub)).await.unwrap();

    let fetched = group.operations(0).await.unwrap();
    assert!(fetched[0].data.is_none());
    assert_eq!(fetched[0].checksum.as_ref(), stub.checksum.as_ref());
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn operations_of_another_group_are_not_visible(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let group = create_group(&client).await;
    let another_group = create_group(&client).await;
    group.upload_operations(&[operation(&group, 0)]).await.unwrap();

    assert!(another_group.operations(0).await.unwrap().is_empty());
    assert!(another_group.blocks(10).await.unwrap().0.is_empty());
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn upload_operation_existing_in_another_group_fails(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let client = server.client();
    let group = create_group(&client).await;
    let another_group = create_group(&client).await;
    let operation = operation(&group, 0);
    group.upload_operations(std::slice::from_ref(&operation)).await.unwrap();

    let error = another_group.upload_operations(&[operation]).await.unwrap_err();

    assert_eq!(error.status(), Some(StatusCode::BAD_REQUEST));
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn blocks(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;
    assert!(group.blocks(2).await.unwrap().0.is_empty());

    let operations = (0..5).map(|index| operation(&group, index)).collect::<Vec<_>>();
    group.upload_operations(&operations).await.unwrap();

    assert_eq!(group.blocks(2).await.unwrap().0.len(), 3);
}

#[sqlx::test(migrations = "../web-server/migrations")]
async fn purge_operations(pool: PgPool) {
    let server = TestServer::spawn(pool).await;
    let group = create_group(&server.client()).await;
    let operations = (0..3).map(|index| operation(&group, index)).collect::<Vec<_>>();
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
    let operation = operation(&group, 0);
    group.upload_operations(std::slice::from_ref(&operation)).await.unwrap();

    let error = another_group.purge_operations(vec![operation.id]).await.unwrap_err();

    assert_eq!(error.status(), Some(StatusCode::BAD_REQUEST));
    assert!(group.operations(0).await.unwrap()[0].data.is_some());
}
