//! Dataans sync server API client.
//!
//! The client covers every operation the [`web-server`][1] supports.
//! It sends and receives only encrypted blobs: data encryption and key derivation are the caller's responsibility.
//! Read more: [Sync Device Groups][2], section "Access model".
//!
//! The client does not read the environment.
//! All tokens and keys are passed in constructors:
//!
//! * [Client::new] takes the Cloudflare Access token.
//! * [Client::create_group], [Client::join_group], and [Client::group] take the group credentials and, optionally, a previously issued group token.
//!
//! [GroupClient] reissues the group token automatically when it expires.
//!
//! [1]: ../../web-server/README.md
//! [2]: ../../../doc/sync_groups.md#access-model

#[macro_use]
extern crate tracing;

mod client;
mod error;
mod group;
mod jwt;

pub use client::Client;
pub use error::{ClientResult, Error};
pub use group::{GroupClient, GroupCredentials};

/// Client version without the patch number.
///
/// INVARIANT: The client version is the same as the `web-server` version, so the client sends a compatible version in the [web_api_types::VERSION_HEADER] header.
pub const CLIENT_VERSION: &str = concat!(env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR"));
