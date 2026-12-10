//! Pure, per-device generation guard and session state machine.
//!
//! This mirrors the actor rules from the design document without owning a
//! process:
//!
//! - One `generation` per device. Every start and every stop bumps it.
//! - Every event carries the generation it belongs to. Events from an older
//!   generation are discarded, so a stop event that arrives after a newer start
//!   cannot mark the new session as stopped.
//! - The state machine is the single place where phases change. Duplicate stop
//!   or exit notifications are idempotent.
//!
//! The real supervisor maps its process events into these values; the UI can
//! unit-test the whole race matrix without spawning anything.

use std::collections::BTreeMap;

use crate::diagnostics::ClassifiedError;
use crate::scrcpy::exit::ExitOutcome;

/// The lifecycle phase of one device's session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SessionPhase {
    /// No process; a start is allowed.
    Ready,
    /// A start was accepted and the process is being spawned/observed.
    Starting,
    /// The observation window passed; the session is considered running.
    Running,
    /// A stop was accepted; waiting for the process to finish.
    Stopping,
}

impl SessionPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Stopping => "stopping",
        }
    }

    /// Whether a process might exist (start/stop must be rejected or serialised).
    pub fn is_active(self) -> bool {
        !matches!(self, Self::Ready)
    }

    /// Whether the Start button should be enabled.
    pub fn can_start(self) -> bool {
        matches!(self, Self::Ready)
    }

    /// Whether the Stop button should be enabled.
    pub fn can_stop(self) -> bool {
        matches!(self, Self::Starting | Self::Running)
    }

    pub fn message_key(self) -> &'static str {
        match self {
            Self::Ready => "session.phase.ready",
            Self::Starting => "session.phase.starting",
            Self::Running => "session.phase.running",
            Self::Stopping => "session.phase.stopping",
        }
    }
}

/// The authoritative state kept per device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceSession {
    pub serial: String,
    pub generation: u64,
    pub phase: SessionPhase,
    /// Set by the most recent exit; cleared by the next start.
    pub last_exit: Option<ExitOutcome>,
    /// Set by a start/stop failure; cleared by the next start.
    pub last_error: Option<ClassifiedError>,
}

impl DeviceSession {
    fn new(serial: impl Into<String>) -> Self {
        Self {
            serial: serial.into(),
            generation: 0,
            phase: SessionPhase::Ready,
            last_exit: None,
            last_error: None,
        }
    }
}

/// Why a start/stop command was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Busy {
    pub phase: SessionPhase,
}

/// Result of a start request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartOutcome {
    /// Accepted; the caller must tag every event with this generation.
    Accepted { generation: u64 },
    /// A session already exists for this device; nothing changed.
    Rejected(Busy),
}

/// Result of a stop request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopOutcome {
    /// Accepted; the caller must use this generation for the stop result.
    Accepted { generation: u64 },
    /// No session, or a stop is already in progress.
    Rejected(Busy),
}

/// A supervisor event for one device.
///
/// Construct with [`SessionEvent::new`] so the generation is explicit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEvent {
    pub serial: String,
    pub generation: u64,
    pub kind: SessionEventKind,
}

impl SessionEvent {
    pub fn new(serial: impl Into<String>, generation: u64, kind: SessionEventKind) -> Self {
        Self {
            serial: serial.into(),
            generation,
            kind,
        }
    }
}

/// What happened to the child process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEventKind {
    /// The process was spawned (still inside the observation window).
    Spawned,
    /// The 1.2 s observation window passed without an exit/fatal log.
    Running,
    /// The process exited naturally or was killed.
    Exited { code: Option<i32> },
    /// Spawning or the startup probe failed.
    StartFailed { error: ClassifiedError },
    /// The stop path finished (graceful signal, Job kill or timeout).
    StopFinished,
    /// The stop path could not finish (timeout/force-kill failure).
    StopFailed { error: ClassifiedError },
}

