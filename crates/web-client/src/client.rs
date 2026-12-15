use std::sync::Arc;
use std::time::Duration;

use dataans_crypto::GroupNameHash;
use reqwest::header::{COOKIE, HeaderMap, HeaderValue};
use reqwest::redirect::Policy;
use reqwest::{Method, RequestBuilder, Response};
use secrecy::{ExposeSecret, SecretSlice, SecretString};
use time::OffsetDateTime;
use url::Url;
use web_api_types::{AuthenticateGroup, AuthenticationKey, CreateGroup, FileId, GroupAccess, GroupId, VERSION_HEADER};
use zeroize::Zeroizing;

use crate::group::GroupClient;
use crate::{CLIENT_VERSION, ClientResult, Error, GroupKeys, jwt};

/// Cloudflare Access token (JWT).
///
/// The app obtains it during the sign-in.
/// The token is zeroized on drop and redacted in `Debug` output.
#[derive(Debug, Clone)]
pub struct AuthToken(SecretString);

impl From<String> for AuthToken {
    fn from(token: String) -> Self {
        Self(token.into())
    }
}

impl From<SecretString> for AuthToken {
    fn from(token: SecretString) -> Self {
        Self(token)
    }
}

impl ExposeSecret<str> for AuthToken {
    fn expose_secret(&self) -> &str {
        self.0.expose_secret()
    }
}

/// Sync server API client.
///
/// The client performs requests that do not need a group access token.
/// Use [GroupClient] for group data.
///
/// The application usually has one client shared through [Arc]: group clients keep a reference to it.
#[derive(Debug)]
pub struct Client {
    http: reqwest::Client,
    /// INVARIANT: The URL path ends with `/`, so endpoint paths can be joined to it.
    sync_server: Url,
    auth_token: AuthToken,
    /// Cloudflare Access token expiration time.
    auth_token_expires_at: OffsetDateTime,
}

impl Client {
    /// Creates a new sync server API client.
    ///
    /// `auth_token` is the Cloudflare Access token (JWT) obtained during the sign-in.
    pub fn new(mut sync_server: Url, auth_token: AuthToken) -> ClientResult<Self> {
        let auth_token_expires_at = jwt::expiration_time(auth_token.expose_secret())?;

        if !sync_server.path().ends_with('/') {
            let path = format!("{}/", sync_server.path());
            sync_server.set_path(&path);
        }

        let mut headers = HeaderMap::new();
        // Check the token once, so requests do not fail on an invalid header value.
        auth_cookie(&auth_token)?;
        headers.insert(VERSION_HEADER, HeaderValue::from_static(CLIENT_VERSION));

        let http = reqwest::Client::builder()
            .default_headers(headers)
            // Cloudflare Access redirects requests with invalid tokens to the sign-in page.
            // The redirect must fail the request instead of returning the sign-in page.
            .redirect(Policy::none())
            .http2_keep_alive_interval(Some(Duration::from_secs(30)))
            .http2_keep_alive_timeout(Duration::from_secs(30))
            .http2_keep_alive_while_idle(true)
            .build()?;

        Ok(Self {
            http,
            sync_server,
            auth_token,
            auth_token_expires_at,
        })
    }

    /// Checks that the sync server is up.
    pub async fn health(&self) -> ClientResult<()> {
        self.send(self.request(Method::GET, "health")?).await?;

        Ok(())
    }

    /// Checks that the sync server accepts the authentication token.
    pub async fn auth_health(&self) -> ClientResult<()> {
        self.send(self.request(Method::GET, "health/auth")?).await?;

        Ok(())
    }

    /// Registers a new group on the sync server.
    ///
    /// Returns the group client with the issued group token.
    pub async fn create_group(self: &Arc<Self>, id: GroupId, keys: Arc<GroupKeys>) -> ClientResult<GroupClient> {
        let request = CreateGroup {
            id,
            name_hash: name_hash(keys.name_hash()),
            authentication_key: authentication_key(keys.authentication_key()),
        };
        let access = self
            .send(self.request(Method::POST, "group")?.json(&request))
            .await?
            .json::<GroupAccess>()
            .await?;

        if access.id != id {
            return Err(Error::GroupMismatch {
                expected: id,
                actual: access.id,
            });
        }

        Ok(GroupClient::new(Arc::clone(self), id, keys, Some(access.token)))
    }

