//! Framework-agnostic domain core for Scrcpy Desk.
//!
//! This crate owns everything that can be decided without a UI or a process:
//! models, adb/scrcpy output parsing, exact argument construction, log and exit
//! semantics, error classification, the generation-guarded session state
//! machine, and the download/archive safety helpers. It has no CPUI, Tokio or
//! GUI dependency; the CPUI application layer feeds it text and timestamps and
//! turns the returned data into events.
//!
//! Module map:
//!
//! - [`model`]: `Device`, `ScrcpyConfig` and their supporting enums.
//! - [`adb`]: parsers for `adb devices -l`, `adb mdns services` and the
//!   `scrcpy --list-*` listings, plus pure adb command builders.
//! - [`scrcpy`]: argument construction, environment, logs, exit codes and
//!   `--version` / `--help` probes.
//! - [`diagnostics`]: raw error text to category + user action.
//! - [`session`]: pure per-device generation and session state machine.
//! - [`tools`]: pinned release download, checksum verification and
//!   whitelisted zip/tar.gz extraction.
//! - [`update`]: app update-channel parsing and version ordering.
//! - [`error`]: the small error type used by fallible helpers.
//!
//! The crate deliberately performs no I/O except in [`tools`], where
//! downloading and unpacking a release is the whole job.

pub mod adb;
pub mod diagnostics;
pub mod error;
pub mod model;
pub mod scrcpy;
pub mod session;
pub mod text;
pub mod tools;
pub mod update;

pub use diagnostics::{ClassifiedError, ErrorCategory, ErrorCode, UserAction};
pub use error::CoreError;
pub use model::{Device, DeviceState, ScrcpyConfig, SessionMode, Transport};
