//! The core's small error type.
//!
//! User-facing error classification (adb/scrcpy text to category + action) lives
//! in [`crate::diagnostics`]; this type covers the fallible pure helpers
//! (archive extraction, checksum verification, endpoint validation).

use std::fmt;

/// Failure of a fallible core helper.
#[derive(Debug)]
pub enum CoreError {
    /// A caller-provided value is malformed or unsafe.
    InvalidInput(String),
    /// A filesystem operation failed, with the operation named for context.
    Io {
        context: &'static str,
        source: std::io::Error,
    },
    /// The archive could not be read/extracted.
    Archive(String),
    /// The archive contains an entry that violates the extraction policy.
    UnsafeArchive(String),
    /// A downloaded file does not match the expected digest.
    ChecksumMismatch { expected: String, actual: String },
    /// A network download failed (HTTP status, connection, truncated body).
    Download(String),
    /// The tools directory cannot be used as-is (for example an existing but
    /// incomplete install) and needs a manual fix.
    Install(String),
}

impl CoreError {
    pub fn io(context: &'static str, source: std::io::Error) -> Self {
        Self::Io { context, source }
    }

    /// Whether trying the same operation again can plausibly succeed (network
    /// hiccup, partially written file), as opposed to a policy rejection.
    pub fn retryable(&self) -> bool {
        match self {
            Self::InvalidInput(_) | Self::UnsafeArchive(_) | Self::Install(_) => false,
            Self::Io { .. }
            | Self::Archive(_)
            | Self::ChecksumMismatch { .. }
            | Self::Download(_) => true,
        }
    }

    /// Stable i18n key for the app's error banner.
    pub fn i18n_key(&self) -> &'static str {
        match self {
            Self::InvalidInput(_) => "error.invalid_input",
            Self::Io { .. } => "error.io",
            Self::Archive(_) => "error.archive",
            Self::UnsafeArchive(_) => "error.unsafe_archive",
            Self::ChecksumMismatch { .. } => "error.checksum",
            Self::Download(_) => "error.download",
            Self::Install(_) => "error.install",
        }
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(message) => write!(formatter, "invalid input: {message}"),
            Self::Io { context, source } => write!(formatter, "{context}: {source}"),
            Self::Archive(message) => write!(formatter, "archive error: {message}"),
            Self::UnsafeArchive(message) => write!(formatter, "unsafe archive: {message}"),
            Self::ChecksumMismatch { expected, actual } => write!(
                formatter,
                "checksum mismatch: expected {expected}, got {actual}"
            ),
            Self::Download(message) => write!(formatter, "download error: {message}"),
            Self::Install(message) => write!(formatter, "install error: {message}"),
        }
    }
}

impl std::error::Error for CoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_rejections_are_not_retryable() {
        assert!(!CoreError::InvalidInput("x".into()).retryable());
        assert!(!CoreError::UnsafeArchive("..".into()).retryable());
    }

    #[test]
    fn transient_failures_are_retryable() {
        assert!(CoreError::Archive("truncated".into()).retryable());
        assert!(
            CoreError::ChecksumMismatch {
                expected: "a".into(),
                actual: "b".into()
            }
            .retryable()
        );
        assert!(
            CoreError::io(
                "read",
                std::io::Error::from(std::io::ErrorKind::UnexpectedEof)
            )
            .retryable()
        );
        assert!(CoreError::Download("connection reset".into()).retryable());
        assert!(!CoreError::Install("incomplete install".into()).retryable());
    }

    #[test]
    fn download_errors_name_the_problem() {
        let error = CoreError::Download("https://example.invalid/x.zip: 404".into());
        assert_eq!(
            error.to_string(),
            "download error: https://example.invalid/x.zip: 404"
        );
        assert_eq!(error.i18n_key(), "error.download");

        let install = CoreError::Install("incomplete install: /tools/5.0.1/win64".into());
        assert_eq!(
            install.to_string(),
            "install error: incomplete install: /tools/5.0.1/win64"
        );
        assert_eq!(install.i18n_key(), "error.install");
    }

    #[test]
    fn messages_name_the_problem() {
        let error = CoreError::ChecksumMismatch {
            expected: "abc".into(),
            actual: "def".into(),
        };
        assert_eq!(
            error.to_string(),
            "checksum mismatch: expected abc, got def"
        );
        assert_eq!(error.i18n_key(), "error.checksum");
    }
}
