//! Whitelisted, path-safe zip extraction for downloaded scrcpy releases.
//!
//! A release archive is untrusted input: it may contain `../` entries, absolute
//! paths, backslash separators, Windows device names or symlinks. The policy
//! below rejects those outright, skips files that are not part of the scrcpy
//! runtime (README, `.bat` helpers, ...), strips the release's single top-level
//! directory, and enforces size/entry limits to bound zip bombs.
//!
//! The app still extracts into a fresh temporary directory and only swaps the
//! result into the managed tools root after this function succeeds.

use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};

use zip::ZipArchive;

use crate::error::CoreError;

/// Which archive members may be written and how much work is allowed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractPolicy {
    /// File basenames (case-insensitive) always allowed.
    pub allowed_names: Vec<String>,
    /// File extensions (without dot, case-insensitive) always allowed.
    pub allowed_extensions: Vec<String>,
    /// Strip a common top-level directory (e.g. `scrcpy-win64-v5.0.1/`).
    pub strip_common_root: bool,
    /// Maximum number of archive entries.
    pub max_entries: usize,
    /// Maximum uncompressed size of one extracted file.
    pub max_entry_size: u64,
    /// Maximum total uncompressed bytes written.
    pub max_total_size: u64,
}

impl Default for ExtractPolicy {
    fn default() -> Self {
        Self {
            allowed_names: [
                "scrcpy",
                "scrcpy.exe",
                "adb",
                "adb.exe",
                "scrcpy-server",
                "scrcpy-server.jar",
                "license",
                "license.txt",
            ]
            .into_iter()
            .map(str::to_string)
            .collect(),
            allowed_extensions: vec!["dll".to_string()],
            strip_common_root: true,
            max_entries: 2048,
            max_entry_size: 256 * 1024 * 1024,
            max_total_size: 1024 * 1024 * 1024,
        }
    }
}

impl ExtractPolicy {
    /// The policy for an official scrcpy release (Windows zip: DLLs).
    pub fn scrcpy_release() -> Self {
        Self::default()
    }

    /// The policy for the Linux tar.gz release.
    ///
    /// Same runtime files as Windows, plus shared objects: scrcpy links
    /// against them (`libSDL3.so.0`, `libusb-1.0.so.0`), and a versioned
    /// soname keeps a digit suffix after `.so`. Every other binary remains
    /// rejected.
    pub fn scrcpy_linux_release() -> Self {
        Self {
            allowed_extensions: vec!["so".to_string()],
            ..Self::default()
        }
    }

    /// The policy for the macOS tar.gz release (dylibs instead of DLLs).
    pub fn scrcpy_macos_release() -> Self {
        Self {
            allowed_extensions: vec!["dylib".to_string()],
            ..Self::default()
        }
    }

    pub(crate) fn allows(&self, archive_name: &str) -> bool {
        let base = archive_name.rsplit('/').next().unwrap_or(archive_name);
        let base = base.to_ascii_lowercase();
        if self
            .allowed_names
            .iter()
            .any(|name| base == name.to_ascii_lowercase())
        {
            return true;
        }
        if self
            .allowed_extensions
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case("so"))
            && is_versioned_shared_object(&base)
        {
            return true;
        }
        base.rsplit_once('.').is_some_and(|(_, extension)| {
            self.allowed_extensions
                .iter()
                .any(|allowed| extension == allowed.to_ascii_lowercase())
        })
    }
}

/// `libSDL3.so.0` / `libusb-1.0.so.0.3.0`: a shared object whose version
/// suffix is digits and dots. `evil.so.exe` does not qualify.
fn is_versioned_shared_object(base: &str) -> bool {
    base.rsplit_once(".so.").is_some_and(|(prefix, suffix)| {
        !prefix.is_empty()
            && !suffix.is_empty()
            && suffix.chars().all(|ch| ch.is_ascii_digit() || ch == '.')
    })
}