    /// Joins the existing group.
    ///
    /// The group is looked up by the group name hash.
    /// Returns the group client with the issued group token.
    pub async fn join_group(self: &Arc<Self>, keys: Arc<GroupKeys>) -> ClientResult<GroupClient> {
        let access = self
            .authenticate_group(keys.name_hash(), keys.authentication_key())
            .await?;

        Ok(GroupClient::new(Arc::clone(self), access.id, keys, Some(access.token)))
    }

    /// Creates a client for the group known to the device.
    ///
    /// `token` is the previously issued group token, if any.
    /// No requests are sent: the group token is issued on the first request when it is missing or expired.
    pub fn group(
        self: &Arc<Self>,
        id: GroupId,
        keys: Arc<GroupKeys>,
        token: Option<web_api_types::GroupToken>,
    ) -> GroupClient {
        GroupClient::new(Arc::clone(self), id, keys, token)
    }

    /// Downloads the file stored before sync device groups were introduced.
    ///
    /// The file is returned as is: it is encrypted with the key used before sync device groups.
    // TODO(#222): remove when all clients have migrated their files to groups.
    #[deprecated = "files must be downloaded from their groups"]
    pub async fn download_legacy_file(&self, id: FileId) -> ClientResult<Vec<u8>> {
        let path = format!("file/{}", id.as_ref());
        let response = self.send(self.request(Method::GET, &path)?).await?;

        Ok(response.bytes().await?.to_vec())
    }

    /// Deletes the file stored before sync device groups were introduced.
    // TODO(#222): remove when all clients have migrated their files to groups.
    #[deprecated = "files must be deleted from their groups"]
    pub async fn delete_legacy_file(&self, id: FileId) -> ClientResult<()> {
        let path = format!("file/{}", id.as_ref());
        self.send(self.request(Method::DELETE, &path)?).await?;

        Ok(())
    }

    /// Exchanges the group name hash and authentication key for a new group token.
    pub(crate) async fn authenticate_group(
        &self,
        name_hash: &GroupNameHash,
        authentication_key: &dataans_crypto::AuthenticationKey,
    ) -> ClientResult<GroupAccess> {
        let request = AuthenticateGroup {
            name_hash: self::name_hash(name_hash),
            authentication_key: self::authentication_key(authentication_key),
        };

        Ok(self
            .send(self.request(Method::POST, "group/auth")?.json(&request))
            .await?
            .json::<GroupAccess>()
            .await?)
    }

    /// Creates a request to the sync server endpoint.
    ///
    /// `path` is relative to the sync server URL.
    pub(crate) fn request(&self, method: Method, path: &str) -> ClientResult<RequestBuilder> {
        if self.auth_token_expires_at <= OffsetDateTime::now_utc() {
            return Err(Error::AuthTokenExpired(self.auth_token_expires_at));
        }

        Ok(self
            .http
            .request(method, self.sync_server.join(path)?)
            .header(COOKIE, auth_cookie(&self.auth_token)?))
    }

    /// Sends the request and converts unsuccessful responses into [Error::Api].
    pub(crate) async fn send(&self, request: RequestBuilder) -> ClientResult<Response> {
        let response = request.send().await?;

        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }

        let message = response.text().await.unwrap_or_default();
        debug!(%status, %message, "Sync server rejected the request");

        Err(Error::Api { status, message })
    }
}

/// Creates the Cloudflare Access cookie header value.
///
/// The header value is marked as sensitive, so it is not printed.
fn auth_cookie(auth_token: &AuthToken) -> ClientResult<HeaderValue> {
    let cookie = Zeroizing::new(format!("CF_Authorization={}", auth_token.expose_secret()));

    let mut header = HeaderValue::from_str(&cookie)?;
    header.set_sensitive(true);

    Ok(header)
}

fn authentication_key(key: &dataans_crypto::AuthenticationKey) -> AuthenticationKey {
    // The key is copied into the secret box directly, so the copy is zeroized on drop too.
    SecretSlice::from(key.expose_secret().to_vec()).into()
}

fn name_hash(name_hash: &GroupNameHash) -> web_api_types::GroupNameHash {
    name_hash.as_bytes().to_vec().into()
}
