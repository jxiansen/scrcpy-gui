//! Whitelisted, path-safe tar.gz extraction for downloaded Unix releases.
//!
//! This is the same policy as [`crate::tools::archive`]: only runtime files are
//! written, entries that escape the destination (absolute paths, `..`,
//! backslashes, symlinks, hard links, device nodes, FIFOs, sparse files) abort
//! the extraction, the release's single root directory is stripped, and entry
//! count/size limits bound decompression bombs. Files outside the whitelist are
//! skipped and reported.
//!
//! The stream is read twice (once to find the common root, once to extract) so
//! a release is never buffered in memory: the caller passes a file, not bytes.

use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use flate2::read::GzDecoder;
use tar::Archive;

use crate::error::CoreError;
use crate::tools::archive::{
    ExtractPolicy, ExtractionReport, cleanup, copy_limited, find_common_root, sanitize_entry_path,
};

/// Opens `archive_path` and extracts it with [`extract_tar_gz_safe`].
pub fn extract_tar_gz_file(
    archive_path: &Path,
    destination: &Path,
    policy: &ExtractPolicy,
) -> Result<ExtractionReport, CoreError> {
    let file = std::fs::File::open(archive_path)
        .map_err(|error| CoreError::io("open downloaded archive", error))?;
    extract_tar_gz_safe(file, destination, policy)
}

/// Extracts a gzip-compressed tar archive, enforcing the policy.
///
/// A policy violation (traversal, absolute path, link, special file, size
/// limit) aborts the whole extraction and removes files written so far. Files
/// outside the whitelist are skipped and reported.
pub fn extract_tar_gz_safe<R: Read + Seek>(
    mut reader: R,
    destination: &Path,
    policy: &ExtractPolicy,
) -> Result<ExtractionReport, CoreError> {
    let names = scan_whitelisted_names(&mut reader, policy)?;
    let common_root = if policy.strip_common_root {
        find_common_root(names.iter().map(String::as_str))
    } else {
        None
    };
    reader
        .seek(SeekFrom::Start(0))
        .map_err(|error| CoreError::Archive(format!("rewind archive: {error}")))?;

    let mut report = ExtractionReport::default();
    match extract_pass(
        &mut reader,
        destination,
        policy,
        common_root.as_deref(),
        &mut report,
    ) {
        Ok(()) => Ok(report),
        Err(error) => {
            cleanup(&report.files);
            Err(error)
        }
    }
}

/// First pass: bounds the entry count and collects whitelisted file names so
/// the single release root (e.g. `scrcpy-linux-x86_64-v5.0.1/`) can be found.
fn scan_whitelisted_names<R: Read>(
    reader: &mut R,
    policy: &ExtractPolicy,
) -> Result<Vec<String>, CoreError> {
    let mut archive = Archive::new(GzDecoder::new(reader));
    let mut count = 0usize;
    let mut names = Vec::new();
    for entry in archive.entries().map_err(map_tar_error)? {
        let entry = entry.map_err(map_tar_error)?;
        count += 1;
        if count > policy.max_entries {
            return Err(CoreError::UnsafeArchive(format!(
                "archive has more than {} entries",
                policy.max_entries
            )));
        }
        if entry.header().entry_type().is_file() {
            let name = entry_name(&entry)?;
            if policy.allows(&name) {
                names.push(name);
            }
        }
    }
    Ok(names)
}

/// Second pass: validates every entry and writes the whitelisted ones.
fn extract_pass<R: Read>(
    reader: &mut R,
    destination: &Path,
    policy: &ExtractPolicy,
    common_root: Option<&str>,
    report: &mut ExtractionReport,
) -> Result<(), CoreError> {
    let mut archive = Archive::new(GzDecoder::new(reader));

    fs::create_dir_all(destination)
        .map_err(|error| CoreError::io("create extraction directory", error))?;
    let destination_root = destination
        .canonicalize()
        .map_err(|error| CoreError::io("canonicalize extraction directory", error))?;

    let mut total_written = 0u64;
    for entry in archive.entries().map_err(map_tar_error)? {
        let mut entry = entry.map_err(map_tar_error)?;
        let entry_type = entry.header().entry_type();
        if entry_type.is_dir() || entry_type.is_pax_global_extensions() {
            continue;
        }

        let archive_name = entry_name(&entry)?;
        // Symlinks, hard links, character/block devices, FIFOs and sparse
        // files are all rejected: a release only needs regular files.
        if !entry_type.is_file() {
            return Err(CoreError::UnsafeArchive(format!(
                "archive entry is not a regular file: {archive_name}"
            )));
        }

        let relative = sanitize_entry_path(&archive_name, common_root)?;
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

        let entry_mode = entry.header().mode().unwrap_or(0o644);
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
        // Unix binaries must stay executable; on other platforms permissions
        // are not carried by the filesystem model.
        apply_entry_mode(&output, entry_mode)?;
    }

    Ok(())
}