/// What an extraction wrote and skipped.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtractionReport {
    /// Absolute/relative paths created under the destination, in archive order.
    pub files: Vec<PathBuf>,
    /// Archive names skipped because they are not part of the runtime.
    pub skipped: Vec<String>,
}

impl ExtractionReport {
    /// Whether a file with this basename was extracted.
    pub fn contains_file_name(&self, file_name: &str) -> bool {
        self.files
            .iter()
            .any(|path| path.file_name().is_some_and(|name| name == file_name))
    }
}

/// The files an extracted scrcpy release must contain to be usable.
pub fn required_scrcpy_files() -> &'static [&'static str] {
    if cfg!(windows) {
        &["scrcpy.exe", "adb.exe", "scrcpy-server"]
    } else {
        &["scrcpy", "adb", "scrcpy-server"]
    }
}

/// Names from [`required_scrcpy_files`] that the extraction did not produce.
pub fn missing_scrcpy_files(report: &ExtractionReport) -> Vec<&'static str> {
    required_scrcpy_files()
        .iter()
        .copied()
        .filter(|name| !report.contains_file_name(name))
        .collect()
}

/// Verifies that an extraction produced the scrcpy binary, adb and server.
///
/// A release without the server would "install" but never start a session, so
/// this is a hard error with the missing names listed.
pub fn verify_scrcpy_layout(report: &ExtractionReport) -> Result<(), CoreError> {
    let missing = missing_scrcpy_files(report);
    if missing.is_empty() {
        Ok(())
    } else {
        Err(CoreError::Archive(format!(
            "archive is missing required files: {}",
            missing.join(", ")
        )))
    }
}

/// Opens `archive_path` and extracts it with [`extract_zip_safe`].
pub fn extract_zip_file(
    archive_path: &Path,
    destination: &Path,
    policy: &ExtractPolicy,
) -> Result<ExtractionReport, CoreError> {
    let file = std::fs::File::open(archive_path)
        .map_err(|error| CoreError::io("open downloaded archive", error))?;
    extract_zip_safe(file, destination, policy)
}

/// Extracts a zip archive, enforcing the policy.
///
/// A policy violation (traversal, absolute path, symlink, special file, size
/// limit) aborts the whole extraction and removes files written so far. Files
/// outside the whitelist are skipped and reported.
pub fn extract_zip_safe<R: Read + Seek>(
    reader: R,
    destination: &Path,
    policy: &ExtractPolicy,
) -> Result<ExtractionReport, CoreError> {
    let mut report = ExtractionReport::default();
    match extract_into(reader, destination, policy, &mut report) {
        Ok(()) => Ok(report),
        Err(error) => {
            cleanup(&report.files);
            Err(error)
        }
    }
}

