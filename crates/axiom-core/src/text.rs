//! Bounded, canonical text.
//!
//! Externally supplied free text is accepted only through [`BoundedText`],
//! which enforces a maximum length, normalizes to Unicode NFC, rejects control
//! and bidi-spoofing characters, and therefore defines a single canonical byte
//! sequence for every logical value. Action arguments use it, so no unbounded
//! or visually ambiguous string can enter the authorization kernel.

use std::fmt;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use unicode_normalization::UnicodeNormalization;

use crate::error::ValidationError;

/// Returns true for characters that are forbidden in canonical text.
///
/// Forbidden: NUL, C0 controls other than TAB/LF, DEL, C1 controls, bidi
/// overrides/isolates and marks, and U+2028/U+2029 line separators. These can
/// be used for log injection, display spoofing or parser confusion.
fn is_forbidden(c: char) -> bool {
    match c {
        '\t' | '\n' => false,
        '\u{0000}'..='\u{001f}' | '\u{007f}'..='\u{009f}' => true,
        '\u{061c}'
        | '\u{200e}'
        | '\u{200f}'
        | '\u{202a}'..='\u{202e}'
        | '\u{2066}'..='\u{2069}'
        | '\u{2028}'
        | '\u{2029}' => true,
        _ => false,
    }
}

/// UTF-8 text of at most `MAX` characters, NFC-normalized and free of
/// forbidden control/format characters.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct BoundedText<const MAX: usize>(String);

impl<const MAX: usize> BoundedText<MAX> {
    /// Validate, normalize and construct.
    pub fn new(value: impl Into<String>) -> Result<Self, ValidationError> {
        const KIND: &str = "text";
        let value: String = value.into();
        if value.chars().count() > MAX {
            return Err(ValidationError::TooLong {
                kind: KIND,
                max: MAX,
            });
        }
        if let Some(c) = value.chars().find(|c| is_forbidden(*c)) {
            let _ = c;
            return Err(ValidationError::ControlCharacter { kind: KIND });
        }
        let normalized: String = value.nfc().collect();
        Ok(Self(normalized))
    }

    /// Empty text (never used for fields that require content).
    #[must_use]
    pub fn empty() -> Self {
        Self(String::new())
    }

    /// Borrow the canonical text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Number of Unicode scalar values.
    #[must_use]
    pub fn char_len(&self) -> usize {
        self.0.chars().count()
    }

    /// True if the text is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Consume into the canonical `String`.
    #[must_use]
    pub fn into_string(self) -> String {
        self.0
    }

    /// Reject empty text (used by fields where empty is not meaningful).
    pub fn require_non_empty(self) -> Result<Self, ValidationError> {
        if self.0.is_empty() {
            return Err(ValidationError::Empty { kind: "text" });
        }
        Ok(self)
    }
}

impl<const MAX: usize> fmt::Debug for BoundedText<MAX> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("BoundedText").field(&self.0).finish()
    }
}

impl<const MAX: usize> AsRef<str> for BoundedText<MAX> {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl<const MAX: usize> fmt::Display for BoundedText<MAX> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<const MAX: usize> TryFrom<String> for BoundedText<MAX> {
    type Error = ValidationError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl<const MAX: usize> TryFrom<&str> for BoundedText<MAX> {
    type Error = ValidationError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl<const MAX: usize> Serialize for BoundedText<MAX> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de, const MAX: usize> Deserialize<'de> for BoundedText<MAX> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::new(raw).map_err(D::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Short = BoundedText<8>;

    #[test]
    fn accepts_plain_text() {
        let t = Short::new("hello").expect("valid");
        assert_eq!(t.as_str(), "hello");
        assert_eq!(t.char_len(), 5);
    }

    #[test]
    fn normalizes_to_nfc() {
        // "e" + combining acute accent normalizes to U+00E9.
        let t = BoundedText::<8>::new("e\u{0301}").expect("valid");
        assert_eq!(t.as_str(), "\u{00e9}");
        let again = BoundedText::<8>::new(t.as_str()).expect("valid");
        assert_eq!(again, t);
    }

    #[test]
    fn enforces_character_limit_not_byte_limit() {
        // Four 4-byte scalars = 16 bytes but only 4 characters.
        let t = BoundedText::<8>::new("\u{1F600}\u{1F600}\u{1F600}\u{1F600}").expect("valid");
        assert_eq!(t.char_len(), 4);
        assert!(BoundedText::<8>::new("a".repeat(9)).is_err());
        assert!(BoundedText::<8>::new("\u{1F600}".repeat(9)).is_err());
    }

    #[test]
    fn rejects_controls_and_spoofing_characters() {
        for bad in [
            "a\u{0000}b",
            "a\u{0001}b",
            "a\u{007f}b",
            "a\u{0085}b",
            "a\u{202e}b", // right-to-left override
            "a\u{2066}b", // left-to-right isolate
            "a\u{061c}b", // arabic letter mark
            "a\u{2028}b",
        ] {
            assert!(Short::new(bad).is_err(), "accepted {bad:?}");
        }
        // Tab and newline remain allowed.
        Short::new("a\tb\nc").expect("tab/newline must be allowed");
    }

    #[test]
    fn serde_round_trip() {
        type T = BoundedText<16>;
        let t = T::new("caf\u{00e9}").expect("valid");
        let json = serde_json::to_string(&t).expect("serialize");
        let back: T = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, t);
        assert!(serde_json::from_str::<T>("\"a\\u0000b\"").is_err());
        assert!(serde_json::from_str::<T>("\"12345678901234567\"").is_err());
    }

    #[test]
    fn require_non_empty() {
        assert!(
            Short::new("")
                .expect("empty constructible")
                .require_non_empty()
                .is_err()
        );
        assert!(Short::new("x").expect("valid").require_non_empty().is_ok());
    }
}
