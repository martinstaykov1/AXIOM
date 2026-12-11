//! Strict identifier and small-string types.
//!
//! Every identifier is validated on construction **and** on deserialization.
//! Validation is deliberately conservative: lowercase ASCII only for slugs,
//! exact-length lowercase hex for opaque random identifiers, and narrowly
//! bounded opaque resource identifiers. There is no permissive "trim" or
//! case-folding: accepting ` Alice` as `alice` would create ambiguous
//! encodings and authorization bypasses.

use std::fmt;
use std::str::FromStr;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::ValidationError;

// ---------------------------------------------------------------------------
// Validators
// ---------------------------------------------------------------------------

/// Lowercase, unambiguous slug: `[a-z0-9][a-z0-9._-]*`.
fn validate_slug(kind: &'static str, max: usize, value: &str) -> Result<(), ValidationError> {
    if value.is_empty() {
        return Err(ValidationError::Empty { kind });
    }
    if value.chars().count() > max {
        return Err(ValidationError::TooLong { kind, max });
    }
    let mut chars = value.chars();
    let first = chars.next().expect("non-empty checked above");
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return Err(ValidationError::InvalidId {
            kind,
            reason: "must start with a lowercase letter or digit",
        });
    }
    for c in chars {
        if !(c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-')) {
            return Err(ValidationError::InvalidId {
                kind,
                reason: "allowed characters are a-z, 0-9, '.', '_' and '-'",
            });
        }
    }
    Ok(())
}

/// Opaque resource identifier: `[a-z0-9][a-z0-9._:-]*`.
fn validate_resource(value: &str) -> Result<(), ValidationError> {
    const KIND: &str = "resource id";
    if value.is_empty() {
        return Err(ValidationError::Empty { kind: KIND });
    }
    if value.chars().count() > 128 {
        return Err(ValidationError::TooLong {
            kind: KIND,
            max: 128,
        });
    }
    let mut chars = value.chars();
    let first = chars.next().expect("non-empty checked above");
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return Err(ValidationError::InvalidId {
            kind: KIND,
            reason: "must start with a lowercase letter or digit",
        });
    }
    for c in chars {
        if !(c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-' | ':')) {
            return Err(ValidationError::InvalidId {
                kind: KIND,
                reason: "allowed characters are a-z, 0-9, '.', '_', '-' and ':'",
            });
        }
    }
    Ok(())
}

/// Compartment label: `[a-z0-9][a-z0-9._-]*`, max 32.
fn validate_compartment(value: &str) -> Result<(), ValidationError> {
    validate_slug("compartment", 32, value)
}

/// Structured-record field name: `[a-z][a-z0-9_]*`, max 32.
fn validate_field_name(value: &str) -> Result<(), ValidationError> {
    const KIND: &str = "field name";
    if value.is_empty() {
        return Err(ValidationError::Empty { kind: KIND });
    }
    if value.chars().count() > 32 {
        return Err(ValidationError::TooLong {
            kind: KIND,
            max: 32,
        });
    }
    let mut chars = value.chars();
    let first = chars.next().expect("non-empty checked above");
    if !first.is_ascii_lowercase() {
        return Err(ValidationError::InvalidId {
            kind: KIND,
            reason: "must start with a lowercase letter",
        });
    }
    for c in chars {
        if !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
            return Err(ValidationError::InvalidId {
                kind: KIND,
                reason: "allowed characters are a-z, 0-9 and '_'",
            });
        }
    }
    Ok(())
}

/// Exact-length lowercase hex.
fn validate_hex(kind: &'static str, bytes: usize, value: &str) -> Result<(), ValidationError> {
    let expected = bytes.saturating_mul(2);
    if value.len() != expected {
        return Err(ValidationError::InvalidHex { kind });
    }
    if !value
        .bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(ValidationError::InvalidHex { kind });
    }
    Ok(())
}

/// Fill a buffer with OS-backed cryptographic randomness.
pub(crate) fn fill_random(buf: &mut [u8]) -> Result<(), ValidationError> {
    getrandom::fill(buf).map_err(|_| ValidationError::EntropyUnavailable)
}

// ---------------------------------------------------------------------------
// Macro implementations
// ---------------------------------------------------------------------------

macro_rules! define_string_id {
    ($name:ident, $kind:literal, $max:expr, $validate:expr) => {
        #[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            /// Validate and construct.
            pub fn new(value: impl Into<String>) -> Result<Self, ValidationError> {
                let value: String = value.into();
                if value.is_empty() {
                    return Err(ValidationError::Empty { kind: $kind });
                }
                if value.chars().count() > $max {
                    return Err(ValidationError::TooLong {
                        kind: $kind,
                        max: $max,
                    });
                }
                ($validate)(value.as_str())?;
                Ok(Self(value))
            }

            /// Borrow the canonical string.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_tuple(stringify!($name)).field(&self.0).finish()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl FromStr for $name {
            type Err = ValidationError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::new(s)
            }
        }

        impl TryFrom<String> for $name {
            type Error = ValidationError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl TryFrom<&str> for $name {
            type Error = ValidationError;

            fn try_from(value: &str) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let raw = String::deserialize(deserializer)?;
                Self::new(raw).map_err(D::Error::custom)
            }
        }
    };
}