fn extract_into<R: Read + Seek>(
    reader: R,
    destination: &Path,
    policy: &ExtractPolicy,
    report: &mut ExtractionReport,
) -> Result<(), CoreError> {
    let mut archive = ZipArchive::new(reader).map_err(map_zip_error)?;
    if archive.len() > policy.max_entries {
        return Err(CoreError::UnsafeArchive(format!(
            "archive has {} entries (limit {})",
            archive.len(),
            policy.max_entries
        )));
    }

    fs::create_dir_all(destination)
        .map_err(|error| CoreError::io("create extraction directory", error))?;
    let destination_root = destination
        .canonicalize()
        .map_err(|error| CoreError::io("canonicalize extraction directory", error))?;

    let common_root = if policy.strip_common_root {
        let names = archive
            .file_names()
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_zip_error)?;
        find_common_root(
            names
                .iter()
                .map(|name| name.as_ref())
                .filter(|name| policy.allows(name)),
        )
    } else {
        None
    };

    let mut total_written = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(map_zip_error)?;
        let archive_name = entry.name().map_err(map_zip_error)?.into_owned();
        if entry.is_dir() {
            continue;
        }
        if entry.is_symlink() {
            return Err(CoreError::UnsafeArchive(format!(
                "archive entry is a symlink: {archive_name}"
            )));
        }
        if let Some(mode) = entry.unix_mode() {
            let kind = mode & 0o170000;
            if kind != 0 && kind != 0o100000 && kind != 0o040000 {
                return Err(CoreError::UnsafeArchive(format!(
                    "archive entry is a special file: {archive_name}"
                )));
            }
        }
        if entry.enclosed_name().is_none() {
            return Err(CoreError::UnsafeArchive(format!(
                "archive entry escapes the destination: {archive_name}"
            )));
        }

        let relative = sanitize_entry_path(&archive_name, common_root.as_deref())?;
        if relative.as_os_str().is_empty() {
            continue;
        }
        if !policy.allows(&archive_name) {
            report.skipped.push(archive_name);
            continue;
        }

        let declared_size = entry.size();
        if declared_size > policy.max_entry_size {
            return Err(CoreError::UnsafeArchive(format!(
                "archive entry is too large: {relative:?}"
            )));
        }
        if total_written.saturating_add(declared_size) > policy.max_total_size {
            return Err(CoreError::UnsafeArchive(
                "archive expands beyond the configured total size".into(),
            ));
        }

        let target = destination.join(&relative);
        let parent = target.parent().unwrap_or(destination);
        fs::create_dir_all(parent)
            .map_err(|error| CoreError::io("create extraction subdirectory", error))?;
        let parent_canonical = parent
            .canonicalize()
            .map_err(|error| CoreError::io("canonicalize extraction subdirectory", error))?;
        if !parent_canonical.starts_with(&destination_root) {
            return Err(CoreError::UnsafeArchive(format!(
                "archive entry escapes the destination: {archive_name}"
            )));
        }

        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|error| CoreError::io("create extracted file", error))?;
        report.files.push(target);

        copy_limited(
            &mut entry,
            &mut output,
            policy.max_entry_size,
            policy.max_total_size,
            &mut total_written,
        )?;
        output
            .flush()
            .map_err(|error| CoreError::io("flush extracted file", error))?;
    }

    Ok(())
}

pub(crate) fn copy_limited<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    max_entry_size: u64,
    max_total_size: u64,
    total_written: &mut u64,
) -> Result<(), CoreError> {
    let mut buffer = [0u8; 64 * 1024];
    let mut entry_written = 0u64;
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| CoreError::Archive(format!("read archive entry: {error}")))?;
        if read == 0 {
            break;
        }
        let read = read as u64;
        entry_written += read;
        *total_written = (*total_written).saturating_add(read);
        if entry_written > max_entry_size {
            return Err(CoreError::UnsafeArchive(
                "archive entry exceeded its declared/configured size".into(),
            ));
        }
        if *total_written > max_total_size {
            return Err(CoreError::UnsafeArchive(
                "archive expanded beyond the configured total size".into(),
            ));
        }
        writer
            .write_all(&buffer[..read as usize])
            .map_err(|error| CoreError::io("write extracted file", error))?;
    }
    Ok(())
}

pub(crate) fn cleanup(files: &[PathBuf]) {
    for path in files.iter().rev() {
        let _ = fs::remove_file(path);
    }
}

pub(crate) fn find_common_root<'a>(names: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut root: Option<String> = None;
    let mut saw_file = false;
    for name in names {
        if name.is_empty() || name.ends_with('/') {
            continue;
        }
        saw_file = true;
        let mut components = name.split('/');
        let first = components.next()?;
        if first.is_empty() || first == "." || first == ".." {
            return None;
        }
        components.next()?;
        match &root {
            None => root = Some(first.to_string()),
            Some(existing) if existing == first => {}
            Some(_) => return None,
        }
    }
    if saw_file { root } else { None }
}

