//! Exit-code semantics for a scrcpy child process.
//!
//! The mapping is the one from the design document:
//! `0` normal, `1` startup failure, `2` device disconnected, anything else
//! unknown. `None` means the process was terminated by a signal (Unix) or the
//! platform could not report a code.

use serde::{Deserialize, Serialize};

/// The semantic meaning of a process exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExitMeaning {
    /// Exit code 0: scrcpy finished cleanly.
    Normal,
    /// Exit code 1: scrcpy could not start (argument, server or encoder error).
    StartupFailed,
    /// Exit code 2: the device disappeared.
    DeviceDisconnected,
    /// Any other code, or a signal termination.
    Unknown,
}

impl ExitMeaning {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::StartupFailed => "startup_failed",
            Self::DeviceDisconnected => "device_disconnected",
            Self::Unknown => "unknown",
        }
    }

    /// Stable i18n key for the result banner.
    pub fn i18n_key(self) -> &'static str {
        match self {
            Self::Normal => "session.exit.normal",
            Self::StartupFailed => "session.exit.startup_failed",
            Self::DeviceDisconnected => "session.exit.device_disconnected",
            Self::Unknown => "session.exit.unknown",
        }
    }

    /// Whether the exit should be surfaced as an error rather than a normal end.
    pub fn is_error(self) -> bool {
        !matches!(self, Self::Normal)
    }
}

/// A classified exit, retaining the raw code for the "copy report" path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExitOutcome {
    pub code: Option<i32>,
    pub meaning: ExitMeaning,
}

impl ExitOutcome {
    pub fn from_code(code: Option<i32>) -> Self {
        Self {
            code,
            meaning: classify_exit_code(code),
        }
    }

    pub fn is_success(self) -> bool {
        self.meaning == ExitMeaning::Normal
    }
}

/// Classifies a raw exit code.
pub fn classify_exit_code(code: Option<i32>) -> ExitMeaning {
    match code {
        Some(0) => ExitMeaning::Normal,
        Some(1) => ExitMeaning::StartupFailed,
        Some(2) => ExitMeaning::DeviceDisconnected,
        _ => ExitMeaning::Unknown,
    }
}

/// Extracts the platform exit code from a `std::process::ExitStatus`.
pub fn exit_code(status: std::process::ExitStatus) -> Option<i32> {
    status.code()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_the_documented_codes() {
        assert_eq!(classify_exit_code(Some(0)), ExitMeaning::Normal);
        assert_eq!(classify_exit_code(Some(1)), ExitMeaning::StartupFailed);
        assert_eq!(classify_exit_code(Some(2)), ExitMeaning::DeviceDisconnected);
        assert_eq!(classify_exit_code(Some(3)), ExitMeaning::Unknown);
        assert_eq!(classify_exit_code(Some(-1)), ExitMeaning::Unknown);
        assert_eq!(classify_exit_code(None), ExitMeaning::Unknown);
    }

    #[test]
    fn outcome_keeps_the_raw_code_and_success_flag() {
        let normal = ExitOutcome::from_code(Some(0));
        assert!(normal.is_success());
        assert_eq!(normal.code, Some(0));
        assert_eq!(normal.meaning.i18n_key(), "session.exit.normal");

        let disconnected = ExitOutcome::from_code(Some(2));
        assert!(!disconnected.is_success());
        assert!(disconnected.meaning.is_error());
        assert_eq!(
            disconnected.meaning.i18n_key(),
            "session.exit.device_disconnected"
        );
    }

    #[test]
    fn signal_termination_is_unknown() {
        assert_eq!(ExitOutcome::from_code(None).meaning, ExitMeaning::Unknown);
    }
}
