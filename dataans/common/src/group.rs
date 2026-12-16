use std::fmt;

use derive_more::{AsRef, From, Into};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

use crate::CreationDate;

/// Represents a sync device group ID.
#[derive(
    Serialize, Deserialize, Debug, Default, Copy, Clone, Eq, PartialEq, Hash, PartialOrd, Ord, From, Into, AsRef,
)]
pub struct Id(Uuid);

impl Id {
    /// Returns the inner ID.
    pub fn inner(&self) -> Uuid {
        self.0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Represents a sync device group name.
///
/// The group name cannot be changed after the group is created.
#[derive(Serialize, Deserialize, Debug, Default, Clone, Eq, PartialEq, From, Into, AsRef)]
pub struct Name(String);

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Sync device group password.
///
/// The app never stores the password: it derives the group master key from it.
/// The password is zeroized on drop and redacted in `Debug` output.
#[derive(Debug, Clone)]
pub struct Password(SecretString);

impl Password {
    /// Returns the password as a [SecretString].
    pub fn secret(&self) -> &SecretString {
        &self.0
    }
}

impl From<String> for Password {
    fn from(password: String) -> Self {
        Self(password.into())
    }
}

impl Serialize for Password {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // The frontend sends the password to the backend, so it must be serializable.
        self.0.expose_secret().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Password {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::from)
    }
}

/// Represents a sync device group.
///
/// The group is a set of devices that share the same spaces.
/// Every space belongs to exactly one group.
///
/// Read more: [Sync Device Groups][1], section "Sync Device Group".
///
/// [1]: ../../../doc/sync_groups.md#sync-device-group
#[derive(Serialize, Deserialize, Debug, Clone, Eq, PartialEq)]
pub struct Group {
    /// Group ID.
    pub id: Id,
    /// Group name.
    pub name: Name,
    /// Creation date.
    pub created_at: CreationDate,
}

/// Data that the app needs to create the group.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CreateGroup {
    /// Group name.
    pub name: Name,
    /// Group password.
    pub password: Password,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_is_not_printed() {
        let create_group = CreateGroup {
            name: Name::from("work".to_owned()),
            password: Password::from("secret-password".to_owned()),
        };

        let debug = format!("{create_group:?}");

        assert!(!debug.contains("secret-password"));
        assert!(debug.contains("work"));
    }

    #[test]
    fn password_serialization() {
        let password = Password::from("secret-password".to_owned());

        let json = serde_json::to_string(&password).unwrap();
        let deserialized: Password = serde_json::from_str(&json).unwrap();

        assert_eq!(json, r#""secret-password""#);
        assert_eq!(deserialized.secret().expose_secret(), "secret-password");
    }
}