/// Result of applying one event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyResult {
    Applied {
        from: SessionPhase,
        to: SessionPhase,
    },
    /// Event generation is older/newer than the device's current generation.
    IgnoredStale { current_generation: u64 },
    /// The event belongs to this generation but not this phase.
    IgnoredPhase { phase: SessionPhase },
    /// No device with this serial has ever been started.
    UnknownDevice,
}

/// The full pure session table.
///
/// The supervisor owns one of these. It is not internally synchronised; the
/// actor serialises access, which is what makes the ordering guarantees hold.
#[derive(Debug, Clone, Default)]
pub struct SessionBook {
    devices: BTreeMap<String, DeviceSession>,
    stale_events: u64,
}

impl SessionBook {
    pub fn new() -> Self {
        Self::default()
    }

    /// Requests a start and bumps the device generation when accepted.
    pub fn start(&mut self, serial: &str) -> StartOutcome {
        let session = self
            .devices
            .entry(serial.to_string())
            .or_insert_with(|| DeviceSession::new(serial));
        if !session.phase.can_start() {
            return StartOutcome::Rejected(Busy {
                phase: session.phase,
            });
        }
        session.generation = session.generation.saturating_add(1);
        session.phase = SessionPhase::Starting;
        session.last_exit = None;
        session.last_error = None;
        StartOutcome::Accepted {
            generation: session.generation,
        }
    }

    /// Requests a stop, bumps the generation and enters `Stopping` when
    /// accepted.
    ///
    /// The generation bump is the core race fix: the old process still emits
    /// events tagged with the start generation, and those are now stale.
    pub fn stop(&mut self, serial: &str) -> StopOutcome {
        let Some(session) = self.devices.get_mut(serial) else {
            return StopOutcome::Rejected(Busy {
                phase: SessionPhase::Ready,
            });
        };
        if !session.phase.can_stop() {
            return StopOutcome::Rejected(Busy {
                phase: session.phase,
            });
        }
        session.generation = session.generation.saturating_add(1);
        session.phase = SessionPhase::Stopping;
        StopOutcome::Accepted {
            generation: session.generation,
        }
    }

    /// Applies one supervisor event.
    pub fn apply(&mut self, event: SessionEvent) -> ApplyResult {
        let Some(session) = self.devices.get_mut(&event.serial) else {
            return ApplyResult::UnknownDevice;
        };
        if event.generation != session.generation {
            self.stale_events = self.stale_events.saturating_add(1);
            return ApplyResult::IgnoredStale {
                current_generation: session.generation,
            };
        }

        let from = session.phase;
        match event.kind {
            SessionEventKind::Spawned => {
                if from != SessionPhase::Starting {
                    return ApplyResult::IgnoredPhase { phase: from };
                }
                // Still Starting: the observation window has not passed.
                ApplyResult::Applied {
                    from,
                    to: session.phase,
                }
            }
            SessionEventKind::Running => {
                if from != SessionPhase::Starting {
                    return ApplyResult::IgnoredPhase { phase: from };
                }
                session.phase = SessionPhase::Running;
                ApplyResult::Applied {
                    from,
                    to: session.phase,
                }
            }
            SessionEventKind::Exited { code } => {
                let outcome = ExitOutcome::from_code(code);
                match from {
                    SessionPhase::Starting | SessionPhase::Running => {
                        session.phase = SessionPhase::Ready;
                        session.last_exit = Some(outcome);
                        ApplyResult::Applied {
                            from,
                            to: session.phase,
                        }
                    }
                    SessionPhase::Stopping => {
                        session.phase = SessionPhase::Ready;
                        session.last_exit = Some(outcome);
                        ApplyResult::Applied {
                            from,
                            to: session.phase,
                        }
                    }
                    SessionPhase::Ready => ApplyResult::IgnoredPhase { phase: from },
                }
            }
            SessionEventKind::StartFailed { error } => {
                if from != SessionPhase::Starting {
                    return ApplyResult::IgnoredPhase { phase: from };
                }
                session.phase = SessionPhase::Ready;
                session.last_error = Some(error);
                ApplyResult::Applied {
                    from,
                    to: session.phase,
                }
            }
            SessionEventKind::StopFinished => match from {
                SessionPhase::Stopping => {
                    session.phase = SessionPhase::Ready;
                    ApplyResult::Applied {
                        from,
                        to: session.phase,
                    }
                }
                _ => ApplyResult::IgnoredPhase { phase: from },
            },
            SessionEventKind::StopFailed { error } => {
                if from != SessionPhase::Stopping {
                    return ApplyResult::IgnoredPhase { phase: from };
                }
                session.phase = SessionPhase::Ready;
                session.last_error = Some(error);
                ApplyResult::Applied {
                    from,
                    to: session.phase,
                }
            }
        }
    }