macro_rules! define_hex_id {
    ($name:ident, $kind:literal, $bytes:expr) => {
        #[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            /// Validate and construct.
            pub fn new(value: impl Into<String>) -> Result<Self, ValidationError> {
                let value: String = value.into();
                validate_hex($kind, $bytes, &value)?;
                Ok(Self(value))
            }

            /// Generate a fresh identifier from OS cryptographic randomness.
            pub fn random() -> Result<Self, ValidationError> {
                let mut buf = [0u8; $bytes];
                fill_random(&mut buf)?;
                Ok(Self(hex::encode(buf)))
            }

            /// Borrow the canonical string.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl FromStr for $name {
            type Err = ValidationError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::new(s)
            }
        }

        impl TryFrom<String> for $name {
            type Error = ValidationError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl TryFrom<&str> for $name {
            type Error = ValidationError;

            fn try_from(value: &str) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let raw = String::deserialize(deserializer)?;
                Self::new(raw).map_err(D::Error::custom)
            }
        }
    };
}

// ---------------------------------------------------------------------------
// Identifier types
// ---------------------------------------------------------------------------

define_string_id!(TenantId, "tenant id", 64, |s: &str| {
    validate_slug("tenant id", 64, s)
});
define_string_id!(PrincipalId, "principal id", 64, |s: &str| {
    validate_slug("principal id", 64, s)
});
define_string_id!(GrantId, "grant id", 64, |s: &str| {
    validate_slug("grant id", 64, s)
});
define_string_id!(DestinationId, "destination id", 64, |s: &str| {
    validate_slug("destination id", 64, s)
});
define_string_id!(RecipientId, "recipient id", 64, |s: &str| {
    validate_slug("recipient id", 64, s)
});
define_string_id!(AccountId, "account id", 64, |s: &str| {
    validate_slug("account id", 64, s)
});
define_string_id!(Compartment, "compartment", 32, |s: &str| {
    validate_compartment(s)
});
define_string_id!(FieldName, "field name", 32, |s: &str| {
    validate_field_name(s)
});
define_string_id!(ResourceId, "resource id", 128, |s: &str| {
    validate_resource(s)
});

define_hex_id!(SessionId, "session id", 16);
define_hex_id!(IntentId, "intent id", 16);
define_hex_id!(OperationId, "operation id", 16);
define_hex_id!(RequestId, "request id", 8);

define_hex_id!(CapabilityId, "capability id", 32);

define_hex_id!(ApprovalId, "approval id", 32);

macro_rules! impl_debug_hex_id {
    ($name:ident) => {
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(self, f)
            }
        }
    };
    ($name:ident, opaque) => {
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}(<opaque>)", stringify!($name))
            }
        }
    };
}

impl_debug_hex_id!(SessionId);
impl_debug_hex_id!(IntentId);
impl_debug_hex_id!(OperationId);
impl_debug_hex_id!(RequestId);
impl_debug_hex_id!(CapabilityId, opaque);
impl_debug_hex_id!(ApprovalId, opaque);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_slugs() {
        for value in ["a", "tenant-1", "a.b_c-d", "9lives"] {
            TenantId::new(value).unwrap_or_else(|e| panic!("rejected {value:?}: {e}"));
        }
    }

    #[test]
    fn rejects_ambiguous_or_unsafe_slugs() {
        for bad in [
            "",
            " Alice",
            "alice ",
            "ALICE",
            "alice/bob",
            "alice\nbob",
            "-alice",
            ".alice",
            "_alice",
            "ali\u{00e9}ce",
            "alice\u{0000}",
        ] {
            assert!(
                TenantId::new(bad).is_err(),
                "accepted bad tenant id {bad:?}"
            );
        }
        let long = "a".repeat(65);
        assert!(TenantId::new(long).is_err());
    }

    #[test]
    fn hex_ids_enforce_exact_lowercase_length() {
        let ok = SessionId::new("0123456789abcdef0123456789abcdef").expect("valid");
        assert_eq!(ok.as_str().len(), 32);
        for bad in [
            "0123456789ABCDEF0123456789ABCDEF",
            "0123456789abcdef",
            "0123456789abcdef0123456789abcdeg",
            " 123456789abcdef0123456789abcdef",
        ] {
            assert!(SessionId::new(bad).is_err(), "accepted hex id {bad:?}");
        }
    }

    #[test]
    fn random_ids_have_expected_shape_and_do_not_repeat() {
        let a = CapabilityId::random().expect("entropy available");
        let b = CapabilityId::random().expect("entropy available");
        assert_eq!(a.as_str().len(), 64);
        assert_ne!(a, b);
        assert!(
            a.as_str()
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
    }

    #[test]
    fn resource_ids_allow_namespace_colon() {
        ResourceId::new("doc:quarterly-report").expect("valid");
        ResourceId::new("workspace/notes") // path traversal-ish; adapters map opaque ids
            .expect_err("slash must be rejected");
        ResourceId::new("DOC:reports").expect_err("uppercase must be rejected");
        ResourceId::new("-doc").expect_err("leading separator must be rejected");
    }

    #[test]
    fn serde_round_trip_and_reject() {
        let id = ResourceId::new("doc:contract-7").expect("valid");
        let json = serde_json::to_string(&id).expect("serialize");
        assert_eq!(json, "\"doc:contract-7\"");
        let back: ResourceId = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, id);
        assert!(serde_json::from_str::<ResourceId>("\"doc:bad space\"").is_err());
        assert!(serde_json::from_str::<ResourceId>("123").is_err());
    }

    #[test]
    fn debug_redacts_authority_ids() {
        let id = CapabilityId::new("a".repeat(64)).expect("valid hex");
        let debug = format!("{id:?}");
        assert!(!debug.contains(&"a".repeat(64)));
        assert!(debug.contains("opaque"));
    }

    #[test]
    fn debug_shows_non_secret_ids() {
        let id = SessionId::new("00112233445566778899aabbccddeeff").expect("valid");
        assert_eq!(format!("{id:?}"), id.as_str());
    }
}
