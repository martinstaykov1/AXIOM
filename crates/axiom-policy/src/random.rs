//! OS-backed randomness helpers for the policy layer.
//!
//! All authority material (capability ids, approval ids, administrative keys)
//! comes from the operating system CSPRNG via `getrandom`. No user-space RNG or
//! custom cryptography is used.

use crate::error::PolicyError;

/// Fill a buffer from the OS CSPRNG.
pub fn fill(buf: &mut [u8]) -> Result<(), PolicyError> {
    getrandom::fill(buf).map_err(|_| PolicyError::Entropy)
}

/// Generate a fresh 256-bit administrative/API secret.
pub fn secret_key() -> Result<[u8; 32], PolicyError> {
    let mut key = [0u8; 32];
    fill(&mut key)?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_random() {
        let a = secret_key().expect("entropy");
        let b = secret_key().expect("entropy");
        assert_ne!(a, b);
        assert_ne!(a, [0u8; 32]);
    }
}
