//! Download safety helpers: pinned release resolution, manifest parsing,
//! SHA-256 verification and whitelisted, path-safe archive extraction.
//!
//! - [`download`] turns a pinned GitHub Release asset into an installed tools
//!   directory, verifying it against `SHA256SUMS.txt` on the way.
//! - [`checksum`] parses the manifest and hashes streams.
//! - [`archive`] extracts Windows zips; [`tarball`] extracts Unix tar.gz.

pub mod archive;
pub mod checksum;
pub mod download;
pub mod tarball;

pub use archive::{
    ExtractPolicy, ExtractionReport, extract_zip_file, extract_zip_safe, missing_scrcpy_files,
    required_scrcpy_files, verify_scrcpy_layout,
};
pub use checksum::{
    normalize_sha256, parse_sha256_manifest, sha256_bytes, sha256_reader, verify_sha256_file,
    verify_sha256_reader,
};
pub use download::{
    ArchiveFormat, GitHubReleaseSource, HostPlatform, InstalledRelease, PINNED_SCRCPY_VERSION,
    ReleaseAsset, ReleaseSource, download_verified, fetch_sha256_manifest, install_pinned,
    install_release,
};
pub use tarball::{extract_tar_gz_file, extract_tar_gz_safe};
