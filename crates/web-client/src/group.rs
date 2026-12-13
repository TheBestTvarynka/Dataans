use std::sync::{Arc, RwLock};

use bytes::Bytes;
use dataans_crypto::{CryptoError, OperationChecksum};
use reqwest::header::HeaderValue;
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use secrecy::ExposeSecret;
use time::{Duration, OffsetDateTime};
use web_api_types::{
    Blocks, CreationDate, FileId, GROUP_TOKEN_HEADER, GroupId, GroupToken, Operation, OperationId, PurgeOperations,
};

use crate::{Client, ClientResult, Error, GroupKeys, jwt};

/// The group token is reissued when it expires earlier than this period from now.
///
/// The sync server issues tokens valid for 7 days.
/// A token is reissued in advance, so a token never expires in the middle of the sync process.
const TOKEN_EXPIRATION_LEEWAY: Duration = Duration::days(1);

/// Unencrypted group operation.
#[derive(Debug, Clone)]
pub struct PlainOperation {
    pub id: OperationId,
    pub created_at: CreationDate,
    pub body: OperationBody,
}

/// Group operation body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationBody {
    /// Unencrypted operation body.
    ///
    /// The client encrypts it and computes its checksum before uploading.
    /// After downloading, the client decrypts it and verifies its checksum.
    Data(Vec<u8>),
    /// Purged operation.
    ///
    /// The body is wiped out, but the checksum is kept.
    Purged(OperationChecksum),
}

#[derive(Clone)]
struct CachedToken {
    token: GroupToken,
    /// `None` if the expiration time cannot be extracted from the token.
    /// Such a token is used until the sync server rejects it.
    expires_at: Option<OffsetDateTime>,
}

impl CachedToken {
    fn new(group_id: GroupId, token: GroupToken) -> Self {
        let expires_at = match jwt::group_token_claims(token.expose_secret()) {
            Ok(claims) if claims.group_id == group_id => Some(claims.exp.into()),
            Ok(claims) => {
                warn!(?group_id, token_group_id = ?claims.group_id, "Group token belongs to another group");

                // The token is useless, so it is reissued before the next request.
                Some(OffsetDateTime::UNIX_EPOCH)
            }
            Err(error) => {
                warn!(%error, "Failed to extract the group token claims");

                None
            }
        };

        Self { token, expires_at }
    }

    fn is_fresh(&self) -> bool {
        self.expires_at
            .is_none_or(|expires_at| OffsetDateTime::now_utc() + TOKEN_EXPIRATION_LEEWAY < expires_at)
    }
}

/// Sync server API client for one sync device group.
///
/// Every request carries the group token in the [GROUP_TOKEN_HEADER] header.
/// Operations and files are encrypted with the group encryption key before uploading and decrypted after downloading.
///
/// The client reissues the group token using the group authentication key when:
///
/// * The token is missing.
/// * The token has expired or is about to expire.
/// * The sync server rejects the token with `401 Unauthorized`; the request is then retried once.
///
/// Read more: [Sync Device Groups][1], section "Access model".
///
/// The client is cheap to clone: clones share the same [Client], keys, and group token.
///
/// [1]: ../../../doc/sync_groups.md#access-model
#[derive(Clone)]
pub struct GroupClient {
    client: Arc<Client>,
    id: GroupId,
    keys: Arc<GroupKeys>,
    token: Arc<RwLock<Option<CachedToken>>>,
}

