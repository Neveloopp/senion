//! Verification of signed release checksums.
//!
//! Releases publish `SHA256SUMS` together with a detached Ed25519 signature
//! (`SHA256SUMS.ed25519`, raw 64 bytes). The public key is embedded in the
//! binary, so `sen upgrade` can reject a tampered release before executing
//! its installer. `install.sh` verifies the same signature with `openssl`.

use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};

/// Ed25519 public key of the release signing key. Rotating it requires a
/// release that ships the new key; keep `keys/release-ed25519.pem` in sync.
pub const RELEASE_PUBLIC_KEY: &str = "ChupuledHuUx5NWShKD8kGV42yBAJlMePlL0j3PwojY=";

/// Verify a raw Ed25519 signature over `checksums`.
pub fn verify_signature(checksums: &[u8], signature: &[u8]) -> Result<(), String> {
    let key_bytes = STANDARD
        .decode(RELEASE_PUBLIC_KEY)
        .map_err(|error| format!("embedded release key is invalid: {error}"))?;
    let key_bytes: [u8; 32] = key_bytes
        .try_into()
        .map_err(|_| "embedded release key has the wrong length".to_string())?;
    let key = VerifyingKey::from_bytes(&key_bytes)
        .map_err(|error| format!("embedded release key is invalid: {error}"))?;
    let signature: [u8; 64] = signature
        .try_into()
        .map_err(|_| "release signature must be 64 bytes".to_string())?;
    key.verify_strict(checksums, &Signature::from_bytes(&signature))
        .map_err(|_| "release signature is not valid for these checksums".to_string())
}

/// SHA-256 of a file, as lowercase hexadecimal.
pub fn sha256_file(path: &std::path::Path) -> Result<String, String> {
    let bytes = std::fs::read(path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    Ok(hex(&Sha256::digest(&bytes)))
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Extract the hash listed for `name` in a `sha256sum`-style file.
pub fn expected_hash(checksums: &str, name: &str) -> Option<String> {
    for line in checksums.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let file = parts.next()?.trim_start_matches('*');
        if file == name {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Verify that `file` matches the hash `name` has in `checksums`.
pub fn verify_file(checksums: &str, name: &str, file: &std::path::Path) -> Result<(), String> {
    let expected = expected_hash(checksums, name)
        .ok_or_else(|| format!("SHA256SUMS has no entry for {name}"))?;
    let actual = sha256_file(file)?;
    if actual != expected {
        return Err(format!("SHA-256 mismatch for {name}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_checksum_lines() {
        let sums = "abc123  install.sh\ndef456 *senion-linux-x86_64.tar.gz\n";
        assert_eq!(expected_hash(sums, "install.sh").as_deref(), Some("abc123"));
        assert_eq!(
            expected_hash(sums, "senion-linux-x86_64.tar.gz").as_deref(),
            Some("def456")
        );
        assert_eq!(expected_hash(sums, "missing"), None);
    }

    #[test]
    fn rejects_a_bad_signature() {
        let error = verify_signature(b"hello", &[0u8; 64]).unwrap_err();
        assert!(error.contains("not valid") || error.contains("must be 64"));
        assert!(verify_signature(b"hello", &[0u8; 10]).is_err());
    }

    #[test]
    fn verifies_a_real_signature() {
        let signature = STANDARD
            .decode("hlf3W3lX2VWchfQfmYd9UjwBVJ9JVqYnH2/HrcfpbdkbQOXdIc0k2rBCch4pw2lVw/51BEgVJWyp08t+IN5aDA==")
            .unwrap();
        verify_signature(b"hello", &signature).unwrap();
        assert!(verify_signature(b"hello!", &signature).is_err());
    }
}
