//! Error text classification and (later) diagnostics report assembly.

pub mod classify;

pub use classify::{
    ClassifiedError, ErrorCategory, ErrorCode, UserAction, classify_error, classify_launch_failure,
};