/// Applies the archive's rwx bits, never setuid/setgid/sticky.
fn apply_entry_mode(file: &std::fs::File, mode: u32) -> Result<(), CoreError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = safe_file_mode(mode);
        file.set_permissions(std::fs::Permissions::from_mode(mode))
            .map_err(|error| CoreError::io("set extracted file mode", error))?;
    }
    #[cfg(not(unix))]
    {
        let _ = (file, mode);
    }
    Ok(())
}

/// The permission bits an extracted file may receive (owner/group/other rwx).
#[cfg(unix)]
fn safe_file_mode(mode: u32) -> u32 {
    mode & 0o777
}

/// Reads the raw name bytes: tar stores Unix paths and a platform-specific
/// `Path` conversion could reinterpret separators.
fn entry_name<R: Read>(entry: &tar::Entry<'_, R>) -> Result<String, CoreError> {
    std::str::from_utf8(&entry.path_bytes())
        .map(str::to_owned)
        .map_err(|_| CoreError::UnsafeArchive("archive entry name is not UTF-8".into()))
}

fn map_tar_error(error: std::io::Error) -> CoreError {
    CoreError::Archive(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use std::io::Cursor;
    use std::path::PathBuf;
    use tar::{Builder, EntryType, Header};

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "scrcpy-desk-core-tarball-{}-{}-{}",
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

    fn build_tar_gz(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let mut builder = Builder::new(encoder);
        let mut root = Header::new_gnu();
        root.set_entry_type(EntryType::Directory);
        root.set_size(0);
        root.set_mode(0o755);
        builder
            .append_data(&mut root, "scrcpy-linux-x86_64-v5.0.1/", std::io::empty())
            .unwrap();
        for (name, data) in entries {
            let mut header = Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_mtime(0);
            builder.append_data(&mut header, name, *data).unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap()
    }

    /// Appends an entry whose header name is written byte-for-byte, which is
    /// how a malicious archive (or a zip-slip test) bypasses path validation.
    fn raw_name_tar_gz(name: &[u8], data: &[u8]) -> Vec<u8> {
        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let mut builder = Builder::new(encoder);
        let mut header = Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_mtime(0);
        header.as_mut_bytes()[..name.len()].copy_from_slice(name);
        header.set_cksum();
        builder.append(&header, data).unwrap();
        builder.into_inner().unwrap().finish().unwrap()
    }

    fn extract(
        bytes: Vec<u8>,
        policy: &ExtractPolicy,
    ) -> (TempDir, Result<ExtractionReport, CoreError>) {
        let dir = TempDir::new("extract");
        let result = extract_tar_gz_safe(Cursor::new(bytes), &dir.path, policy);
        (dir, result)
    }

    fn linux_policy() -> ExtractPolicy {
        ExtractPolicy::scrcpy_linux_release()
    }

    #[test]
    fn extracts_the_release_files_and_strips_the_root() {
        let bytes = build_tar_gz(&[
            ("scrcpy-linux-x86_64-v5.0.1/scrcpy", b"bin"),
            ("scrcpy-linux-x86_64-v5.0.1/adb", b"adb"),
            ("scrcpy-linux-x86_64-v5.0.1/scrcpy-server", b"server"),
            ("scrcpy-linux-x86_64-v5.0.1/LICENSE", b"license"),
            ("scrcpy-linux-x86_64-v5.0.1/libSDL3.so.0", b"so"),
            ("scrcpy-linux-x86_64-v5.0.1/scrcpy.1", b"man"),
            ("scrcpy-linux-x86_64-v5.0.1/scrcpy.png", b"png"),
        ]);
        let (dir, result) = extract(bytes, &linux_policy());
        let report = result.unwrap();
        assert_eq!(report.files.len(), 5);
        assert_eq!(
            report.skipped,
            vec![
                "scrcpy-linux-x86_64-v5.0.1/scrcpy.1",
                "scrcpy-linux-x86_64-v5.0.1/scrcpy.png"
            ]
        );
        assert_eq!(std::fs::read(dir.path.join("scrcpy")).unwrap(), b"bin");
        assert_eq!(std::fs::read(dir.path.join("adb")).unwrap(), b"adb");
        assert_eq!(
            std::fs::read(dir.path.join("scrcpy-server")).unwrap(),
            b"server"
        );
        assert_eq!(std::fs::read(dir.path.join("LICENSE")).unwrap(), b"license");
        assert_eq!(std::fs::read(dir.path.join("libSDL3.so.0")).unwrap(), b"so");
        assert!(!dir.path.join("scrcpy-linux-x86_64-v5.0.1").exists());
    }

    #[test]
    fn leaves_two_roots_alone() {
        let bytes = build_tar_gz(&[("a/scrcpy", b"one"), ("b/adb", b"two")]);
        let (dir, result) = extract(bytes, &linux_policy());
        let report = result.unwrap();
        assert_eq!(report.files.len(), 2);
        assert_eq!(std::fs::read(dir.path.join("a/scrcpy")).unwrap(), b"one");
        assert_eq!(std::fs::read(dir.path.join("b/adb")).unwrap(), b"two");
    }

    #[test]
    fn rejects_parent_directory_traversal() {
        for name in [
            b"root/../evil.so".as_slice(),
            b"../evil.so".as_slice(),
            b"root/a/../../evil.so".as_slice(),
        ] {
            let bytes = raw_name_tar_gz(name, b"evil");
            let (dir, result) = extract(bytes, &linux_policy());
            assert!(
                matches!(result, Err(CoreError::UnsafeArchive(_))),
                "{name:?} should be rejected"
            );
            assert!(!dir.path.join("evil.so").exists());
            assert!(!dir.path.join("..").join("evil.so").exists());
            assert_eq!(std::fs::read_dir(&dir.path).unwrap().count(), 0);
        }
    }

    #[test]
    fn rejects_absolute_paths_and_backslash_separators() {
        for name in [
            b"/etc/evil".as_slice(),
            b"\\Windows\\evil".as_slice(),
            b"root\\scrcpy".as_slice(),
            b"C:/Windows/evil".as_slice(),
        ] {
            let bytes = raw_name_tar_gz(name, b"evil");
            let (_, result) = extract(bytes, &linux_policy());
            assert!(
                matches!(result, Err(CoreError::UnsafeArchive(_))),
                "{name:?} should be rejected"
            );
        }
    }

    #[test]
    fn rejects_symlink_and_hard_link_entries() {
        for entry_type in [EntryType::Symlink, EntryType::Link] {
            let encoder = GzEncoder::new(Vec::new(), Compression::default());
            let mut builder = Builder::new(encoder);
            let mut link = Header::new_gnu();
            link.set_entry_type(entry_type);
            link.set_size(0);
            link.set_mode(0o777);
            builder
                .append_link(&mut link, "root/evil", "../outside")
                .unwrap();
            let mut payload = Header::new_gnu();
            payload.set_size(3);
            builder
                .append_data(&mut payload, "root/scrcpy", b"bin".as_slice())
                .unwrap();
            let bytes = builder.into_inner().unwrap().finish().unwrap();

            let (dir, result) = extract(bytes, &linux_policy());
            assert!(
                matches!(result, Err(CoreError::UnsafeArchive(_))),
                "{entry_type:?} should be rejected"
            );
            assert!(!dir.path.join("scrcpy").exists());
        }
    }

    #[test]
    fn rejects_special_files() {
        for entry_type in [EntryType::Fifo, EntryType::Char, EntryType::Block] {
            let encoder = GzEncoder::new(Vec::new(), Compression::default());
            let mut builder = Builder::new(encoder);
            let mut header = Header::new_gnu();
            header.set_entry_type(entry_type);
            header.set_size(0);
            header.set_mode(0o644);
            builder
                .append_data(&mut header, "root/dev", std::io::empty())
                .unwrap();
            let bytes = builder.into_inner().unwrap().finish().unwrap();

            let (_, result) = extract(bytes, &linux_policy());
            assert!(
                matches!(result, Err(CoreError::UnsafeArchive(_))),
                "{entry_type:?} should be rejected"
            );
        }
    }

    #[test]
    fn rejects_reserved_windows_names_and_trailing_dots() {
        for name in ["root/CON", "root/scrcpy.", "root/adb "] {
            let bytes = build_tar_gz(&[(name, b"evil")]);
            let (_, result) = extract(bytes, &linux_policy());
            assert!(
                matches!(result, Err(CoreError::UnsafeArchive(_))),
                "{name} should be rejected"
            );
        }
    }

    #[test]
    fn enforces_per_entry_size_and_cleans_up() {
        let bytes = build_tar_gz(&[("root/scrcpy", b"12345")]);
        let policy = ExtractPolicy {
            max_entry_size: 4,
            ..linux_policy()
        };
        let (dir, result) = extract(bytes, &policy);
        assert!(matches!(result, Err(CoreError::UnsafeArchive(_))));
        assert!(!dir.path.join("scrcpy").exists());
        assert_eq!(std::fs::read_dir(&dir.path).unwrap().count(), 0);
    }

    #[test]
    fn enforces_total_size_and_removes_partial_output() {
        let bytes = build_tar_gz(&[("root/scrcpy", b"12"), ("root/adb", b"34")]);
        let policy = ExtractPolicy {
            max_total_size: 3,
            ..linux_policy()
        };
        let (dir, result) = extract(bytes, &policy);
        assert!(matches!(result, Err(CoreError::UnsafeArchive(_))));
        assert_eq!(std::fs::read_dir(&dir.path).unwrap().count(), 0);
    }

    #[test]
    fn entry_count_limit_is_enforced() {
        let bytes = build_tar_gz(&[("root/scrcpy", b"a"), ("root/adb", b"b")]);
        let policy = ExtractPolicy {
            max_entries: 1,
            ..linux_policy()
        };
        let (_, result) = extract(bytes, &policy);
        assert!(matches!(result, Err(CoreError::UnsafeArchive(_))));
    }

    #[test]
    fn empty_archive_is_an_empty_report() {
        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let bytes = encoder.finish().unwrap();
        let (_, result) = extract(bytes, &linux_policy());
        assert_eq!(result.unwrap(), ExtractionReport::default());
    }

    #[test]
    fn truncated_gzip_maps_to_archive_error() {
        let (_, result) = extract(b"not a tarball".to_vec(), &linux_policy());
        assert!(matches!(result, Err(CoreError::Archive(_))));
    }

    #[test]
    fn existing_files_are_not_overwritten() {
        let bytes = build_tar_gz(&[("root/scrcpy", b"one")]);
        let dir = TempDir::new("existing");
        let existing = dir.path.join("scrcpy");
        std::fs::write(&existing, b"keep").unwrap();
        let result = extract_tar_gz_safe(Cursor::new(bytes), &dir.path, &linux_policy());
        assert!(result.is_err());
        assert_eq!(std::fs::read(&existing).unwrap(), b"keep");
    }

    #[cfg(unix)]
    #[test]
    fn preserves_executable_bits_but_not_setuid() {
        use std::os::unix::fs::PermissionsExt;

        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let mut builder = Builder::new(encoder);
        for (name, mode, data) in [
            ("root/scrcpy", 0o755, b"bin".as_slice()),
            ("root/LICENSE", 0o644, b"license".as_slice()),
            ("root/adb", 0o4755, b"adb".as_slice()),
        ] {
            let mut header = Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(mode);
            header.set_mtime(0);
            builder.append_data(&mut header, name, data).unwrap();
        }
        let bytes = builder.into_inner().unwrap().finish().unwrap();

        let dir = TempDir::new("modes");
        extract_tar_gz_safe(Cursor::new(bytes), &dir.path, &linux_policy()).unwrap();
        let mode = |name: &str| {
            std::fs::metadata(dir.path.join(name))
                .unwrap()
                .permissions()
                .mode()
                & 0o777
        };
        assert_eq!(mode("scrcpy"), 0o755);
        assert_eq!(mode("LICENSE"), 0o644);
        assert_eq!(mode("adb"), 0o755, "setuid must be stripped");
        assert_eq!(safe_file_mode(0o7777), 0o777);
    }

    #[test]
    fn non_utf8_names_are_rejected() {
        let bytes = raw_name_tar_gz(b"root/\xff\xfe", b"evil");
        let (_, result) = extract(bytes, &linux_policy());
        assert!(matches!(result, Err(CoreError::UnsafeArchive(_))));
    }

    #[test]
    fn root_detection_ignores_non_whitelisted_entries() {
        let bytes = build_tar_gz(&[
            ("README.md", b"readme"),
            ("root/scrcpy", b"bin"),
            ("root/scrcpy.1", b"man"),
        ]);
        let (dir, result) = extract(bytes, &linux_policy());
        let report = result.unwrap();
        assert_eq!(report.files.len(), 1);
        assert!(dir.path.join("scrcpy").is_file());
        assert!(!dir.path.join("root").exists());
    }
}
