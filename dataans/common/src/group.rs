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

/// Sync device group color: a CSS hex color (`#rrggbb`).
///
/// The app renders the group name with this background color.
/// The group is created with the [DEFAULT_GROUP_COLOR]. The user can change it after the group creation.
#[derive(Serialize, Deserialize, Debug, Clone, Eq, PartialEq, From, Into, AsRef)]
pub struct Color(String);

/// The color of every new group.
pub const DEFAULT_GROUP_COLOR: &str = "#70628a";

impl Color {
    /// Returns `true` if the color is a CSS hex color in the `#rrggbb` format.
    pub fn is_valid(&self) -> bool {
        self.0
            .strip_prefix('#')
            .is_some_and(|hex| hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()))
    }

    /// Returns `true` if dark text is more readable on this color than light text.
    ///
    /// The color is light if its [relative luminance][1] is above the point where black and white text have the same contrast.
    /// An invalid color is treated as dark.
    ///
    /// [1]: https://www.w3.org/TR/WCAG21/#dfn-relative-luminance
    pub fn is_light(&self) -> bool {
        const EQUAL_CONTRAST_LUMINANCE: f64 = 0.179;

        if !self.is_valid() {
            return false;
        }

        let channel = |index: usize| {
            let value = u8::from_str_radix(&self.0[index..index + 2], 16).expect("color is valid");
            let value = f64::from(value) / 255.0;

            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        let luminance = 0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5);

        EQUAL_CONTRAST_LUMINANCE < luminance
    }
}

impl Default for Color {
    fn default() -> Self {
        Self(DEFAULT_GROUP_COLOR.to_owned())
    }
}

impl fmt::Display for Color {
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
    /// Group color.
    pub color: Color,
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
    fn color_validation() {
        assert!(Color::default().is_valid());
        assert!(Color::from("#A0b1C2".to_owned()).is_valid());

        for invalid in [
            "",
            "#",
            "70628a",
            "#70628",
            "#70628a0",
            "#70628g",
            "red",
            "#７０６２８a",
        ] {
            assert!(!Color::from(invalid.to_owned()).is_valid(), "{invalid}");
        }
    }

    #[test]
    fn light_colors() {
        for light in ["#ffffff", "#ffeb3b", "#a5d6a7", "#ababad"] {
            assert!(Color::from(light.to_owned()).is_light(), "{light}");
        }
        for dark in [DEFAULT_GROUP_COLOR, "#000000", "#232634", "#1565c0", "invalid"] {
            assert!(!Color::from(dark.to_owned()).is_light(), "{dark}");
        }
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