/// Validates an entry name and returns the destination-relative path.
pub(crate) fn sanitize_entry_path(
    archive_name: &str,
    strip_root: Option<&str>,
) -> Result<PathBuf, CoreError> {
    if archive_name.is_empty() || archive_name.len() > 4096 {
        return Err(CoreError::UnsafeArchive(
            "archive entry has an invalid name".into(),
        ));
    }
    if archive_name.starts_with('/') || archive_name.starts_with('\\') {
        return Err(CoreError::UnsafeArchive(format!(
            "archive entry uses an absolute path: {archive_name}"
        )));
    }
    if archive_name.contains('\\') {
        return Err(CoreError::UnsafeArchive(format!(
            "archive entry uses a backslash separator: {archive_name}"
        )));
    }
    if archive_name.contains(':') {
        return Err(CoreError::UnsafeArchive(format!(
            "archive entry contains ':': {archive_name}"
        )));
    }
    if archive_name.chars().any(char::is_control) {
        return Err(CoreError::UnsafeArchive(format!(
            "archive entry contains control characters: {archive_name}"
        )));
    }

    let mut components: Vec<&str> = archive_name.trim_end_matches('/').split('/').collect();
    if components
        .iter()
        .any(|component| component.is_empty() || *component == "." || *component == "..")
    {
        return Err(CoreError::UnsafeArchive(format!(
            "archive entry contains an empty, '.' or '..' component: {archive_name}"
        )));
    }
    if let Some(root) = strip_root
        && components.first() == Some(&root)
    {
        components.remove(0);
    }
    if components.is_empty() {
        return Ok(PathBuf::new());
    }

    let mut path = PathBuf::new();
    for component in components {
        validate_component(component, archive_name)?;
        path.push(component);
    }
    Ok(path)
}

fn validate_component(component: &str, archive_name: &str) -> Result<(), CoreError> {
    if component.len() > 255 {
        return Err(CoreError::UnsafeArchive(format!(
            "archive entry component is too long: {archive_name}"
        )));
    }
    if component.ends_with(' ') || component.ends_with('.') {
        return Err(CoreError::UnsafeArchive(format!(
            "archive entry component has a trailing space or dot: {archive_name}"
        )));
    }
    let stem = component
        .split('.')
        .next()
        .unwrap_or(component)
        .to_ascii_uppercase();
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&stem.as_str()) {
        return Err(CoreError::UnsafeArchive(format!(
            "archive entry uses a reserved Windows device name: {archive_name}"
        )));
    }
    Ok(())
}

