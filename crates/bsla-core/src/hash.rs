//! Hashing normalized tokens.
use sha2::{Digest, Sha256};

/// Hash UTF-8 parts with SHA-256 using one LF between parts and no trailing LF.
pub fn sha256_hex(parts: &[&str]) -> String {
    let mut digest = Sha256::new();
    for (index, part) in parts.iter().enumerate() {
        if index != 0 {
            digest.update(b"\n");
        }
        digest.update(part.as_bytes());
    }
    hex::encode(digest.finalize())
}
