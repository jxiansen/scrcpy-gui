//! Pinned scrcpy release download and installation (scheme §2.3).
//!
//! The app does not ship scrcpy or adb in its installer. On first run it
//! downloads the pinned release asset from the official GitHub Release,
//! verifies it against `SHA256SUMS.txt`, extracts it with the whitelisted
//! extractor and moves the result into `<root>/<version>/<platform>/`.
//!
//! Everything network-facing goes through [`ReleaseSource`], so the whole
//! orchestration is tested with in-memory bytes and never opens a socket in
//! `cargo test`. The real implementation ([`GitHubReleaseSource`]) streams the
//! body to disk with ureq/rustls and hashes it while writing.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::error::CoreError;
use crate::tools::archive::{ExtractPolicy, ExtractionReport, extract_zip_file};
use crate::tools::checksum::{normalize_sha256, parse_sha256_manifest};
use crate::tools::tarball::extract_tar_gz_file;

/// The scrcpy release this build was tested against.
pub const PINNED_SCRCPY_VERSION: &str = "5.0.1";

const RELEASE_BASE_URL: &str = "https://github.com/Genymobile/scrcpy/releases/download";
/// Hard stop for an asset download. The largest 5.0.1 asset is under 20 MB.
pub const MAX_ASSET_BYTES: u64 = 128 * 1024 * 1024;
/// `SHA256SUMS.txt` is under 1 KB; anything larger is not the manifest.
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;

/// How a release asset is packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArchiveFormat {
    /// Windows releases.
    Zip,
    /// macOS and Linux releases.
    TarGz,
}

impl ArchiveFormat {
    /// The asset extension, including the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Zip => ".zip",
            Self::TarGz => ".tar.gz",
        }
    }
}

/// The host platform whose official asset this build can install.
///
/// The names follow scrcpy 5.0.1 exactly: `win64`, `win32`, `winarm64`,
/// `macos-aarch64`, `macos-x86_64`, `linux-x86_64`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostPlatform {
    WindowsX64,
    WindowsArm64,
    WindowsX86,
    MacosAarch64,
    MacosX86_64,
    LinuxX86_64,
}

impl HostPlatform {
    /// The platform this binary runs on, or `None` where scrcpy publishes no
    /// official asset (for example Linux arm64).
    pub fn current() -> Option<Self> {
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            Some(Self::WindowsX64)
        } else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
            Some(Self::WindowsArm64)
        } else if cfg!(all(target_os = "windows", target_arch = "x86")) {
            Some(Self::WindowsX86)
        } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            Some(Self::MacosAarch64)
        } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
            Some(Self::MacosX86_64)
        } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            Some(Self::LinuxX86_64)
        } else {
            None
        }
    }

    /// The asset token and install directory name (`win64`, `linux-x86_64`).
    pub fn slug(self) -> &'static str {
        match self {
            Self::WindowsX64 => "win64",
            Self::WindowsArm64 => "winarm64",
            Self::WindowsX86 => "win32",
            Self::MacosAarch64 => "macos-aarch64",
            Self::MacosX86_64 => "macos-x86_64",
            Self::LinuxX86_64 => "linux-x86_64",
        }
    }

    /// Zip on Windows, tar.gz elsewhere.
    pub fn archive_format(self) -> ArchiveFormat {
        match self {
            Self::WindowsX64 | Self::WindowsArm64 | Self::WindowsX86 => ArchiveFormat::Zip,
            Self::MacosAarch64 | Self::MacosX86_64 | Self::LinuxX86_64 => ArchiveFormat::TarGz,
        }
    }

    /// The executables an extracted release must contain.
    pub fn required_files(self) -> &'static [&'static str] {
        match self {
            Self::WindowsX64 | Self::WindowsArm64 | Self::WindowsX86 => {
                &["scrcpy.exe", "adb.exe", "scrcpy-server"]
            }
            Self::MacosAarch64 | Self::MacosX86_64 | Self::LinuxX86_64 => {
                &["scrcpy", "adb", "scrcpy-server"]
            }
        }
    }

    /// The extraction whitelist for this platform's archive.
    pub fn extract_policy(self) -> ExtractPolicy {
        match self {
            Self::WindowsX64 | Self::WindowsArm64 | Self::WindowsX86 => ExtractPolicy::default(),
            Self::LinuxX86_64 => ExtractPolicy::scrcpy_linux_release(),
            Self::MacosAarch64 | Self::MacosX86_64 => ExtractPolicy::scrcpy_macos_release(),
        }
    }

    /// The directory the release is installed to, under `root`.
    pub fn install_directory(self, root: &Path, version: &str) -> PathBuf {
        root.join(version).join(self.slug())
    }
}