    pub fn session(&self, serial: &str) -> Option<&DeviceSession> {
        self.devices.get(serial)
    }

    pub fn phase(&self, serial: &str) -> Option<SessionPhase> {
        self.session(serial).map(|session| session.phase)
    }

    pub fn generation(&self, serial: &str) -> Option<u64> {
        self.session(serial).map(|session| session.generation)
    }

    /// All devices with a live or stopping session.
    pub fn active(&self) -> impl Iterator<Item = &DeviceSession> {
        self.devices
            .values()
            .filter(|session| session.phase.is_active())
    }

    pub fn active_count(&self) -> usize {
        self.active().count()
    }

    pub fn all(&self) -> impl Iterator<Item = &DeviceSession> {
        self.devices.values()
    }

    /// Number of events discarded because their generation was stale.
    pub fn stale_events(&self) -> u64 {
        self.stale_events
    }

    /// Whether a new start can be accepted for this device.
    pub fn can_start(&self, serial: &str) -> bool {
        self.phase(serial).is_none_or(SessionPhase::can_start)
    }

    /// Forces a device back to `Ready` (used after a supervisor restart, when
    /// no process can exist any more). Bumps the generation so every in-flight
    /// event becomes stale.
    pub fn recover(&mut self, serial: &str) {
        let session = self
            .devices
            .entry(serial.to_string())
            .or_insert_with(|| DeviceSession::new(serial));
        session.generation = session.generation.saturating_add(1);
        session.phase = SessionPhase::Ready;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEVICE: &str = "ZY22MGW35T";

    fn error(code: &str) -> ClassifiedError {
        crate::diagnostics::classify_error(code)
    }

    fn start_running(book: &mut SessionBook) -> u64 {
        let StartOutcome::Accepted { generation } = book.start(DEVICE) else {
            panic!("start should be accepted");
        };
        book.apply(SessionEvent::new(
            DEVICE,
            generation,
            SessionEventKind::Spawned,
        ));
        book.apply(SessionEvent::new(
            DEVICE,
            generation,
            SessionEventKind::Running,
        ));
        generation
    }

    #[test]
    fn start_bumps_generation_and_enters_starting() {
        let mut book = SessionBook::new();
        assert!(book.can_start(DEVICE));
        let StartOutcome::Accepted { generation } = book.start(DEVICE) else {
            panic!("start should be accepted");
        };
        assert_eq!(generation, 1);
        assert_eq!(book.phase(DEVICE), Some(SessionPhase::Starting));
        assert!(book.active_count() == 1);
    }

    #[test]
    fn double_start_is_rejected_without_bumping() {
        let mut book = SessionBook::new();
        let StartOutcome::Accepted { generation } = book.start(DEVICE) else {
            panic!();
        };
        let rejected = book.start(DEVICE);
        assert_eq!(
            rejected,
            StartOutcome::Rejected(Busy {
                phase: SessionPhase::Starting
            })
        );
        assert_eq!(book.generation(DEVICE), Some(generation));
    }

    #[test]
    fn start_after_stop_gets_a_new_generation() {
        let mut book = SessionBook::new();
        let first = start_running(&mut book);
        let StopOutcome::Accepted { generation } = book.stop(DEVICE) else {
            panic!();
        };
        assert!(generation > first);
        book.apply(SessionEvent::new(
            DEVICE,
            generation,
            SessionEventKind::StopFinished,
        ));
        let StartOutcome::Accepted { generation: second } = book.start(DEVICE) else {
            panic!();
        };
        assert!(second > generation);
    }

    #[test]
    fn spawned_and_running_transition_only_from_starting() {
        let mut book = SessionBook::new();
        let StartOutcome::Accepted { generation } = book.start(DEVICE) else {
            panic!();
        };
        assert_eq!(
            book.apply(SessionEvent::new(
                DEVICE,
                generation,
                SessionEventKind::Spawned
            )),
            ApplyResult::Applied {
                from: SessionPhase::Starting,
                to: SessionPhase::Starting
            }
        );
        assert_eq!(
            book.apply(SessionEvent::new(
                DEVICE,
                generation,
                SessionEventKind::Running
            )),
            ApplyResult::Applied {
                from: SessionPhase::Starting,
                to: SessionPhase::Running
            }
        );
        assert_eq!(book.phase(DEVICE), Some(SessionPhase::Running));
        assert_eq!(
            book.apply(SessionEvent::new(
                DEVICE,
                generation,
                SessionEventKind::Running
            )),
            ApplyResult::IgnoredPhase {
                phase: SessionPhase::Running
            }
        );
    }

    #[test]
    fn stop_from_running_bumps_generation_and_waits() {
        let mut book = SessionBook::new();
        let running_generation = start_running(&mut book);
        let StopOutcome::Accepted { generation } = book.stop(DEVICE) else {
            panic!();
        };
        assert_eq!(generation, running_generation + 1);
        assert_eq!(book.phase(DEVICE), Some(SessionPhase::Stopping));
        assert!(!book.phase(DEVICE).unwrap().can_stop());

        let result = book.apply(SessionEvent::new(
            DEVICE,
            generation,
            SessionEventKind::StopFinished,
        ));
        assert_eq!(
            result,
            ApplyResult::Applied {
                from: SessionPhase::Stopping,
                to: SessionPhase::Ready
            }
        );
        assert_eq!(book.phase(DEVICE), Some(SessionPhase::Ready));
    }

    #[test]
    fn stale_exit_from_the_old_generation_is_discarded() {
        let mut book = SessionBook::new();
        let old_generation = start_running(&mut book);
        let StopOutcome::Accepted {
            generation: stop_generation,
        } = book.stop(DEVICE)
        else {
            panic!();
        };
        assert_eq!(stop_generation, old_generation + 1);

        // The old process exits after the stop request; its event still carries
        // the start generation and must not finish the stop path a second time.
        let result = book.apply(SessionEvent::new(
            DEVICE,
            old_generation,
            SessionEventKind::Exited { code: Some(0) },
        ));
        assert_eq!(
            result,
            ApplyResult::IgnoredStale {
                current_generation: stop_generation
            }
        );
        assert_eq!(book.phase(DEVICE), Some(SessionPhase::Stopping));
        assert_eq!(book.stale_events(), 1);

        let result = book.apply(SessionEvent::new(
            DEVICE,
            stop_generation,
            SessionEventKind::StopFinished,
        ));
        assert_eq!(
            result,
            ApplyResult::Applied {
                from: SessionPhase::Stopping,
                to: SessionPhase::Ready
            }
        );
    }

    #[test]
    fn late_exit_cannot_stop_a_newer_session() {
        let mut book = SessionBook::new();
        let first = start_running(&mut book);
        let StopOutcome::Accepted {
            generation: stop_generation,
        } = book.stop(DEVICE)
        else {
            panic!();
        };
        book.apply(SessionEvent::new(
            DEVICE,
            stop_generation,
            SessionEventKind::StopFinished,
        ));
        let StartOutcome::Accepted {
            generation: second_generation,
        } = book.start(DEVICE)
        else {
            panic!();
        };
        let running = book.apply(SessionEvent::new(
            DEVICE,
            second_generation,
            SessionEventKind::Running,
        ));
        assert_eq!(
            running,
            ApplyResult::Applied {
                from: SessionPhase::Starting,
                to: SessionPhase::Running
            }
        );

        // The first session's exit arrives after the second start.
        let result = book.apply(SessionEvent::new(
            DEVICE,
            first,
            SessionEventKind::Exited { code: Some(2) },
        ));
        assert_eq!(
            result,
            ApplyResult::IgnoredStale {
                current_generation: second_generation
            }
        );
        assert_eq!(book.phase(DEVICE), Some(SessionPhase::Running));
    }

    #[test]
    fn natural_exit_finishes_running_and_records_exit() {
        let mut book = SessionBook::new();
        let generation = start_running(&mut book);
        let result = book.apply(SessionEvent::new(
            DEVICE,
            generation,
            SessionEventKind::Exited { code: Some(2) },
        ));
        assert_eq!(
            result,
            ApplyResult::Applied {
                from: SessionPhase::Running,
                to: SessionPhase::Ready
            }
        );
        let session = book.session(DEVICE).unwrap();
        assert_eq!(
            session.last_exit.unwrap().meaning,
            crate::scrcpy::exit::ExitMeaning::DeviceDisconnected
        );
    }

    #[test]
    fn exit_during_observation_window_is_recorded() {
        let mut book = SessionBook::new();
        let StartOutcome::Accepted { generation } = book.start(DEVICE) else {
            panic!();
        };
        let result = book.apply(SessionEvent::new(
            DEVICE,
            generation,
            SessionEventKind::Exited { code: Some(1) },
        ));
        assert_eq!(
            result,
            ApplyResult::Applied {
                from: SessionPhase::Starting,
                to: SessionPhase::Ready
            }
        );
        assert_eq!(
            book.session(DEVICE).unwrap().last_exit.unwrap().meaning,
            crate::scrcpy::exit::ExitMeaning::StartupFailed
        );
    }

    #[test]
    fn start_failure_records_classified_error() {
        let mut book = SessionBook::new();
        let StartOutcome::Accepted { generation } = book.start(DEVICE) else {
            panic!();
        };
        let classified = error("ERROR: Failed to initialize video encoder");
        let result = book.apply(SessionEvent::new(
            DEVICE,
            generation,
            SessionEventKind::StartFailed {
                error: classified.clone(),
            },
        ));
        assert_eq!(
            result,
            ApplyResult::Applied {
                from: SessionPhase::Starting,
                to: SessionPhase::Ready
            }
        );
        assert_eq!(book.session(DEVICE).unwrap().last_error, Some(classified));
    }

    #[test]
    fn stop_on_ready_and_double_stop_are_rejected() {
        let mut book = SessionBook::new();
        assert_eq!(
            book.stop(DEVICE),
            StopOutcome::Rejected(Busy {
                phase: SessionPhase::Ready
            })
        );

        let _generation = start_running(&mut book);
        assert!(matches!(book.stop(DEVICE), StopOutcome::Accepted { .. }));
        assert_eq!(
            book.stop(DEVICE),
            StopOutcome::Rejected(Busy {
                phase: SessionPhase::Stopping
            })
        );
    }

    #[test]
    fn stop_while_starting_is_accepted_and_invalidates_spawn() {
        let mut book = SessionBook::new();
        let StartOutcome::Accepted { generation } = book.start(DEVICE) else {
            panic!();
        };
        let StopOutcome::Accepted {
            generation: stop_generation,
        } = book.stop(DEVICE)
        else {
            panic!();
        };
        assert_eq!(stop_generation, generation + 1);
        let result = book.apply(SessionEvent::new(
            DEVICE,
            generation,
            SessionEventKind::Spawned,
        ));
        assert_eq!(
            result,
            ApplyResult::IgnoredStale {
                current_generation: stop_generation
            }
        );
    }

    #[test]
    fn stop_failure_records_the_error_and_returns_ready() {
        let mut book = SessionBook::new();
        let _generation = start_running(&mut book);
        let StopOutcome::Accepted {
            generation: stop_generation,
        } = book.stop(DEVICE)
        else {
            panic!();
        };
        let classified = error("ERROR: failed to terminate process");
        let result = book.apply(SessionEvent::new(
            DEVICE,
            stop_generation,
            SessionEventKind::StopFailed {
                error: classified.clone(),
            },
        ));
        assert_eq!(
            result,
            ApplyResult::Applied {
                from: SessionPhase::Stopping,
                to: SessionPhase::Ready
            }
        );
        assert_eq!(book.session(DEVICE).unwrap().last_error, Some(classified));
        assert_eq!(book.phase(DEVICE), Some(SessionPhase::Ready));
    }

    #[test]
    fn duplicate_stop_finished_and_exit_are_idempotent() {
        let mut book = SessionBook::new();
        let generation = start_running(&mut book);
        let StopOutcome::Accepted {
            generation: stop_generation,
        } = book.stop(DEVICE)
        else {
            panic!();
        };
        book.apply(SessionEvent::new(
            DEVICE,
            stop_generation,
            SessionEventKind::StopFinished,
        ));
        let duplicate = book.apply(SessionEvent::new(
            DEVICE,
            stop_generation,
            SessionEventKind::StopFinished,
        ));
        assert_eq!(
            duplicate,
            ApplyResult::IgnoredPhase {
                phase: SessionPhase::Ready
            }
        );
        assert_eq!(book.phase(DEVICE), Some(SessionPhase::Ready));

        // A late exit with the stop generation is also harmless.
        let late_exit = book.apply(SessionEvent::new(
            DEVICE,
            stop_generation,
            SessionEventKind::Exited { code: Some(0) },
        ));
        assert_eq!(
            late_exit,
            ApplyResult::IgnoredPhase {
                phase: SessionPhase::Ready
            }
        );
        assert!(generation < stop_generation);
    }

    #[test]
    fn events_for_unknown_devices_are_rejected() {
        let mut book = SessionBook::new();
        assert_eq!(
            book.apply(SessionEvent::new(
                "ghost",
                1,
                SessionEventKind::Exited { code: Some(0) }
            )),
            ApplyResult::UnknownDevice
        );
        assert!(book.session("ghost").is_none());
    }

    #[test]
    fn generations_are_independent_per_device() {
        let mut book = SessionBook::new();
        let a = start_running(&mut book);
        let StartOutcome::Accepted { generation: b } = book.start("SECOND") else {
            panic!();
        };
        assert_eq!(a, 1);
        assert_eq!(b, 1);
        book.stop(DEVICE);
        assert_eq!(book.phase("SECOND"), Some(SessionPhase::Starting));
        assert_eq!(book.phase(DEVICE), Some(SessionPhase::Stopping));
        assert_eq!(book.active_count(), 2);
    }

    #[test]
    fn phase_helpers_drive_buttons() {
        assert!(SessionPhase::Ready.can_start());
        assert!(!SessionPhase::Ready.can_stop());
        assert!(SessionPhase::Starting.can_stop());
        assert!(SessionPhase::Running.can_stop());
        assert!(!SessionPhase::Stopping.can_start());
        assert!(SessionPhase::Stopping.is_active());
        assert!(!SessionPhase::Ready.is_active());
    }

    #[test]
    fn recover_forces_ready_and_invalidates_inflight_events() {
        let mut book = SessionBook::new();
        let generation = start_running(&mut book);
        book.recover(DEVICE);
        assert_eq!(book.phase(DEVICE), Some(SessionPhase::Ready));
        assert!(book.generation(DEVICE).unwrap() > generation);
        let result = book.apply(SessionEvent::new(
            DEVICE,
            generation,
            SessionEventKind::Exited { code: Some(0) },
        ));
        assert!(matches!(result, ApplyResult::IgnoredStale { .. }));
    }

    #[test]
    fn start_clears_previous_error_and_exit() {
        let mut book = SessionBook::new();
        let generation = start_running(&mut book);
        book.apply(SessionEvent::new(
            DEVICE,
            generation,
            SessionEventKind::Exited { code: Some(1) },
        ));
        assert!(book.session(DEVICE).unwrap().last_exit.is_some());

        let _ = book.start(DEVICE);
        let session = book.session(DEVICE).unwrap();
        assert!(session.last_exit.is_none());
        assert!(session.last_error.is_none());
    }
}
