mod data;
mod error;
mod file;
mod group;
mod user;

pub use data::*;
use derive_more::{AsRef, From, Into};
pub use error::*;
pub use file::*;
pub use group::*;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::serde::rfc3339;
pub use user::*;

/// HTTP header that carries the client version.
///
/// The value is the Dataans version without the patch number, for example, `0.5`.
/// The sync server rejects requests from incompatible clients.
pub const VERSION_HEADER: &str = "dataans_version";

#[derive(Debug, Serialize, Deserialize, AsRef, From, Copy, Clone, Into, PartialEq, Eq, Hash)]
pub struct OperationId(uuid::Uuid);

#[cfg(feature = "server")]
mod impl_from_param {
    use rocket::request::FromParam;
    use uuid::Uuid;

    macro_rules! impl_from_param {
        (id: $id_type:ty) => {
            impl<'a> FromParam<'a> for $id_type {
                type Error = <Uuid as FromParam<'a>>::Error;

                fn from_param(param: &str) -> Result<Self, Self::Error> {
                    Uuid::from_param(param).map(From::from)
                }
            }
        };
    }

    impl_from_param!(id: crate::OperationId);
    impl_from_param!(id: crate::GroupId);
    impl_from_param!(id: crate::FileId);
}

#[derive(Debug, Clone, Serialize, Deserialize, AsRef, From, Into)]
pub struct OperationChecksumValue(Vec<u8>);

#[derive(Debug, Clone, Serialize, Deserialize, AsRef, From, Into)]
pub struct OperationData(Vec<u8>);

#[derive(Debug, Clone, Copy, Serialize, Deserialize, AsRef, From, Into)]
pub struct CreationDate(#[serde(with = "rfc3339")] OffsetDateTime);