/// One pinned release asset and where it comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    version: String,
    platform: HostPlatform,
    filename: String,
    format: ArchiveFormat,
}

impl ReleaseAsset {
    /// Builds the asset name for a release version (`5.0.1`, `5.0`).
    ///
    /// The version is restricted to dotted digits because it becomes both a
    /// URL segment and an install directory name.
    pub fn new(version: &str, platform: HostPlatform) -> Result<Self, CoreError> {
        let version = validate_version(version)?;
        let format = platform.archive_format();
        let filename = format!(
            "scrcpy-{}-v{version}{}",
            platform.slug(),
            format.extension()
        );
        Ok(Self {
            version: version.to_string(),
            platform,
            filename,
            format,
        })
    }

    /// The asset for [`PINNED_SCRCPY_VERSION`].
    pub fn pinned(platform: HostPlatform) -> Self {
        // `PINNED_SCRCPY_VERSION` is a constant; a unit test keeps it valid.
        Self::new(PINNED_SCRCPY_VERSION, platform).expect("the pinned version is dotted digits")
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn platform(&self) -> HostPlatform {
        self.platform
    }

    /// The GitHub asset name, e.g. `scrcpy-win64-v5.0.1.zip`.
    pub fn filename(&self) -> &str {
        &self.filename
    }

    pub fn format(&self) -> ArchiveFormat {
        self.format
    }

    /// The direct download URL for the asset.
    pub fn url(&self) -> String {
        format!("{RELEASE_BASE_URL}/v{}/{}", self.version, self.filename)
    }

    /// The release's checksum manifest.
    pub fn sums_url(&self) -> String {
        format!("{RELEASE_BASE_URL}/v{}/SHA256SUMS.txt", self.version)
    }

    /// `<root>/<version>/<platform>/`.
    pub fn install_directory(&self, root: &Path) -> PathBuf {
        self.platform.install_directory(root, &self.version)
    }
}

/// A byte stream for one URL. Implemented by [`GitHubReleaseSource`] in the
/// app and by in-memory sources in tests.
pub trait ReleaseSource {
    /// Opens `url` for reading. HTTP errors (404, 5xx, connection refused)
    /// should surface as [`CoreError::Download`] so the UI can offer a retry.
    fn open(&self, url: &str) -> Result<Box<dyn Read + Send>, CoreError>;
}

/// The real source: GitHub Release downloads over HTTPS (ureq + rustls).
pub struct GitHubReleaseSource {
    agent: ureq::Agent,
}

impl GitHubReleaseSource {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_global(Some(Duration::from_secs(10 * 60)))
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
        }
    }
}

impl Default for GitHubReleaseSource {
    fn default() -> Self {
        Self::new()
    }
}

impl ReleaseSource for GitHubReleaseSource {
    fn open(&self, url: &str) -> Result<Box<dyn Read + Send>, CoreError> {
        let response = self
            .agent
            .get(url)
            .call()
            .map_err(|error| CoreError::Download(format!("{url}: {error}")))?;
        Ok(Box::new(response.into_body().into_reader()))
    }
}

/// What one verified download wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadReport {
    /// Lowercase SHA-256 of the bytes written.
    pub sha256: String,
    pub bytes: u64,
}

/// Streams `url` into `destination`, hashing while writing, then verifies the
/// digest.
///
/// On any failure — network, size cap, write error or checksum mismatch — the
/// partially written file is removed, so a retry starts clean.
pub fn download_verified(
    source: &dyn ReleaseSource,
    url: &str,
    expected_sha256: &str,
    destination: &Path,
) -> Result<DownloadReport, CoreError> {
    download_verified_with_limit(source, url, expected_sha256, destination, MAX_ASSET_BYTES)
}