fn map_zip_error(error: zip::result::ZipError) -> CoreError {
    CoreError::Archive(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "scrcpy-desk-core-archive-{}-{}-{}",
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

    fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, data) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn extract(
        bytes: Vec<u8>,
        policy: &ExtractPolicy,
    ) -> (TempDir, Result<ExtractionReport, CoreError>) {
        let dir = TempDir::new("extract");
        let result = extract_zip_safe(Cursor::new(bytes), &dir.path, policy);
        (dir, result)
    }

    fn read(path: &Path) -> Vec<u8> {
        std::fs::read(path).unwrap()
    }

    #[test]
    fn extracts_whitelisted_files_and_strips_the_release_root() {
        let bytes = build_zip(&[
            ("scrcpy-win64-v5.0.1/scrcpy.exe", b"exe"),
            ("scrcpy-win64-v5.0.1/SDL3.dll", b"dll"),
            ("scrcpy-win64-v5.0.1/LICENSE", b"license"),
            ("scrcpy-win64-v5.0.1/scrcpy-server", b"server"),
            ("scrcpy-win64-v5.0.1/open_a_terminal_here.bat", b"bat"),
        ]);
        let (dir, result) = extract(bytes, &ExtractPolicy::default());
        let report = result.unwrap();
        assert_eq!(report.files.len(), 4);
        assert_eq!(
            report.skipped,
            vec!["scrcpy-win64-v5.0.1/open_a_terminal_here.bat"]
        );
        assert_eq!(read(&dir.path.join("scrcpy.exe")), b"exe");
        assert_eq!(read(&dir.path.join("SDL3.dll")), b"dll");
        assert_eq!(read(&dir.path.join("LICENSE")), b"license");
        assert_eq!(read(&dir.path.join("scrcpy-server")), b"server");
        assert!(!dir.path.join("scrcpy-win64-v5.0.1").exists());
        assert!(report.contains_file_name("scrcpy.exe"));
        assert!(report.contains_file_name("scrcpy-server"));
    }

    #[test]
    fn leaves_two_roots_alone() {
        let bytes = build_zip(&[("a/scrcpy.exe", b"exe"), ("b/adb.exe", b"adb")]);
        let (dir, result) = extract(bytes, &ExtractPolicy::default());
        let report = result.unwrap();
        assert_eq!(report.files.len(), 2);
        assert_eq!(read(&dir.path.join("a/scrcpy.exe")), b"exe");
        assert_eq!(read(&dir.path.join("b/adb.exe")), b"adb");
    }

    #[test]
    fn skips_unrelated_files_without_failing() {
        let bytes = build_zip(&[("root/README.md", b"readme"), ("root/scrcpy.exe", b"exe")]);
        let (_, result) = extract(bytes, &ExtractPolicy::default());
        let report = result.unwrap();
        assert_eq!(report.files.len(), 1);
        assert_eq!(report.skipped, vec!["root/README.md"]);
    }

    #[test]
    fn rejects_parent_directory_traversal() {
        for name in ["root/../evil.dll", "../evil.dll", "root/a/../../evil.exe"] {
            let bytes = build_zip(&[(name, b"evil")]);
            let (dir, result) = extract(bytes, &ExtractPolicy::default());
            assert!(
                matches!(result, Err(CoreError::UnsafeArchive(_))),
                "{name} should be rejected"
            );
            assert!(!dir.path.join("..").join("evil.dll").exists());
        }
    }

    #[test]
    fn rejects_absolute_paths_and_drive_letters() {
        for name in [
            "/etc/scrcpy.exe",
            "\\Windows\\scrcpy.exe",
            "C:/Windows/scrcpy.exe",
            "C:\\Windows\\scrcpy.exe",
        ] {
            let bytes = build_zip(&[(name, b"evil")]);
            let (_, result) = extract(bytes, &ExtractPolicy::default());
            assert!(
                matches!(result, Err(CoreError::UnsafeArchive(_))),
                "{name} should be rejected"
            );
        }
    }

    #[test]
    fn rejects_backslash_separators_and_empty_components() {
        for name in ["root\\scrcpy.exe", "root//scrcpy.exe", "root/./scrcpy.exe"] {
            let bytes = build_zip(&[(name, b"evil")]);
            let (_, result) = extract(bytes, &ExtractPolicy::default());
            assert!(
                matches!(result, Err(CoreError::UnsafeArchive(_))),
                "{name} should be rejected"
            );
        }
    }

    #[test]
    fn rejects_symlink_entries() {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        writer.add_symlink("root/link", "../evil", options).unwrap();
        writer.start_file("root/scrcpy.exe", options).unwrap();
        writer.write_all(b"exe").unwrap();
        let bytes = writer.finish().unwrap().into_inner();

        let (dir, result) = extract(bytes, &ExtractPolicy::default());
        assert!(matches!(result, Err(CoreError::UnsafeArchive(_))));
        assert!(!dir.path.join("scrcpy.exe").exists());
    }

    #[test]
    fn rejects_reserved_windows_names_and_trailing_dots() {
        for name in [
            "root/CON.dll",
            "root/NUL",
            "root/scrcpy.exe.",
            "root/SDL3.dll ",
        ] {
            let bytes = build_zip(&[(name, b"evil")]);
            let (_, result) = extract(bytes, &ExtractPolicy::default());
            assert!(
                matches!(result, Err(CoreError::UnsafeArchive(_))),
                "{name} should be rejected"
            );
        }
    }

    #[test]
    fn enforces_per_entry_size_and_cleans_up() {
        let bytes = build_zip(&[("root/scrcpy.exe", b"12345")]);
        let policy = ExtractPolicy {
            max_entry_size: 4,
            ..ExtractPolicy::default()
        };
        let (dir, result) = extract(bytes, &policy);
        assert!(matches!(result, Err(CoreError::UnsafeArchive(_))));
        assert!(!dir.path.join("scrcpy.exe").exists());
        assert_eq!(std::fs::read_dir(&dir.path).unwrap().count(), 0);
    }

    #[test]
    fn enforces_total_size_and_removes_partial_output() {
        let bytes = build_zip(&[("root/scrcpy.exe", b"12"), ("root/adb.exe", b"34")]);
        let policy = ExtractPolicy {
            max_total_size: 3,
            ..ExtractPolicy::default()
        };
        let (dir, result) = extract(bytes, &policy);
        assert!(matches!(result, Err(CoreError::UnsafeArchive(_))));
        assert_eq!(std::fs::read_dir(&dir.path).unwrap().count(), 0);
    }

    #[test]
    fn empty_zip_is_an_empty_report() {
        let writer = ZipWriter::new(Cursor::new(Vec::new()));
        let bytes = writer.finish().unwrap().into_inner();
        let (_, result) = extract(bytes, &ExtractPolicy::default());
        assert_eq!(result.unwrap(), ExtractionReport::default());
    }

    #[test]
    fn truncated_archive_maps_to_archive_error() {
        let (_, result) = extract(b"PK\x03\x04not a zip".to_vec(), &ExtractPolicy::default());
        assert!(matches!(result, Err(CoreError::Archive(_))));
    }

    #[test]
    fn deflated_archives_with_directory_entries_extract() {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        writer.add_directory("root/", options).unwrap();
        writer.start_file("root/scrcpy.exe", options).unwrap();
        writer.write_all(b"deflated exe").unwrap();
        writer.start_file("root/SDL3.dll", options).unwrap();
        writer.write_all(b"deflated dll").unwrap();
        let bytes = writer.finish().unwrap().into_inner();

        let (dir, result) = extract(bytes, &ExtractPolicy::default());
        let report = result.unwrap();
        assert_eq!(report.files.len(), 2);
        assert_eq!(read(&dir.path.join("scrcpy.exe")), b"deflated exe");
        assert_eq!(read(&dir.path.join("SDL3.dll")), b"deflated dll");
        assert!(!dir.path.join("root").exists());
    }

    #[test]
    fn policy_can_keep_the_root_when_disabled() {
        let bytes = build_zip(&[("root/scrcpy.exe", b"exe")]);
        let policy = ExtractPolicy {
            strip_common_root: false,
            ..ExtractPolicy::default()
        };
        let (dir, result) = extract(bytes, &policy);
        result.unwrap();
        assert!(dir.path.join("root/scrcpy.exe").is_file());
    }

    #[test]
    fn policy_can_allow_a_custom_extension() {
        let bytes = build_zip(&[("root/libfoo.so", b"so")]);
        let policy = ExtractPolicy {
            allowed_extensions: vec!["so".into()],
            ..ExtractPolicy::default()
        };
        let (dir, result) = extract(bytes, &policy);
        result.unwrap();
        assert_eq!(read(&dir.path.join("libfoo.so")), b"so");
    }

    #[test]
    fn linux_policy_extracts_the_release_and_skips_the_man_page() {
        let bytes = build_zip(&[
            ("scrcpy-linux-x86_64-v5.0.1/scrcpy", b"bin"),
            ("scrcpy-linux-x86_64-v5.0.1/adb", b"adb"),
            ("scrcpy-linux-x86_64-v5.0.1/scrcpy-server", b"server"),
            ("scrcpy-linux-x86_64-v5.0.1/LICENSE", b"license"),
            ("scrcpy-linux-x86_64-v5.0.1/libSDL3.so.0", b"so"),
            ("scrcpy-linux-x86_64-v5.0.1/scrcpy.1", b"man"),
        ]);
        let (dir, result) = extract(bytes, &ExtractPolicy::scrcpy_linux_release());
        let report = result.unwrap();
        assert_eq!(report.files.len(), 5);
        assert_eq!(report.skipped, vec!["scrcpy-linux-x86_64-v5.0.1/scrcpy.1"]);
        assert_eq!(read(&dir.path.join("libSDL3.so.0")), b"so");
    }

    #[test]
    fn linux_policy_allows_shared_objects_but_not_other_binaries() {
        let policy = ExtractPolicy::scrcpy_linux_release();
        for name in [
            "root/libSDL3.so.0",
            "root/libusb-1.0.so.0.3.0",
            "root/libfoo.so",
            "root/scrcpy",
            "root/scrcpy-server",
        ] {
            assert!(policy.allows(name), "{name} should be allowed");
        }
        for name in [
            "root/evil.so.exe",
            "root/libSDL3.so.0.exe",
            "root/scrcpy.1",
            "root/scrcpy.png",
            "root/tool",
        ] {
            assert!(!policy.allows(name), "{name} should be rejected");
        }
    }

    #[test]
    fn default_policy_rejects_shared_objects() {
        assert!(!ExtractPolicy::default().allows("root/libSDL3.so.0"));
        assert!(!ExtractPolicy::default().allows("root/libfoo.so"));
        assert!(ExtractPolicy::default().allows("root/SDL3.dll"));
    }

    #[test]
    fn entry_count_limit_is_enforced() {
        let bytes = build_zip(&[("root/scrcpy.exe", b"a"), ("root/adb.exe", b"b")]);
        let policy = ExtractPolicy {
            max_entries: 1,
            ..ExtractPolicy::default()
        };
        let (_, result) = extract(bytes, &policy);
        assert!(matches!(result, Err(CoreError::UnsafeArchive(_))));
    }

    #[test]
    fn existing_files_are_not_overwritten() {
        let bytes = build_zip(&[("root/scrcpy.exe", b"one")]);
        let dir = TempDir::new("existing");
        let existing = dir.path.join("scrcpy.exe");
        std::fs::write(&existing, b"keep").unwrap();
        let result = extract_zip_safe(Cursor::new(bytes), &dir.path, &ExtractPolicy::default());
        assert!(result.is_err());
        assert_eq!(std::fs::read(&existing).unwrap(), b"keep");
    }

    #[test]
    fn root_detection_ignores_non_whitelisted_entries() {
        let bytes = build_zip(&[("README.md", b"readme"), ("root/scrcpy.exe", b"exe")]);
        let (dir, result) = extract(bytes, &ExtractPolicy::default());
        let report = result.unwrap();
        assert_eq!(report.files.len(), 1);
        assert!(dir.path.join("scrcpy.exe").is_file());
        assert!(!dir.path.join("root").exists());
    }

    #[test]
    fn complete_layout_passes_required_file_check() {
        let required = required_scrcpy_files();
        let names: Vec<String> = required.iter().map(|name| format!("root/{name}")).collect();
        let entries: Vec<(&str, &[u8])> = names
            .iter()
            .map(|name| (name.as_str(), b"x" as &[u8]))
            .collect();
        let bytes = build_zip(&entries);
        let (_, result) = extract(bytes, &ExtractPolicy::default());
        let report = result.unwrap();
        assert!(missing_scrcpy_files(&report).is_empty());
        assert!(verify_scrcpy_layout(&report).is_ok());
    }

    #[test]
    fn missing_server_fails_required_file_check_with_its_name() {
        let required = required_scrcpy_files();
        let names: Vec<String> = required[..2]
            .iter()
            .map(|name| format!("root/{name}"))
            .collect();
        let entries: Vec<(&str, &[u8])> = names
            .iter()
            .map(|name| (name.as_str(), b"x" as &[u8]))
            .collect();
        let bytes = build_zip(&entries);
        let (_, result) = extract(bytes, &ExtractPolicy::default());
        let report = result.unwrap();
        assert!(missing_scrcpy_files(&report).contains(&"scrcpy-server"));
        let error = verify_scrcpy_layout(&report).unwrap_err();
        assert!(error.to_string().contains("scrcpy-server"));
    }
}
