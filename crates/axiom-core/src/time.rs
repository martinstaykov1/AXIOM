//! Trusted clock abstraction.
//!
//! The authorization kernel never reads the clock; callers pass a
//! [`Timestamp`] captured from the trusted system clock. Timestamps are
//! whole-second UTC RFC 3339 values (`YYYY-MM-DDTHH:MM:SSZ` /
//! `+00:00`), which avoids ambiguity from local time zones, DST and
//! sub-second comparisons.

use std::fmt;
use std::str::FromStr;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};

use crate::error::ValidationError;

/// A whole-second UTC instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Timestamp(i64);

impl Timestamp {
    /// The Unix epoch (`1970-01-01T00:00:00Z`).
    pub const EPOCH: Self = Self(0);

    /// Construct from Unix seconds. Negative instants are rejected to keep
    /// expiry arithmetic simple and unambiguous.
    pub fn from_unix_seconds(seconds: i64) -> Result<Self, ValidationError> {
        if seconds < 0 {
            return Err(ValidationError::InvalidTimestamp {
                reason: "timestamp precedes the Unix epoch",
            });
        }
        Ok(Self(seconds))
    }

    /// Current UTC time from the trusted system clock.
    ///
    /// Only trusted callers (broker, gateway, CLI) call this; the pure
    /// authorization function receives the resulting value explicitly.
    #[must_use]
    pub fn now_utc() -> Self {
        Self(OffsetDateTime::now_utc().unix_timestamp())
    }

    /// Unix seconds.
    #[must_use]
    pub fn unix_seconds(self) -> i64 {
        self.0
    }

    /// Add `seconds`, saturating at the representable maximum.
    #[must_use]
    pub fn checked_add_secs(self, seconds: i64) -> Option<Self> {
        self.0.checked_add(seconds).filter(|v| *v >= 0).map(Self)
    }

    /// True if `self` is strictly before `other`.
    #[must_use]
    pub fn is_before(self, other: Self) -> bool {
        self.0 < other.0
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Ok(odt) = OffsetDateTime::from_unix_timestamp(self.0) else {
            return write!(f, "<invalid-timestamp:{}>", self.0);
        };
        let Ok(text) = odt.to_offset(UtcOffset::UTC).format(&Rfc3339) else {
            return write!(f, "<invalid-timestamp:{}>", self.0);
        };
        f.write_str(&text)
    }
}

impl FromStr for Timestamp {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let odt =
            OffsetDateTime::parse(s, &Rfc3339).map_err(|_| ValidationError::InvalidTimestamp {
                reason: "not RFC 3339",
            })?;
        if odt.nanosecond() != 0 {
            return Err(ValidationError::InvalidTimestamp {
                reason: "sub-second precision is not permitted",
            });
        }
        Self::from_unix_seconds(odt.unix_timestamp())
    }
}

impl TryFrom<String> for Timestamp {
    type Error = ValidationError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl TryFrom<&str> for Timestamp {
    type Error = ValidationError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl Serialize for Timestamp {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Timestamp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        raw.parse().map_err(D::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_rfc3339() {
        let t: Timestamp = "2026-12-11T00:00:00Z".parse().expect("valid timestamp");
        assert_eq!(t.unix_seconds(), 1_796_947_200);
        let text = t.to_string();
        let parsed: Timestamp = text.parse().expect("display must re-parse");
        assert_eq!(parsed, t);
    }

    #[test]
    fn accepts_utc_offset_form() {
        let t: Timestamp = "2026-12-11T03:00:00+03:00".parse().expect("offset form");
        let reparsed: Timestamp = t.to_string().parse().expect("display re-parses");
        assert_eq!(reparsed, t);
        assert_eq!(t.unix_seconds(), 1_796_947_200);
    }

    #[test]
    fn rejects_sub_second_precision() {
        assert!("2026-12-11T00:00:00.500Z".parse::<Timestamp>().is_err());
    }

    #[test]
    fn rejects_pre_epoch() {
        assert!("1969-12-31T23:59:59Z".parse::<Timestamp>().is_err());
    }

    #[test]
    fn rejects_garbage() {
        for bad in ["", "2026-12-11", "2026-12-11T00:00:00", "not-a-time"] {
            assert!(bad.parse::<Timestamp>().is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn expiry_helpers() {
        let t = Timestamp::from_unix_seconds(100).expect("valid");
        assert_eq!(
            t.checked_add_secs(50).map(Timestamp::unix_seconds),
            Some(150)
        );
        assert!(t.is_before(Timestamp::from_unix_seconds(101).expect("valid")));
        assert!(!t.is_before(t));
    }
}
