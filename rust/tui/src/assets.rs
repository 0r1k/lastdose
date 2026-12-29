//! The sealed final message and, in release builds, the key that opens it.
//!
//! The plaintext never enters the repository: only `final_message.enc` is
//! committed. The key is compiled in by build.rs, only with the `release-key`
//! feature. Builds from public sources have no key, so they cannot open the
//! message or sign state.

use crate::secret::{self, Key};

static SEALED: &[u8] = include_bytes!("../../../assets/final_message.enc");

#[cfg(feature = "release-key")]
include!(concat!(env!("OUT_DIR"), "/key.rs"));

/// The release master key, or `None` in builds without it.
#[cfg(feature = "release-key")]
pub fn key() -> Option<Key> {
    // black_box keeps the compiler from folding the XOR into a plain key.
    let (masked, mask) = std::hint::black_box((&MASKED, &MASK));
    Some(std::array::from_fn(|i| masked[i] ^ mask[i]))
}

/// The release master key, or `None` in builds without it.
#[cfg(not(feature = "release-key"))]
pub fn key() -> Option<Key> {
    None
}

/// Decrypts the congratulation shown after the last badge.
pub fn final_message() -> Result<String, String> {
    let key = key().ok_or("this build has no key for the sealed message")?;
    let text = secret::open(&key, SEALED)?;
    Ok(String::from_utf8_lossy(&text).trim().to_string())
}

#[cfg(test)]
mod tests {
    /// With `--features release-key`, checks that the local key opens the
    /// message. The text itself must never be printed.
    #[test]
    fn final_message() {
        let msg = super::final_message();
        if super::key().is_none() {
            assert!(msg.unwrap_err().contains("no key"));
        } else {
            assert!(msg.is_ok_and(|m| !m.is_empty()), "release key does not open the message");
        }
    }
}