fn download_verified_with_limit(
    source: &dyn ReleaseSource,
    url: &str,
    expected_sha256: &str,
    destination: &Path,
    max_bytes: u64,
) -> Result<DownloadReport, CoreError> {
    let expected = normalize_sha256(expected_sha256).ok_or_else(|| {
        CoreError::Download(format!("invalid expected SHA-256: {expected_sha256}"))
    })?;
    let mut reader = source.open(url)?;
    let mut file =
        File::create(destination).map_err(|error| CoreError::io("create download file", error))?;

    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut bytes = 0u64;
    let copy = (|| -> Result<(), CoreError> {
        loop {
            let read = reader
                .read(&mut buffer)
                .map_err(|error| CoreError::Download(format!("read {url}: {error}")))?;
            if read == 0 {
                break;
            }
            bytes += read as u64;
            if bytes > max_bytes {
                return Err(CoreError::Download(format!(
                    "{url} is larger than the {max_bytes} byte limit"
                )));
            }
            hasher.update(&buffer[..read]);
            file.write_all(&buffer[..read])
                .map_err(|error| CoreError::io("write download file", error))?;
        }
        file.flush()
            .map_err(|error| CoreError::io("flush download file", error))
    })();

    if let Err(error) = copy {
        drop(file);
        let _ = fs::remove_file(destination);
        return Err(error);
    }
    drop(file);

    let actual = hex::encode(hasher.finalize());
    if actual != expected {
        let _ = fs::remove_file(destination);
        return Err(CoreError::ChecksumMismatch { expected, actual });
    }
    Ok(DownloadReport {
        sha256: actual,
        bytes,
    })
}

/// Fetches and bounds a `SHA256SUMS.txt` manifest.
pub fn fetch_sha256_manifest(source: &dyn ReleaseSource, url: &str) -> Result<String, CoreError> {
    let reader = source.open(url)?;
    let mut bytes = Vec::new();
    reader
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| CoreError::Download(format!("read {url}: {error}")))?;
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(CoreError::Download(format!(
            "{url} is larger than a checksum manifest"
        )));
    }
    String::from_utf8(bytes).map_err(|_| CoreError::Download(format!("{url} is not UTF-8")))
}

/// A release that is ready to use.
#[derive(Debug, Clone)]
pub struct InstalledRelease {
    pub version: String,
    pub platform: HostPlatform,
    pub directory: PathBuf,
    /// `false` when a complete earlier install was reused (nothing downloaded).
    pub downloaded: bool,
    /// Bytes downloaded by this call; 0 when reused.
    pub bytes: u64,
    /// What the extractor wrote and skipped (empty when reused).
    pub report: ExtractionReport,
}

/// Downloads, verifies and installs `asset` under `root`.
///
/// Layout: `<root>/<version>/<platform>/`. The archive is extracted into a
/// staging directory next to the destination and moved into place with a
/// rename, so a crash never leaves a half-installed release. An existing
/// complete version directory is reused and never overwritten.
pub fn install_release(
    source: &dyn ReleaseSource,
    asset: &ReleaseAsset,
    root: &Path,
) -> Result<InstalledRelease, CoreError> {
    let directory = asset.install_directory(root);
    if directory.exists() {
        if is_complete_install(&directory, asset.platform()) {
            return Ok(InstalledRelease {
                version: asset.version().to_string(),
                platform: asset.platform(),
                directory,
                downloaded: false,
                bytes: 0,
                report: ExtractionReport::default(),
            });
        }
        return Err(CoreError::Install(format!(
            "install directory exists but is incomplete: {}",
            directory.display()
        )));
    }

    fs::create_dir_all(root).map_err(|error| CoreError::io("create tools directory", error))?;
    let staging = StagingDir::new(root)?;
    let archive_path = staging.path().join(asset.filename());

    let manifest_url = asset.sums_url();
    let manifest = fetch_sha256_manifest(source, &manifest_url)?;
    let expected = parse_sha256_manifest(&manifest, asset.filename()).ok_or_else(|| {
        CoreError::Download(format!(
            "{manifest_url} has no checksum for {}",
            asset.filename()
        ))
    })?;
    let download = download_verified(source, &asset.url(), &expected, &archive_path)?;

    let extract_directory = staging.path().join("extract");
    let policy = asset.platform().extract_policy();
    let report = match asset.format() {
        ArchiveFormat::Zip => extract_zip_file(&archive_path, &extract_directory, &policy)?,
        ArchiveFormat::TarGz => extract_tar_gz_file(&archive_path, &extract_directory, &policy)?,
    };
    verify_install_report(&report, asset.platform())?;

    let parent = directory.parent().ok_or_else(|| {
        CoreError::InvalidInput(format!(
            "install directory has no parent: {}",
            directory.display()
        ))
    })?;
    fs::create_dir_all(parent).map_err(|error| CoreError::io("create version directory", error))?;
    match fs::rename(&extract_directory, &directory) {
        Ok(()) => {}
        Err(error) => {
            // Another instance may have completed the same install first.
            if directory.exists() && is_complete_install(&directory, asset.platform()) {
                return Ok(InstalledRelease {
                    version: asset.version().to_string(),
                    platform: asset.platform(),
                    directory,
                    downloaded: false,
                    bytes: 0,
                    report,
                });
            }
            return Err(CoreError::io(
                "move the installed release into place",
                error,
            ));
        }
    }

    Ok(InstalledRelease {
        version: asset.version().to_string(),
        platform: asset.platform(),
        directory,
        downloaded: true,
        bytes: download.bytes,
        report,
    })
}

