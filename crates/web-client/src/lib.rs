//! Dataans sync server API client.
//!
//! The client covers every operation the [`web-server`][1] supports.
//! It encrypts operations and files before uploading and decrypts them after downloading using keys from the [dataans_crypto] crate.
//! Read more: [Sync Device Groups][2], sections "Encryption key derivation" and "Access model".
//!
//! The client does not read the environment.
//! All tokens and keys are passed in constructors:
//!
//! * [Client::new] takes the Cloudflare Access token.
//!
//! All keys and tokens are kept in [secrecy] types: they are zeroized on drop and never logged.
//! * [Client::create_group], [Client::join_group], and [Client::group] take the group keys derived from the group master key and, optionally, a previously issued group token.
//!
//! [GroupClient] reissues the group token automatically when it expires.
//!
//! [1]: ../../web-server/README.md
//! [2]: ../../../doc/sync_groups.md#encryption-key-derivation

#[macro_use]
extern crate tracing;

mod client;
mod error;
mod group;
mod jwt;

pub use client::{AuthToken, Client};
pub use dataans_crypto::{self, GroupKeys, MasterKey};
pub use error::{ClientResult, Error};
pub use group::{GroupClient, OperationBody, PlainOperation};
pub use reqwest::StatusCode;

/// Client version without the patch number.
///
/// INVARIANT: The client version is the same as the `web-server` version, so the client sends a compatible version in the [web_api_types::VERSION_HEADER] header.
pub const CLIENT_VERSION: &str = concat!(env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR"));
