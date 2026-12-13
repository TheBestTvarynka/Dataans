mod data;
mod file;
mod group;

use std::str::FromStr;

pub use data::*;
pub use file::*;
pub use group::*;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use rocket::get;
use rocket::http::{ContentType, Status};
use rocket::request::{FromRequest, Outcome, Request};
use rocket::response::{self, Responder, Response};
use serde::Deserialize;
use uuid::Uuid;
use web_api_types::{GROUP_TOKEN_HEADER, VERSION_HEADER};

use crate::{Error, WebServerState};

pub const AUTH_HEADER_NAME: &str = "cf-access-jwt-assertion";

#[get("/")]
pub fn health() -> &'static str {
    "ok"
}

#[get("/auth")]
pub fn health_auth(_u: UserContext) -> &'static str {
    "auth_ok"
}

pub struct AuthorizationPage(&'static str);

impl<'r, 'o: 'r> Responder<'r, 'o> for AuthorizationPage {
    fn respond_to(self, _req: &'r Request<'_>) -> response::Result<'o> {
        Response::build()
            .status(Status::Ok)
            .header(ContentType::HTML)
            .sized_body(self.0.len(), std::io::Cursor::new(self.0))
            .ok()
    }
}

/// Authorization page.
///
/// The Dataans app opens this page in the CF-Auth window to obtain the Cloudflare Access token.
/// The `dev` build serves a page that generates a dummy token because there is no Cloudflare Access in front of the local server.
#[get("/authorize.html")]
pub async fn cf_token(_u: UserContext) -> AuthorizationPage {
    #[cfg(not(feature = "dev"))]
    let page = include_str!("../../authorize.html");
    #[cfg(feature = "dev")]
    let page = include_str!("../../authorize.dev.html");

    AuthorizationPage(page)
}

/// The sync server version without the patch number.
///
/// Clients must send the same version in the [VERSION_HEADER] header.
pub const SERVER_VERSION: &str = version_without_patch(env!("CARGO_PKG_VERSION"));

const fn version_without_patch(version: &'static str) -> &'static str {
    let bytes = version.as_bytes();
    let mut dots = 0;
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'.' {
            dots += 1;

            if dots == 2 {
                return version.split_at(i).0;
            }
        }

        i += 1;
    }

    version
}

fn state<'r>(req: &'r Request<'_>) -> Result<&'r WebServerState, Error> {
    req.rocket()
        .state::<WebServerState>()
        .ok_or(Error::Internal("missing Rocket state"))
}

/// Client version guard.
///
/// Rejects requests from clients whose version is not compatible with the sync server version.
#[derive(Debug)]
pub struct ClientVersion;

#[rocket::async_trait]
impl<'r> FromRequest<'r> for ClientVersion {
    type Error = Error;

    async fn from_request(req: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        match req.headers().get_one(VERSION_HEADER) {
            Some(version) if version == SERVER_VERSION => Outcome::Success(ClientVersion),
            Some(version) => Outcome::Error((
                Status::BadRequest,
                Error::IncompatibleVersion(format!("expected {SERVER_VERSION} but got {version}")),
            )),
            None => Outcome::Error((
                Status::BadRequest,
                Error::IncompatibleVersion(format!("missing {VERSION_HEADER} header")),
            )),
        }
    }
}

/// Group access guard.
///
/// Verifies the group access token from the [GROUP_TOKEN_HEADER] header and checks that the group is not deleted.
#[derive(Debug)]
pub struct GroupContext {
    group_id: Uuid,
}

impl GroupContext {
    /// Checks that the token allows access to the requested group.
    pub fn authorize(&self, group_id: impl Into<Uuid>) -> Result<Uuid, Error> {
        let group_id = group_id.into();

        if self.group_id != group_id {
            return Err(Error::AccessDenied(
                "group token does not grant access to the requested group",
            ));
        }

        Ok(group_id)
    }
}

#[rocket::async_trait]
impl<'r> FromRequest<'r> for GroupContext {
    type Error = Error;