/// [`install_release`] for [`PINNED_SCRCPY_VERSION`].
pub fn install_pinned(
    source: &dyn ReleaseSource,
    platform: HostPlatform,
    root: &Path,
) -> Result<InstalledRelease, CoreError> {
    install_release(source, &ReleaseAsset::pinned(platform), root)
}

fn validate_version(version: &str) -> Result<&str, CoreError> {
    let version = version.trim();
    if version.is_empty() || version.len() > 16 {
        return Err(CoreError::InvalidInput(
            "release version must be dotted digits like 5.0.1".into(),
        ));
    }
    let parts: Vec<&str> = version.split('.').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return Err(CoreError::InvalidInput(
            "release version must be dotted digits like 5.0.1".into(),
        ));
    }
    for part in parts {
        if part.is_empty() || !part.chars().all(|ch| ch.is_ascii_digit()) {
            return Err(CoreError::InvalidInput(
                "release version must be dotted digits like 5.0.1".into(),
            ));
        }
    }
    Ok(version)
}

fn verify_install_report(
    report: &ExtractionReport,
    platform: HostPlatform,
) -> Result<(), CoreError> {
    let missing: Vec<&str> = platform
        .required_files()
        .iter()
        .copied()
        .filter(|name| !report.contains_file_name(name))
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(CoreError::Archive(format!(
            "archive is missing required files: {}",
            missing.join(", ")
        )))
    }
}

fn is_complete_install(directory: &Path, platform: HostPlatform) -> bool {
    platform
        .required_files()
        .iter()
        .all(|name| directory.join(name).is_file())
}

/// A private, same-volume scratch directory. Dropping it removes everything
/// that was not renamed into place.
struct StagingDir {
    path: PathBuf,
}

