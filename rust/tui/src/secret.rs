//! Seals the final message and signs tracker state with one master key.
//! Separate subkeys are derived for each purpose, so a value made for one
//! purpose is useless for the other.

use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hmac::{Hmac, Mac};
use sha2::Sha256;

/// Master key length in bytes.
pub const KEY_SIZE: usize = 32;
const NONCE_SIZE: usize = 12;

const LABEL_MESSAGE: &str = "lastdose/final-message/v1";
const LABEL_STATE: &str = "lastdose/state-signature/v1";

pub type Key = [u8; KEY_SIZE];

fn mac(key: &[u8], data: &str) -> Hmac<Sha256> {
    let mut m = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC takes any key length");
    m.update(data.as_bytes());
    m
}

fn derive(master: &Key, label: &str) -> [u8; 32] {
    mac(master, label).finalize().into_bytes().into()
}

fn aead(master: &Key) -> Aes256Gcm {
    Aes256Gcm::new(&derive(master, LABEL_MESSAGE).into())
}

/// A fresh random master key.
pub fn new_key() -> Key {
    Aes256Gcm::generate_key(OsRng).into()
}

/// Encrypts with AES-256-GCM; the nonce is prepended.
pub fn seal(master: &Key, plaintext: &[u8]) -> Vec<u8> {
    let nonce = Aes256Gcm::generate_nonce(OsRng);
    let payload = Payload { msg: plaintext, aad: LABEL_MESSAGE.as_bytes() };
    let sealed = aead(master).encrypt(&nonce, payload).expect("message is far below the size limit");
    [nonce.as_slice(), &sealed].concat()
}

/// Decrypts what [`seal`] produced.
pub fn open(master: &Key, sealed: &[u8]) -> Result<Vec<u8>, String> {
    let (nonce, msg) = sealed.split_at_checked(NONCE_SIZE).ok_or("sealed data too short")?;
    aead(master)
        .decrypt(Nonce::from_slice(nonce), Payload { msg, aad: LABEL_MESSAGE.as_bytes() })
        .map_err(|_| "message authentication failed".to_string())
}

/// Hex HMAC of `data`.
pub fn sign(master: &Key, data: &str) -> String {
    hex::encode(mac(&derive(master, LABEL_STATE), data).finalize().into_bytes())
}

/// Checks a signature made by [`sign`] in constant time.
pub fn verify(master: &Key, data: &str, sig: &str) -> bool {
    hex::decode(sig).is_ok_and(|s| mac(&derive(master, LABEL_STATE), data).verify_slice(&s).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_open() {
        let k = new_key();
        let mut sealed = seal(&k, b"hello");
        assert_eq!(open(&k, &sealed).unwrap(), b"hello");
        assert!(open(&new_key(), &sealed).is_err(), "wrong key must fail");
        *sealed.last_mut().unwrap() ^= 1;
        assert!(open(&k, &sealed).is_err(), "tampered ciphertext must fail");
        assert!(open(&k, b"short").is_err());
    }

    #[test]
    fn sign_verify() {
        let k = new_key();
        let sig = sign(&k, "smoking|123");
        assert!(verify(&k, "smoking|123", &sig));
        for (data, sig) in [("smoking|122", sig.as_str()), ("smoking|123", ""), ("smoking|123", "zz")] {
            assert!(!verify(&k, data, sig));
        }
    }
}
