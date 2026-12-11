//! # axiom-broker
//!
//! The execution broker: the sole authority for protected effects. Owns
//! capability/approval/session state, durable storage (SQLite WAL), the
//! serialization lock (linearization points), typed-effect dispatch, receipts
//! and the hash-chained audit log.

#![forbid(unsafe_code)]
