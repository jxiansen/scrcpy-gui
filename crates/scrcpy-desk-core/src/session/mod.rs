//! Pure session lifecycle: phases, per-device generations and event guards.
//!
//! The process/Job Object implementation belongs in the future supervisor; the
//! race rules it must obey are encoded and tested here.

pub mod state;

pub use state::{
    ApplyResult, Busy, DeviceSession, SessionBook, SessionEvent, SessionEventKind, SessionPhase,
    StartOutcome, StopOutcome,
};
