//! Cryptographic hash, MAC tag and nonce types.
//!
//! Only established cryptographic primitives (SHA-256 from the RustCrypto
//! `sha2` crate, HMAC-SHA256 in `axiom-policy`) are used; no cryptography is
//! implemented here. Domain separation strings distinguish every hash purpose
//! so the same inputs cannot be repurposed across protocols.

use std::fmt;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest as _, Sha256};

use crate::error::ValidationError;
use crate::ids::fill_random;

macro_rules! define_32_byte_value {
    ($name:ident, $kind:literal) => {
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name([u8; 32]);

        impl $name {
            /// All-zero value (only meaningful for a genesis chain link).
            pub const ZERO: Self = Self([0u8; 32]);

            /// Construct from raw bytes.
            #[must_use]
            pub fn from_bytes(bytes: [u8; 32]) -> Self {
                Self(bytes)
            }

            /// Decode from 64 lowercase hex characters.
            pub fn from_hex(value: &str) -> Result<Self, ValidationError> {
                if value.len() != 64
                    || !value
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                {
                    return Err(ValidationError::InvalidHex { kind: $kind });
                }
                let mut out = [0u8; 32];
                for (i, byte) in out.iter_mut().enumerate() {
                    let hi = hex_value(value.as_bytes()[i * 2]);
                    let lo = hex_value(value.as_bytes()[i * 2 + 1]);
                    *byte = (hi << 4) | lo;
                }
                Ok(Self(out))
            }

            /// Raw bytes.
            #[must_use]
            pub fn as_bytes(&self) -> &[u8; 32] {
                &self.0
            }

            /// Lowercase hex encoding.
            #[must_use]
            pub fn to_hex(self) -> String {
                hex::encode(self.0)
            }

            /// Fresh value from OS cryptographic randomness.
            pub fn random() -> Result<Self, ValidationError> {
                let mut bytes = [0u8; 32];
                fill_random(&mut bytes)?;
                Ok(Self(bytes))
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.to_hex())
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.to_hex())
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.to_hex())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let raw = String::deserialize(deserializer)?;
                Self::from_hex(&raw).map_err(D::Error::custom)
            }
        }
    };
}

fn hex_value(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => 10 + (byte - b'a'),
        _ => unreachable!("validated lowercase hex"),
    }
}

define_32_byte_value!(Digest, "digest");

impl Digest {
    /// Plain SHA-256 over the provided data (callers must domain-separate).
    #[must_use]
    pub fn sha256(data: &[u8]) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(data);
        let out: [u8; 32] = hasher.finalize().into();
        Self(out)
    }

    /// Domain-separated SHA-256 over an ordered sequence of parts.
    ///
    /// Encoding: `SHA256(domain || 0x00 || len(part_0) || part_0 || len(part_1) ||
    /// part_1 …)` with big-endian `u64` lengths. The explicit domain, the NUL
    /// separator and per-part lengths make cross-protocol collisions and
    /// part-boundary ambiguity structurally impossible to construct.
    #[must_use]
    pub fn sha256_parts(domain: &[u8], parts: &[&[u8]]) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(domain);
        hasher.update([0u8]);
        for part in parts {
            let len = u64::try_from(part.len()).expect("part length fits in u64");
            hasher.update(len.to_be_bytes());
            hasher.update(part);
        }
        let out: [u8; 32] = hasher.finalize().into();
        Self(out)
    }
}

define_32_byte_value!(MacTag, "mac");

impl MacTag {
    /// Construct from already-computed HMAC bytes (HMAC lives in `axiom-policy`).
    #[must_use]
    pub fn from_mac_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
}

define_32_byte_value!(Nonce, "nonce");

impl Nonce {
    /// Random 256-bit nonce from OS cryptographic randomness.
    pub fn fresh() -> Result<Self, ValidationError> {
        Self::random()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_separation_changes_digest() {
        let a = Digest::sha256_parts(b"axiom-test-v1", &[b"one", b"two"]);
        let b = Digest::sha256_parts(b"axiom-test-v2", &[b"one", b"two"]);
        let c = Digest::sha256_parts(b"axiom-test-v1", &[b"onetwo"]);
        assert_ne!(a, b);
        assert_ne!(a, c);
        // Determinism.
        assert_eq!(a, Digest::sha256_parts(b"axiom-test-v1", &[b"one", b"two"]));
    }

    #[test]
    fn parts_concatenation_is_domain_separated() {
        // A NUL separator between the domain and data plus fixed part order
        // means moving bytes between parts changes the digest.
        let a = Digest::sha256_parts(b"d", &[b"ab", b"c"]);
        let b = Digest::sha256_parts(b"d", &[b"a", b"bc"]);
        assert_ne!(a, b);
    }

    #[test]
    fn hex_round_trip_and_validation() {
        let d = Digest::sha256(b"hello");
        let hex = d.to_hex();
        assert_eq!(hex.len(), 64);
        assert_eq!(Digest::from_hex(&hex).expect("valid"), d);
        assert!(Digest::from_hex("zz").is_err());
        assert!(Digest::from_hex(&hex.to_uppercase()).is_err());
        assert!(Digest::from_hex(&hex[..62]).is_err());
    }

    #[test]
    fn nonces_are_unique() {
        let a = Nonce::fresh().expect("entropy");
        let b = Nonce::fresh().expect("entropy");
        assert_ne!(a, b);
    }

    #[test]
    fn serde_round_trip() {
        let m = MacTag::from_mac_bytes([7u8; 32]);
        let json = serde_json::to_string(&m).expect("serialize");
        let back: MacTag = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, m);
        assert!(serde_json::from_str::<MacTag>("\"tooshort\"").is_err());
    }
}