impl std::fmt::Debug for GroupClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupClient")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl GroupClient {
    pub(crate) fn new(client: Arc<Client>, id: GroupId, keys: Arc<GroupKeys>, token: Option<GroupToken>) -> Self {
        Self {
            client,
            id,
            keys,
            token: Arc::new(RwLock::new(token.map(|token| CachedToken::new(id, token)))),
        }
    }

    /// Returns the group id.
    pub fn id(&self) -> GroupId {
        self.id
    }

    /// Returns the group keys.
    pub fn keys(&self) -> &Arc<GroupKeys> {
        &self.keys
    }

    /// Returns the current group token.
    ///
    /// The device may store it to avoid reissuing the token on the next start.
    pub fn token(&self) -> Option<GroupToken> {
        self.cached_token().map(|cached| cached.token)
    }

    /// Requests the group operation block checksums.
    pub async fn blocks(&self, items_per_block: usize) -> ClientResult<Blocks> {
        let path = format!("data/block?items_per_block={items_per_block}");

        Ok(self.send(Method::GET, &path, &|request| request).await?.json().await?)
    }

    /// Requests the group operations.
    ///
    /// The sync server skips the first `operations_to_skip` operations and returns the rest of them.
    /// Operation bodies are decrypted and verified against their checksums.
    pub async fn operations(&self, operations_to_skip: usize) -> ClientResult<Vec<PlainOperation>> {
        let path = format!("data/operation?operations_to_skip={operations_to_skip}");

        let operations: Vec<Operation> = self.send(Method::GET, &path, &|request| request).await?.json().await?;

        operations
            .into_iter()
            .map(|operation| {
                let body = match operation.data {
                    Some(data) => OperationBody::Data(
                        self.keys
                            .decrypt_operation(data.as_ref(), operation.checksum.as_ref())
                            .map_err(|error| match error {
                                CryptoError::ChecksumMismatch => Error::ChecksumMismatch(operation.id),
                                error => error.into(),
                            })?,
                    ),
                    None => OperationBody::Purged(OperationChecksum::try_from(operation.checksum.as_ref().as_slice())?),
                };

                Ok(PlainOperation {
                    id: operation.id,
                    created_at: operation.created_at,
                    body,
                })
            })
            .collect()
    }

    /// Encrypts and uploads operations to the group.
    ///
    /// Purged operations are uploaded as stubs with checksums only.
    pub async fn upload_operations(&self, operations: &[PlainOperation]) -> ClientResult<()> {
        let operations = operations
            .iter()
            .map(|operation| {
                let (data, checksum) = match &operation.body {
                    OperationBody::Data(data) => {
                        let encrypted = self.keys.encrypt_operation(data)?;

                        (Some(encrypted.data.into()), encrypted.checksum)
                    }
                    OperationBody::Purged(checksum) => (None, *checksum),
                };

                Ok(Operation {
                    id: operation.id,
                    group_id: self.id,
                    created_at: operation.created_at,
                    data,
                    checksum: checksum.as_bytes().to_vec().into(),
                })
            })
            .collect::<ClientResult<Vec<_>>>()?;

        self.send(Method::POST, "data/operation", &|request| request.json(&operations))
            .await?;

        Ok(())
    }

    /// Wipes out bodies of the group operations.
    ///
    /// Operation ids, checksums, and creation times are kept.
    pub async fn purge_operations(&self, operation_ids: Vec<OperationId>) -> ClientResult<()> {
        let request = PurgeOperations { operation_ids };

        self.send(Method::POST, "data/operation/purge", &|builder| builder.json(&request))
            .await?;

        Ok(())
    }

    /// Encrypts and uploads the file to the group.
    pub async fn upload_file(&self, id: FileId, data: &[u8]) -> ClientResult<()> {
        let path = format!("group/file/{}", id.as_ref());
        // `Bytes` is cheap to clone, so the request can be retried without copying the file.
        let data = Bytes::from(self.keys.encryption_key().encrypt(data)?);

        self.send(Method::POST, &path, &|request| request.body(data.clone()))
            .await?;

        Ok(())
    }

    /// Checks whether the file exists in the group.
    pub async fn file_exists(&self, id: FileId) -> ClientResult<bool> {
        let path = format!("group/file/{}/exists", id.as_ref());

        Ok(self.send(Method::GET, &path, &|request| request).await?.json().await?)
    }

    /// Downloads and decrypts the group file.
    pub async fn download_file(&self, id: FileId) -> ClientResult<Vec<u8>> {
        let path = format!("group/file/{}", id.as_ref());

        let data = self.send(Method::GET, &path, &|request| request).await?.bytes().await?;

        Ok(self.keys.encryption_key().decrypt(&data)?)
    }

    /// Deletes the group file.
    pub async fn delete_file(&self, id: FileId) -> ClientResult<()> {
        let path = format!("group/file/{}", id.as_ref());

        self.send(Method::DELETE, &path, &|request| request).await?;

        Ok(())
    }

    /// Deletes the group with all its operations and files.
    ///
    /// The deleted group cannot be recreated, but its name can be used for a new group.
    pub async fn delete(self) -> ClientResult<()> {
        self.send(Method::DELETE, "group", &|request| request).await?;

        Ok(())
    }

    /// Sends the request with the group token.
    ///
    /// `build` adds the request body and may be called twice when the request is retried with a reissued token.
    async fn send(
        &self,
        method: Method,
        path: &str,
        build: &(dyn Fn(RequestBuilder) -> RequestBuilder + Sync),
    ) -> ClientResult<Response> {
        let token = match self.cached_token().filter(CachedToken::is_fresh) {
            Some(cached) => cached.token,
            None => self.reissue_token().await?,
        };

        let request =
            build(self.client.request(method.clone(), path)?).header(GROUP_TOKEN_HEADER, token_header(&token)?);
        match self.client.send(request).await {
            Err(Error::Api {
                status: StatusCode::UNAUTHORIZED,
                message,
            }) => {
                debug!(group_id = ?self.id, %message, "Sync server rejected the group token");

                let token = self.reissue_token().await?;
                let request =
                    build(self.client.request(method, path)?).header(GROUP_TOKEN_HEADER, token_header(&token)?);

                self.client.send(request).await
            }
            result => result,
        }
    }

    /// Requests a new group token and caches it.
    async fn reissue_token(&self) -> ClientResult<GroupToken> {
        debug!(group_id = ?self.id, "Reissuing the group token");

        let access = self
            .client
            .authenticate_group(self.keys.name_hash(), self.keys.authentication_key())
            .await?;
        if access.id != self.id {
            return Err(Error::GroupMismatch {
                expected: self.id,
                actual: access.id,
            });
        }

        *self.token.write().unwrap_or_else(|poisoned| poisoned.into_inner()) =
            Some(CachedToken::new(self.id, access.token.clone()));

        Ok(access.token)
    }

    fn cached_token(&self) -> Option<CachedToken> {
        self.token
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

/// Creates the group token header value.
///
/// The header value is marked as sensitive, so it is not printed.
fn token_header(token: &GroupToken) -> ClientResult<HeaderValue> {
    let mut header = HeaderValue::from_str(token.expose_secret())?;
    header.set_sensitive(true);

    Ok(header)
}
