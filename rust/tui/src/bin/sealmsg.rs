//! Encrypts the final message (`make seal`). Files, relative to the repository:
//!
//! - `.final_message.key`: master key, hex (local only, gitignored)
//! - `assets/final_message.txt`: your plaintext message (local only, gitignored)
//! - `assets/final_message.enc`: sealed message (committed)

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::process::ExitCode;

use lastdose::secret::{self, Key};

fn main() -> ExitCode {
    match run(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("sealmsg: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(root: &Path) -> Result<(), String> {
    let plain_file = root.join("assets/final_message.txt");
    let plain = fs::read_to_string(&plain_file).map_err(|e| format!("{}: {e}", plain_file.display()))?;
    let plain = plain.trim();
    if plain.is_empty() {
        return Err(format!("{} is empty", plain_file.display()));
    }
    let key = load_key(&root.join(".final_message.key"))?;
    let sealed = secret::seal(&key, plain.as_bytes());
    fs::write(root.join("assets/final_message.enc"), &sealed).map_err(|e| e.to_string())?;
    println!("sealed the message ({} bytes)", sealed.len());
    Ok(())
}

/// Reads the master key, creating it only when it does not exist.
fn load_key(path: &Path) -> Result<Key, String> {
    match fs::read_to_string(path) {
        Ok(text) => hex::decode(text.trim())
            .ok()
            .and_then(|k| k.try_into().ok())
            .ok_or(format!("{}: want {} hex-encoded bytes", path.display(), secret::KEY_SIZE)),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            let key = secret::new_key();
            let mut opts = OpenOptions::new();
            opts.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
            opts.open(path)
                .and_then(|mut f| writeln!(f, "{}", hex::encode(key)))
                .map_err(|e| e.to_string())?;
            println!("created {}: back it up, every release must use the same key", path.display());
            Ok(key)
        }
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}
