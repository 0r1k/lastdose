//! With the `release-key` feature, compiles the master key into the binary.
//!
//! The key is XOR-masked so it does not sit in the binary as one plain run of
//! bytes. This is obfuscation only; see the README. The generated file stays in
//! the gitignored target directory.

use std::hash::{BuildHasher, RandomState};
use std::path::Path;
use std::{env, fs};

const KEY_FILE: &str = "../../.final_message.key";

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=../../assets/final_message.enc");
    if env::var_os("CARGO_FEATURE_RELEASE_KEY").is_none() {
        return;
    }
    println!("cargo::rerun-if-changed={KEY_FILE}");
    let text = fs::read_to_string(KEY_FILE)
        .unwrap_or_else(|e| panic!("{KEY_FILE}: {e}. Restore it from your backup."));
    let text = text.trim();
    assert!(
        text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()),
        "{KEY_FILE}: want 32 hex-encoded bytes"
    );
    let key: Vec<u8> = (0..32)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    let mask: Vec<u8> = (0..32)
        .map(|i| RandomState::new().hash_one(i) as u8)
        .collect();
    let masked: Vec<u8> = key.iter().zip(&mask).map(|(k, m)| k ^ m).collect();
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("key.rs");
    let src = format!("static MASKED: [u8; 32] = {masked:?};\nstatic MASK: [u8; 32] = {mask:?};\n");
    fs::write(out, src).unwrap();
}
