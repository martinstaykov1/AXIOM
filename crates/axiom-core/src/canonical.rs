//! Deterministic canonical byte encoding.
//!
//! Canonical encoding is the basis of action digests, approval bindings and
//! audit-event hashes. It is a hand-written binary format, not JSON: there are
//! no floats, no map iteration order, no whitespace or key-order ambiguity and
//! no Unicode normalization ambiguity (all text is already NFC from
//! [`crate::text::BoundedText`]).
//!
//! Layout: `domain || 0x00` followed by fields in declaration order. Strings
//! are encoded as `u32_be(length_in_bytes) || utf8_bytes`. Integers are fixed
//! width big endian. The format is injective over the typed values that use it.

use crate::digest::Digest;

/// Writer for the canonical binary format.
#[derive(Debug)]
pub struct CanonicalWriter {
    buf: Vec<u8>,
}

impl CanonicalWriter {
    /// Start a domain-separated encoding.
    #[must_use]
    pub fn new(domain: &[u8]) -> Self {
        let mut buf = Vec::with_capacity(128);
        buf.extend_from_slice(domain);
        buf.push(0);
        Self { buf }
    }

    /// Append a single tag byte.
    pub fn put_u8(&mut self, value: u8) {
        self.buf.push(value);
    }

    /// Append a big-endian `u32`.
    pub fn put_u32(&mut self, value: u32) {
        self.buf.extend_from_slice(&value.to_be_bytes());
    }

    /// Append a big-endian `u64`.
    pub fn put_u64(&mut self, value: u64) {
        self.buf.extend_from_slice(&value.to_be_bytes());
    }

    /// Append a big-endian `i64`.
    pub fn put_i64(&mut self, value: i64) {
        self.buf.extend_from_slice(&value.to_be_bytes());
    }

    /// Append a boolean as one byte (`0` or `1`).
    pub fn put_bool(&mut self, value: bool) {
        self.buf.push(u8::from(value));
    }

    /// Append a length-prefixed string.
    ///
    /// # Panics
    ///
    /// Panics if the string length does not fit in `u32`; all AXIOM strings are
    /// bounded well below this limit, and reaching it indicates a programming
    /// error rather than untrusted input.
    pub fn put_str(&mut self, value: &str) {
        let bytes = value.as_bytes();
        let len = u32::try_from(bytes.len()).expect("bounded string fits in u32");
        self.put_u32(len);
        self.buf.extend_from_slice(bytes);
    }

    /// Append a length-prefixed byte string.
    pub fn put_bytes(&mut self, value: &[u8]) {
        let len = u32::try_from(value.len()).expect("bounded byte string fits in u32");
        self.put_u32(len);
        self.buf.extend_from_slice(value);
    }

    /// Append an optional value using a presence byte; returns `false` when
    /// absent so the caller can skip encoding the payload.
    pub fn begin_option(&mut self, present: bool) -> bool {
        self.put_u8(u8::from(present));
        present
    }

    /// Finish encoding and return the bytes.
    #[must_use]
    pub fn finish(self) -> Vec<u8> {
        self.buf
    }

    /// Finish encoding and hash the result with SHA-256.
    #[must_use]
    pub fn finish_digest(self) -> Digest {
        Digest::sha256(&self.buf)
    }

    /// Current number of bytes written (for tests/diagnostics).
    #[must_use]
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    /// True if nothing has been written (never true after `new`).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoding_is_stable_and_domain_separated() {
        let mut a = CanonicalWriter::new(b"axiom-test-v1");
        a.put_u64(7);
        a.put_str("hello");
        let mut b = CanonicalWriter::new(b"axiom-test-v1");
        b.put_u64(7);
        b.put_str("hello");
        assert_eq!(a.finish(), b.finish());

        let mut c = CanonicalWriter::new(b"axiom-test-v2");
        c.put_u64(7);
        c.put_str("hello");
        assert_ne!(
            CanonicalWriter::new(b"axiom-test-v1")
                .finish_digest()
                .as_bytes(),
            CanonicalWriter::new(b"axiom-test-v2")
                .finish_digest()
                .as_bytes()
        );
    }

    #[test]
    fn length_prefix_prevents_concatenation_ambiguity() {
        let mut a = CanonicalWriter::new(b"d");
        a.put_str("ab");
        a.put_str("c");
        let mut b = CanonicalWriter::new(b"d");
        b.put_str("a");
        b.put_str("bc");
        assert_ne!(a.finish(), b.finish());
    }

    #[test]
    fn integers_have_fixed_width() {
        let mut a = CanonicalWriter::new(b"d");
        a.put_u64(1);
        let mut b = CanonicalWriter::new(b"d");
        b.put_u64(256);
        let a_bytes = a.finish();
        let b_bytes = b.finish();
        assert_eq!(a_bytes.len(), b_bytes.len());
        assert_ne!(a_bytes, b_bytes);
    }
}