impl StagingDir {
    fn new(root: &Path) -> Result<Self, CoreError> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let parent = root.join(".tmp");
        fs::create_dir_all(&parent)
            .map_err(|error| CoreError::io("create download staging directory", error))?;
        for _ in 0..64 {
            let path = parent.join(format!(
                "{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(CoreError::io("create download staging directory", error));
                }
            }
        }
        Err(CoreError::Download(
            "could not create a unique download staging directory".into(),
        ))
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for StagingDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
        if let Some(parent) = self.path.parent() {
            // Succeeds only when no concurrent install is using `.tmp`.
            let _ = fs::remove_dir(parent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::checksum::sha256_bytes;
    use std::cell::Cell;
    use std::io::Cursor;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "scrcpy-desk-core-download-{}-{}-{}",
                std::process::id(),
                label,
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    struct MemorySource {
        files: Vec<(String, Vec<u8>)>,
        opens: Cell<usize>,
    }

    impl MemorySource {
        fn new(files: Vec<(String, Vec<u8>)>) -> Self {
            Self {
                files,
                opens: Cell::new(0),
            }
        }

        fn opens(&self) -> usize {
            self.opens.get()
        }
    }

    impl ReleaseSource for MemorySource {
        fn open(&self, url: &str) -> Result<Box<dyn Read + Send>, CoreError> {
            self.opens.set(self.opens.get() + 1);
            self.files
                .iter()
                .find(|(candidate, _)| candidate == url)
                .map(|(_, bytes)| Box::new(Cursor::new(bytes.clone())) as Box<dyn Read + Send>)
                .ok_or_else(|| CoreError::Download(format!("404 {url}")))
        }
    }

    fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, data) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn build_tar_gz(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use flate2::Compression;
        use flate2::write::GzEncoder;
        use tar::{Builder, Header};

        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let mut builder = Builder::new(encoder);
        for (name, data) in entries {
            let mut header = Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_mtime(0);
            builder.append_data(&mut header, name, *data).unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap()
    }

    fn windows_zip() -> Vec<u8> {
        build_zip(&[
            ("scrcpy-win64-v5.0.1/scrcpy.exe", b"exe"),
            ("scrcpy-win64-v5.0.1/adb.exe", b"adb"),
            ("scrcpy-win64-v5.0.1/scrcpy-server", b"server"),
            ("scrcpy-win64-v5.0.1/SDL3.dll", b"dll"),
            ("scrcpy-win64-v5.0.1/open_a_terminal_here.bat", b"bat"),
        ])
    }

    fn source_with(asset: &ReleaseAsset, bytes: Vec<u8>) -> MemorySource {
        let manifest = format!("{}  {}\n", sha256_bytes(&bytes), asset.filename());
        source_with_manifest(asset, bytes, manifest)
    }

    fn source_with_manifest(
        asset: &ReleaseAsset,
        bytes: Vec<u8>,
        manifest: String,
    ) -> MemorySource {
        MemorySource::new(vec![
            (asset.sums_url(), manifest.into_bytes()),
            (asset.url(), bytes),
        ])
    }

    #[test]
    fn builds_the_official_scrcpy_501_asset_names_and_urls() {
        let expected = [
            (HostPlatform::WindowsX64, "scrcpy-win64-v5.0.1.zip"),
            (HostPlatform::WindowsX86, "scrcpy-win32-v5.0.1.zip"),
            (HostPlatform::WindowsArm64, "scrcpy-winarm64-v5.0.1.zip"),
            (
                HostPlatform::MacosAarch64,
                "scrcpy-macos-aarch64-v5.0.1.tar.gz",
            ),
            (
                HostPlatform::MacosX86_64,
                "scrcpy-macos-x86_64-v5.0.1.tar.gz",
            ),
            (
                HostPlatform::LinuxX86_64,
                "scrcpy-linux-x86_64-v5.0.1.tar.gz",
            ),
        ];
        for (platform, filename) in expected {
            let asset = ReleaseAsset::new("5.0.1", platform).unwrap();
            assert_eq!(asset.filename(), filename);
            assert_eq!(
                asset.url(),
                format!("https://github.com/Genymobile/scrcpy/releases/download/v5.0.1/{filename}")
            );
            assert_eq!(
                asset.sums_url(),
                "https://github.com/Genymobile/scrcpy/releases/download/v5.0.1/SHA256SUMS.txt"
            );
        }
        assert_eq!(
            ReleaseAsset::pinned(HostPlatform::WindowsX64).filename(),
            "scrcpy-win64-v5.0.1.zip"
        );
    }

    #[test]
    fn release_versions_must_be_dotted_digits() {
        for bad in [
            "", "5", "5.0.1.2", "../5.0.1", "5/0.1", "v5.0.1", "5.0.x", " 5 .0",
        ] {
            assert!(
                ReleaseAsset::new(bad, HostPlatform::WindowsX64).is_err(),
                "{bad:?} should be rejected"
            );
        }
        for good in ["5.0", "5.0.1", " 5.0.1 "] {
            assert!(ReleaseAsset::new(good, HostPlatform::WindowsX64).is_ok());
        }
    }

    #[test]
    fn current_platform_maps_to_a_complete_asset() {
        if let Some(platform) = HostPlatform::current() {
            assert!(!platform.slug().is_empty());
            assert!(!platform.required_files().is_empty());
            let asset = ReleaseAsset::pinned(platform);
            assert_eq!(asset.version(), PINNED_SCRCPY_VERSION);
        }
    }

    #[test]
    fn download_verified_writes_the_file_and_reports_bytes() {
        let asset = ReleaseAsset::pinned(HostPlatform::WindowsX64);
        let source = source_with(&asset, b"payload".to_vec());
        let dir = TempDir::new("download");
        let target = dir.path.join("asset.bin");
        let report =
            download_verified(&source, &asset.url(), &sha256_bytes(b"payload"), &target).unwrap();
        assert_eq!(report.bytes, 7);
        assert_eq!(report.sha256, sha256_bytes(b"payload"));
        assert_eq!(std::fs::read(&target).unwrap(), b"payload");
    }

    #[test]
    fn checksum_mismatch_removes_the_partial_download_and_is_retryable() {
        let asset = ReleaseAsset::pinned(HostPlatform::WindowsX64);
        let source = source_with(&asset, b"payload".to_vec());
        let dir = TempDir::new("mismatch");
        let target = dir.path.join("asset.bin");
        let error = download_verified(&source, &asset.url(), &"0".repeat(64), &target).unwrap_err();
        assert!(matches!(error, CoreError::ChecksumMismatch { .. }));
        assert!(error.retryable());
        assert!(!target.exists());
    }

    #[test]
    fn a_missing_asset_is_a_download_error() {
        let source = MemorySource::new(Vec::new());
        let dir = TempDir::new("missing");
        let error = download_verified(
            &source,
            "https://example.invalid/x.zip",
            &sha256_bytes(b"x"),
            &dir.path.join("x.zip"),
        )
        .unwrap_err();
        assert!(matches!(error, CoreError::Download(_)));
        assert!(error.retryable());
    }

    #[test]
    fn installs_a_windows_zip_into_version_and_platform_directories() {
        let asset = ReleaseAsset::pinned(HostPlatform::WindowsX64);
        let source = source_with(&asset, windows_zip());
        let root = TempDir::new("install");

        let installed = install_release(&source, &asset, &root.path).unwrap();
        assert!(installed.downloaded);
        assert_eq!(installed.version, "5.0.1");
        assert_eq!(installed.directory, root.path.join("5.0.1").join("win64"));
        assert!(installed.directory.join("scrcpy.exe").is_file());
        assert!(installed.directory.join("adb.exe").is_file());
        assert!(installed.directory.join("scrcpy-server").is_file());
        assert!(installed.directory.join("SDL3.dll").is_file());
        assert!(
            !installed
                .directory
                .join("open_a_terminal_here.bat")
                .exists()
        );
        assert_eq!(source.opens(), 2);
        assert!(!root.path.join(".tmp").exists());
    }

    #[test]
    fn an_existing_complete_version_is_reused_and_never_overwritten() {
        let asset = ReleaseAsset::pinned(HostPlatform::WindowsX64);
        let source = source_with(&asset, windows_zip());
        let root = TempDir::new("reuse");

        let installed = install_release(&source, &asset, &root.path).unwrap();
        std::fs::write(installed.directory.join("marker.txt"), b"keep").unwrap();
        let opens = source.opens();
        let second = install_release(&source, &asset, &root.path).unwrap();
        assert!(!second.downloaded);
        assert_eq!(second.bytes, 0);
        assert_eq!(source.opens(), opens, "reuse must not touch the network");
        assert_eq!(
            std::fs::read(second.directory.join("marker.txt")).unwrap(),
            b"keep"
        );
    }

    #[test]
    fn an_incomplete_install_directory_is_reported_not_overwritten() {
        let asset = ReleaseAsset::pinned(HostPlatform::WindowsX64);
        let source = source_with(&asset, windows_zip());
        let root = TempDir::new("incomplete");
        let directory = asset.install_directory(&root.path);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("scrcpy.exe"), b"old").unwrap();

        let error = install_release(&source, &asset, &root.path).unwrap_err();
        assert!(!error.retryable());
        assert!(error.to_string().contains("incomplete"));
        assert_eq!(std::fs::read(directory.join("scrcpy.exe")).unwrap(), b"old");
    }

    #[test]
    fn checksum_mismatch_leaves_no_install_and_no_staging_files() {
        let asset = ReleaseAsset::pinned(HostPlatform::WindowsX64);
        let source = source_with_manifest(
            &asset,
            windows_zip(),
            format!("{}  {}\n", "0".repeat(64), asset.filename()),
        );
        let root = TempDir::new("badsum");
        let error = install_release(&source, &asset, &root.path).unwrap_err();
        assert!(matches!(error, CoreError::ChecksumMismatch { .. }));
        assert!(!asset.install_directory(&root.path).exists());
        assert!(!root.path.join(".tmp").exists());
    }

    #[test]
    fn a_manifest_without_the_asset_is_a_download_error() {
        let asset = ReleaseAsset::pinned(HostPlatform::WindowsX64);
        let source = source_with_manifest(
            &asset,
            windows_zip(),
            format!("{}  other.zip\n", sha256_bytes(b"x")),
        );
        let root = TempDir::new("nomanifest");
        let error = install_release(&source, &asset, &root.path).unwrap_err();
        assert!(matches!(error, CoreError::Download(_)));
        assert!(error.to_string().contains(asset.filename()));
    }

    #[test]
    fn a_zip_slip_asset_is_rejected_and_nothing_is_installed() {
        let asset = ReleaseAsset::pinned(HostPlatform::WindowsX64);
        let zip = build_zip(&[
            ("scrcpy-win64-v5.0.1/../evil.dll", b"evil"),
            ("scrcpy-win64-v5.0.1/scrcpy.exe", b"exe"),
        ]);
        let source = source_with(&asset, zip);
        let root = TempDir::new("slip");
        let error = install_release(&source, &asset, &root.path).unwrap_err();
        assert!(matches!(error, CoreError::UnsafeArchive(_)));
        assert!(!asset.install_directory(&root.path).exists());
        assert!(!root.path.join("evil.dll").exists());
    }

    #[test]
    fn installs_a_linux_tarball_with_a_shared_object() {
        let asset = ReleaseAsset::new("5.0.1", HostPlatform::LinuxX86_64).unwrap();
        let tar = build_tar_gz(&[
            ("scrcpy-linux-x86_64-v5.0.1/scrcpy", b"bin"),
            ("scrcpy-linux-x86_64-v5.0.1/adb", b"adb"),
            ("scrcpy-linux-x86_64-v5.0.1/scrcpy-server", b"server"),
            ("scrcpy-linux-x86_64-v5.0.1/LICENSE", b"license"),
            ("scrcpy-linux-x86_64-v5.0.1/libSDL3.so.0", b"so"),
            ("scrcpy-linux-x86_64-v5.0.1/scrcpy.1", b"man"),
        ]);
        let source = source_with(&asset, tar);
        let root = TempDir::new("linux");
        let installed = install_release(&source, &asset, &root.path).unwrap();
        assert!(installed.downloaded);
        assert_eq!(
            installed.directory,
            root.path.join("5.0.1").join("linux-x86_64")
        );
        assert!(installed.directory.join("scrcpy").is_file());
        assert!(installed.directory.join("libSDL3.so.0").is_file());
        assert!(!installed.directory.join("scrcpy.1").exists());
    }

    #[test]
    fn a_release_missing_the_server_is_rejected() {
        let asset = ReleaseAsset::pinned(HostPlatform::WindowsX64);
        let zip = build_zip(&[
            ("scrcpy-win64-v5.0.1/scrcpy.exe", b"exe"),
            ("scrcpy-win64-v5.0.1/adb.exe", b"adb"),
        ]);
        let source = source_with(&asset, zip);
        let root = TempDir::new("noserver");
        let error = install_release(&source, &asset, &root.path).unwrap_err();
        assert!(matches!(error, CoreError::Archive(_)));
        assert!(error.to_string().contains("scrcpy-server"));
        assert!(!asset.install_directory(&root.path).exists());
    }

    #[test]
    fn a_manifest_larger_than_the_cap_is_rejected() {
        let source = MemorySource::new(vec![(
            "https://example.invalid/SHA256SUMS.txt".to_string(),
            vec![b'a'; (MAX_MANIFEST_BYTES + 1) as usize],
        )]);
        let error =
            fetch_sha256_manifest(&source, "https://example.invalid/SHA256SUMS.txt").unwrap_err();
        assert!(matches!(error, CoreError::Download(_)));
        assert!(error.to_string().contains("manifest"));
    }

    #[test]
    fn an_asset_larger_than_the_cap_is_rejected() {
        // The public cap is 128 MiB; a source whose reader never ends proves
        // the limit check without writing 128 MiB first.
        struct Endless;
        impl ReleaseSource for Endless {
            fn open(&self, _url: &str) -> Result<Box<dyn Read + Send>, CoreError> {
                Ok(Box::new(std::io::repeat(b'x')))
            }
        }
        let dir = TempDir::new("endless");
        let target = dir.path.join("huge.zip");
        let error = download_verified_with_limit(
            &Endless,
            "https://example.invalid/huge.zip",
            &sha256_bytes(b"x"),
            &target,
            8,
        )
        .unwrap_err();
        assert!(matches!(error, CoreError::Download(_)));
        assert!(error.to_string().contains("larger than"));
        assert!(!target.exists());
    }
}
