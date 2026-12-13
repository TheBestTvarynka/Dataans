use std::sync::{Arc, RwLock};

use bytes::Bytes;
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use time::{Duration, OffsetDateTime};
use web_api_types::{
    AuthenticationKey, Blocks, FileId, GROUP_TOKEN_HEADER, GroupId, GroupNameHash, GroupToken, Operation, OperationId,
    PurgeOperations,
};

use crate::{Client, ClientResult, Error, jwt};

/// The group token is reissued when it expires earlier than this period from now.
///
/// It prevents requests with a token that expires while the request is in flight.
const TOKEN_EXPIRATION_LEEWAY: Duration = Duration::minutes(1);

/// Group credentials.
///
/// Both values are derived from the group name and password on the device.
/// Read more: [Sync Device Groups][1], section "Encryption key derivation".
///
/// [1]: ../../../doc/sync_groups.md#encryption-key-derivation
#[derive(Debug, Clone)]
pub struct GroupCredentials {
    pub name_hash: GroupNameHash,
    pub authentication_key: AuthenticationKey,
}

#[derive(Clone)]
struct CachedToken {
    token: GroupToken,
    /// `None` if the expiration time cannot be extracted from the token.
    /// Such a token is used until the sync server rejects it.
    expires_at: Option<OffsetDateTime>,
}

impl CachedToken {
    fn new(token: GroupToken) -> Self {
        let expires_at = jwt::expiration_time(token.as_ref())
            .inspect_err(|error| warn!(%error, "Failed to extract the group token expiration time"))
            .ok();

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
/// The client reissues the group token using the group credentials when:
///
/// * The token is missing.
/// * The token has expired or is about to expire.
/// * The sync server rejects the token with `401 Unauthorized`; the request is then retried once.
///
/// Read more: [Sync Device Groups][1], section "Access model".
///
/// The client is cheap to clone: clones share the same group token.
///
/// [1]: ../../../doc/sync_groups.md#access-model
#[derive(Clone)]
pub struct GroupClient {
    client: Client,
    id: GroupId,
    credentials: GroupCredentials,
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
    pub(crate) fn new(client: Client, id: GroupId, credentials: GroupCredentials, token: Option<GroupToken>) -> Self {
        Self {
            client,
            id,
            credentials,
            token: Arc::new(RwLock::new(token.map(CachedToken::new))),
        }
    }

    /// Returns the group id.
    pub fn id(&self) -> GroupId {
        self.id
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
    /// Purged operations do not have bodies.
    pub async fn operations(&self, operations_to_skip: usize) -> ClientResult<Vec<Operation>> {
        let path = format!("data/operation?operations_to_skip={operations_to_skip}");

        Ok(self.send(Method::GET, &path, &|request| request).await?.json().await?)
    }

    /// Uploads operations to the group.
    ///
    /// Every operation must belong to the group.
    pub async fn upload_operations(&self, operations: &[Operation]) -> ClientResult<()> {
        self.send(Method::POST, "data/operation", &|request| request.json(operations))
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

    /// Uploads the encrypted file to the group.
    pub async fn upload_file(&self, id: FileId, data: Vec<u8>) -> ClientResult<()> {
        let path = format!("group/file/{}", id.as_ref());
        // `Bytes` is cheap to clone, so the request can be retried without copying the file.
        let data = Bytes::from(data);

        self.send(Method::POST, &path, &|request| request.body(data.clone()))
            .await?;

        Ok(())
    }

    /// Checks whether the file exists in the group.
    pub async fn file_exists(&self, id: FileId) -> ClientResult<bool> {
        let path = format!("group/file/{}/exists", id.as_ref());

        Ok(self.send(Method::GET, &path, &|request| request).await?.json().await?)
    }

    /// Downloads the encrypted group file.
    pub async fn download_file(&self, id: FileId) -> ClientResult<Vec<u8>> {
        let path = format!("group/file/{}", id.as_ref());

        Ok(self
            .send(Method::GET, &path, &|request| request)
            .await?
            .bytes()
            .await?
            .to_vec())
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

        let request = build(self.client.request(method.clone(), path)?).header(GROUP_TOKEN_HEADER, token.as_ref());
        match self.client.send(request).await {
            Err(Error::Api {
                status: StatusCode::UNAUTHORIZED,
                message,
            }) => {
                debug!(group_id = ?self.id, %message, "Sync server rejected the group token");

                let token = self.reissue_token().await?;
                let request = build(self.client.request(method, path)?).header(GROUP_TOKEN_HEADER, token.as_ref());

                self.client.send(request).await
            }
            result => result,
        }
    }

    /// Requests a new group token and caches it.
    async fn reissue_token(&self) -> ClientResult<GroupToken> {
        debug!(group_id = ?self.id, "Reissuing the group token");

        let access = self.client.authenticate_group(&self.credentials).await?;
        if access.id != self.id {
            return Err(Error::GroupMismatch {
                expected: self.id,
                actual: access.id,
            });
        }

        *self.token.write().unwrap_or_else(|poisoned| poisoned.into_inner()) =
            Some(CachedToken::new(access.token.clone()));

        Ok(access.token)
    }

    fn cached_token(&self) -> Option<CachedToken> {
        self.token
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}
