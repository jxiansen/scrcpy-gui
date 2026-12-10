//! `SHA256SUMS.txt` parsing and digest verification.
//!
//! The release workflow publishes `<hash>  <filename>` lines, sometimes with a
//! `*` binary marker, CRLF and extra spaces. Verification is done through the
//! same reader that was written, never by re-opening a path.

use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::error::CoreError;

/// Finds the lowercase SHA-256 for `filename` in a release manifest.
///
/// Ignores malformed hashes and unrelated filenames; the first valid match
/// wins. `*filename` (GNU binary marker) and CRLF are accepted.
pub fn parse_sha256_manifest(manifest: &str, filename: &str) -> Option<String> {
    for line in manifest.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(name) = parts.next() else {
            continue;
        };
        if name.trim_start_matches('*') == filename
            && hash.len() == 64
            && hash.chars().all(|ch| ch.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Normalises an expected digest: 64 hex characters, lowercase.
pub fn normalize_sha256(expected: &str) -> Option<String> {
    let trimmed = expected.trim();
    (trimmed.len() == 64 && trimmed.chars().all(|ch| ch.is_ascii_hexdigit()))
        .then(|| trimmed.to_ascii_lowercase())
}

/// Digests everything readable from `reader`.
pub fn sha256_reader<R: Read>(mut reader: R) -> Result<String, CoreError> {
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| CoreError::io("read archive", error))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Digests an in-memory buffer (used by tests and small manifests).
pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Verifies a reader against an expected digest, returning the actual digest.
pub fn verify_sha256_reader<R: Read>(reader: R, expected: &str) -> Result<String, CoreError> {
    let expected = normalize_sha256(expected).ok_or_else(|| {
        CoreError::InvalidInput("expected SHA-256 must be 64 hexadecimal characters".into())
    })?;
    let actual = sha256_reader(reader)?;
    if actual != expected {
        return Err(CoreError::ChecksumMismatch { expected, actual });
    }
    Ok(actual)
}

/// Opens and verifies a downloaded file.
pub fn verify_sha256_file(path: &Path, expected: &str) -> Result<String, CoreError> {
    let file = std::fs::File::open(path).map_err(|error| CoreError::io("open download", error))?;
    verify_sha256_reader(file, expected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    // sha256("abc")
    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    // sha256("")
    const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    #[test]
    fn parses_manifest_variants() {
        let manifest = "\
deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef  scrcpy-win64-v5.0.1.zip\r\n\
0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF *scrcpy-winarm64-v5.0.1.zip\n\
not-a-hash  ignored.zip\n\
deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef\t scrcpy-linux.tar.gz\n";
        assert_eq!(
            parse_sha256_manifest(manifest, "scrcpy-win64-v5.0.1.zip").as_deref(),
            Some("deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef")
        );
        assert_eq!(
            parse_sha256_manifest(manifest, "scrcpy-winarm64-v5.0.1.zip").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(
            parse_sha256_manifest(manifest, "scrcpy-linux.tar.gz").as_deref(),
            Some("deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef")
        );
        assert_eq!(parse_sha256_manifest(manifest, "missing.zip"), None);
        assert_eq!(parse_sha256_manifest(manifest, "ignored.zip"), None);
    }

    #[test]
    fn manifest_rejects_short_or_non_hex_hashes() {
        let manifest = "\
abc  file.zip\n\
zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz  file.zip\n";
        assert_eq!(parse_sha256_manifest(manifest, "file.zip"), None);
    }

    #[test]
    fn empty_manifest_returns_none() {
        assert_eq!(parse_sha256_manifest("", "file.zip"), None);
        assert_eq!(
            parse_sha256_manifest("List of checksums\n", "file.zip"),
            None
        );
    }

    #[test]
    fn normalizes_expected_digest() {
        assert_eq!(normalize_sha256(ABC_SHA256).as_deref(), Some(ABC_SHA256));
        assert_eq!(
            normalize_sha256(&format!(" {} ", ABC_SHA256.to_uppercase())).as_deref(),
            Some(ABC_SHA256)
        );
        assert_eq!(normalize_sha256("abc"), None);
        assert_eq!(normalize_sha256(&"g".repeat(64)), None);
    }

    #[test]
    fn digests_known_values() {
        assert_eq!(sha256_bytes(b"abc"), ABC_SHA256);
        assert_eq!(sha256_bytes(b""), EMPTY_SHA256);
        assert_eq!(sha256_reader(Cursor::new(b"abc")).unwrap(), ABC_SHA256);
    }

    #[test]
    fn verify_accepts_matching_digest_case_insensitively() {
        let digest =
            verify_sha256_reader(Cursor::new(b"abc"), &ABC_SHA256.to_ascii_uppercase()).unwrap();
        assert_eq!(digest, ABC_SHA256);
    }

    #[test]
    fn verify_reports_checksum_mismatch_as_retryable() {
        let error = verify_sha256_reader(Cursor::new(b"abd"), ABC_SHA256).unwrap_err();
        assert!(error.retryable());
        match &error {
            CoreError::ChecksumMismatch { expected, actual } => {
                assert_eq!(expected, ABC_SHA256);
                assert_ne!(actual, ABC_SHA256);
            }
            other => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn verify_rejects_malformed_expected_digest() {
        let error = verify_sha256_reader(Cursor::new(b"abc"), "not-a-digest").unwrap_err();
        assert!(matches!(error, CoreError::InvalidInput(_)));
        assert!(!error.retryable());
    }

    #[test]
    fn verifies_a_file_from_disk() {
        let dir =
            std::env::temp_dir().join(format!("scrcpy-desk-core-checksum-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("abc.bin");
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(verify_sha256_file(&path, ABC_SHA256).unwrap(), ABC_SHA256);
        assert!(verify_sha256_file(&path, EMPTY_SHA256).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