    async fn from_request(req: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        let Some(token) = req.headers().get_one(GROUP_TOKEN_HEADER) else {
            return Outcome::Error((Status::Unauthorized, Error::Unauthorized("missing group token")));
        };

        let state = match state(req) {
            Ok(state) => state,
            Err(err) => return Outcome::Error((Status::InternalServerError, err)),
        };

        match state.group_service.authorize(token).await {
            Ok(group_id) => Outcome::Success(GroupContext { group_id }),
            Err(err @ Error::Unauthorized(_)) => Outcome::Error((Status::Unauthorized, err)),
            Err(err @ Error::Gone(_)) => Outcome::Error((Status::Gone, err)),
            Err(err) => {
                error!(error = ?err, "Failed to authorize group token");

                Outcome::Error((Status::InternalServerError, err))
            }
        }
    }
}

#[derive(Debug)]
pub struct UserContext;

#[rocket::async_trait]
impl<'r> FromRequest<'r> for UserContext {
    type Error = Error;

    async fn from_request(req: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        // Only for local development!
        // The `dev` build does not verify authentication tokens, so requests without a token are allowed.
        // Tests do not have Cloudflare Access in front of the server either.
        if cfg!(any(feature = "dev", test)) {
            return Outcome::Success(UserContext);
        }

        let Some(token) = req.headers().get_one(AUTH_HEADER_NAME) else {
            return Outcome::Error((
                Status::Unauthorized,
                Error::Unauthorized("missing authentication token"),
            ));
        };

        let state = match state(req) {
            Ok(state) => state,
            Err(err) => return Outcome::Error((Status::InternalServerError, err)),
        };
        if let Err(err) = verify_auth_token(&state.cf_team_name, &state.cf_aud, token).await {
            return Outcome::Error((Status::Unauthorized, err));
        }

        Outcome::Success(UserContext)
    }
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct CloudflareKey {
    kid: String,
    kty: String,
    alg: String,
    #[serde(rename = "use")]
    key_use: String,
    e: String,
    n: String,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct CloudflarePublicCert {
    kid: String,
    cert: String,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct CloudflareCerts {
    keys: Vec<CloudflareKey>,
    public_cert: CloudflarePublicCert,
    public_certs: Vec<CloudflarePublicCert>,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct Claims {
    aud: Vec<String>,
    country: String,
    email: String,
    exp: i64,
    iat: i64,
    identity_nonce: String,
    iss: String,
    nbf: i64,
    sub: Uuid,
    #[serde(rename = "type")]
    claim_type: String,
}

async fn verify_auth_token(team_name: &str, aud: &str, token: &str) -> Result<(), Error> {
    let header = decode_header(token).map_err(|_| Error::Unauthorized("invalid authentication token header"))?;
    let k_id = header
        .kid
        .ok_or_else(|| Error::Unauthorized("authentication token header does not contain 'kid' field"))?;

    let certs = reqwest::get(format!("https://{team_name}.cloudflareaccess.com/cdn-cgi/access/certs"))
        .await?
        .error_for_status()?
        .json::<CloudflareCerts>()
        .await?;

    let key = certs
        .keys
        .iter()
        .find(|k| k.kid == k_id)
        .ok_or_else(|| Error::Unauthorized("authentication token key id does not match any Cloudflare key"))?;
    let decoding_key = DecodingKey::from_rsa_components(&key.n, &key.e)?;
    let mut validation = Validation::new(
        Algorithm::from_str(&key.alg)
            .map_err(|_| Error::Unauthorized("invalid algorithm in authentication token header"))?,
    );
    validation.set_audience(&[aud]);

    let token_data = decode::<Claims>(token, &decoding_key, &validation)?;
    trace!(?token_data, "Decoded authentication token");

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_version_has_no_patch_number() {
        assert_eq!(version_without_patch("0.4.0"), "0.4");
        assert_eq!(version_without_patch("12.34.56-rc.1"), "12.34");
        assert!(env!("CARGO_PKG_VERSION").starts_with(&format!("{SERVER_VERSION}.")));
    }
}
