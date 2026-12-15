//! The backend boundary.
//!
//! The UI never touches `std::process`, adb or scrcpy: it sends a [`Command`]
//! and reduces the [`AppEvent`]s that come back. [`FakeBackend`] answers
//! synchronously with demo data; [`crate::real_backend::RealBackend`] queues
//! the command for the supervisor thread and wakes the app with the [`Waker`]
//! handed to [`Backend::set_waker`] (scheme §4.2/§4.3).
//!
//! Swapping the backend is therefore one line in `main.rs`; nothing in
//! `state.rs` or `view/` knows which implementation is installed.

use std::time::Instant;

use cpui::Waker;
use scrcpy_desk_core::adb::PairStatus;

use crate::state::{
    AppEvent, CameraOption, DeviceKey, Draft, LogLevel, LogLine, PairCode, WirelessEndpoint,
};

/// What the UI asks the backend to do. Must be non-blocking: the fake backend
/// finishes immediately, the real one only queues work for its supervisor.
#[derive(Clone, Debug)]
pub enum Command {
    Start {
        key: DeviceKey,
        generation: u64,
        draft: Draft,
    },
    Stop {
        key: DeviceKey,
        generation: u64,
    },
    SetRecording {
        key: DeviceKey,
        generation: u64,
        on: bool,
        path: String,
    },
    Screenshot {
        key: DeviceKey,
    },
    /// Bring the mirror window of `key` to the front (the live page's button;
    /// the global hotkey takes the same path through `DeskApp`).
    ///
    /// Handled synchronously in `DeskApp::ui` via [`Backend::recenter`]: the
    /// answer (a pid-table lookup plus a Win32 move) is needed right away for
    /// the log line and toast, so this command never reaches a backend's
    /// `execute`. The arms there exist only for exhaustiveness and decline
    /// honestly instead of pretending to move a window.
    Recenter {
        key: DeviceKey,
    },
    /// `scrcpy --list-cameras -s <serial>` for the camera-mode picker
    /// (scheme §6 Phase 3). One request per device selection; an empty answer
    /// means the device could not be listed and the view keeps its presets.
    ListCameras {
        key: DeviceKey,
    },
    CopyArgs {
        key: DeviceKey,
    },
    RestartApply {
        key: DeviceKey,
        generation: u64,
        draft: Draft,
    },
    Refresh,
    /// Pair over Wi-Fi (scheme §3.4). The code lives only in this command until
    /// the supervisor writes it to `adb`'s stdin; [`PairCode`]'s `Debug` is
    /// redacted, and the code is never logged, reported or persisted.
    Pair {
        endpoint: String,
        code: PairCode,
    },
    /// `adb connect` one saved endpoint (sidebar click).
    WirelessConnect {
        endpoint: String,
    },
    /// `adb disconnect` one endpoint that was just forgotten (scheme §3.4).
    ///
    /// Sent together with the row removal: the endpoint is already gone from
    /// the UI, so the supervisor treats this as best effort and only logs the
    /// result.
    WirelessDisconnect {
        endpoint: String,
    },
    /// The app's saved wireless snapshot, pushed on startup and after every
    /// endpoint change (pairing, forget). The supervisor's reconnect loop is
    /// driven by this list, not by the UI's runtime link states.
    SetWirelessEndpoints {
        endpoints: Vec<WirelessEndpoint>,
    },
    /// Reveal `path`'s folder (a toast's "Open folder" button).
    OpenFolder {
        path: String,
    },
    CopyReport,
    RestartAdb,
    /// Re-run tool discovery with the Settings paths as they stand now, so
    /// editing them takes effect without a restart. The settings file
    /// remains the source at the next launch; this only re-points the
    /// live supervisor (and re-probes the versions it reports).
    RediscoverTools {
        scrcpy_path: String,
        adb_path: String,
    },
    OpenLogDirectory,
    /// Manual app-update check (Diagnostics). The channel slug comes from
    /// `SCRCPY_DESK_UPDATE_REPO` (`owner/repo`); unset means unavailable.
    CheckUpdate,
}

/// The replaceable backend contract.
pub trait Backend {
    /// Status-bar label, e.g. "Demo backend".
    fn name(&self) -> &'static str;

    /// Runs `command` without blocking and returns everything that already
    /// happened. A real backend returns an empty vector and posts events that
    /// [`Backend::drain`] picks up later.
    fn execute(&mut self, command: Command) -> Vec<AppEvent>;

    /// Returns the events posted by the worker since the last frame.
    fn drain(&mut self) -> Vec<AppEvent> {
        Vec::new()
    }

    /// The real backend hands this to its supervisor so a worker thread can
    /// request a frame; the fake backend has nothing to wake.
    fn set_waker(&mut self, waker: Waker) {
        let _ = waker;
    }

    /// Moves the mirror window of `key` back to the centre of its screen
    /// (the global accelerator, scheme §4.4).
    ///
    /// Returns whether the request was handled. The default declines (the
    /// fake backend); the real supervisor overrides this with its pid table
    /// plus `win32::recenter_window_for_pid`. `DeskApp` turns a decline into
    /// a console line instead of silently doing nothing.
    fn recenter(&mut self, _key: &DeviceKey) -> bool {
        false
    }

    /// Stops every child process. Called from `DeskApp::drop` / `shutdown`;
    /// the fake backend has nothing to clean up.
    fn shutdown(&mut self) {}
}

/// A deterministic, in-memory backend for the UI skeleton.
pub struct FakeBackend {
    /// Wall-clock seconds since midnight of the first demo line (14:32:01).
    clock: u32,
    /// The last endpoint snapshot pushed by the app; only logged on change.
    wireless: Vec<WirelessEndpoint>,
}

impl Default for FakeBackend {
    fn default() -> Self {
        FakeBackend {
            clock: 14 * 3600 + 32 * 60 + 1,
            wireless: Vec::new(),
        }
    }
}

impl FakeBackend {
    pub fn new() -> FakeBackend {
        FakeBackend::default()
    }

    /// Advances the demo clock by one second and formats it.
    fn stamp(&mut self) -> String {
        self.clock += 1;
        let seconds = self.clock % (24 * 3600);
        format!(
            "{:02}:{:02}:{:02}",
            seconds / 3600,
            (seconds / 60) % 60,
            seconds % 60
        )
    }

    fn log(&mut self, level: LogLevel, source: &'static str, text: impl Into<String>) -> AppEvent {
        let at = self.stamp();
        AppEvent::Log(LogLine::new(at, level, source, text.into()))
    }
}

impl Backend for FakeBackend {
    fn name(&self) -> &'static str {
        "Demo backend"
    }

    fn execute(&mut self, command: Command) -> Vec<AppEvent> {
        let mut events = Vec::new();
        match command {
            Command::Start {
                key,
                generation,
                draft,
            } => {
                events.push(self.log(
                    LogLevel::Info,
                    "scrcpy",
                    format!("Starting scrcpy for {} (demo)", key.0),
                ));
                events.push(self.log(
                    LogLevel::Info,
                    "scrcpy",
                    format!(
                        "Video: {} / {} / {}",
                        draft.codec.label(),
                        draft.fps.label(),
                        draft.bitrate.label()
                    ),
                ));
                events.push(self.log(
                    LogLevel::Info,
                    "scrcpy",
                    "Renderer: direct3d11 · window: standalone",
                ));
                events.push(AppEvent::Started {
                    key,
                    generation,
                    at: Instant::now(),
                });
            }
            Command::Stop { key, generation } => {
                events.push(self.log(
                    LogLevel::Info,
                    "desk",
                    format!(
                        "Stop requested for {} (graceful WM_CLOSE in the real backend)",
                        key.0
                    ),
                ));
                events.push(AppEvent::Stopped { key, generation });
            }
            Command::SetRecording {
                key,
                generation,
                on,
                path,
            } => {
                let message = if on {
                    format!("Recording started → {path} (demo)")
                } else {
                    String::from("Recording stopped; file kept (demo)")
                };
                events.push(self.log(LogLevel::Info, "recorder", message));
                events.push(AppEvent::Recording {
                    key,
                    generation,
                    on,
                });
            }
            Command::Screenshot { key } => {
                events.push(self.log(
                    LogLevel::Info,
                    "desk",
                    format!(
                        "Screenshot for {} is simulated; the real backend captures through adb",
                        key.0
                    ),
                ));
                // The button stays busy until an answer lands, so the demo
                // answers the way a finished capture would.
                let path = format!("{}-demo.png", key.0);
                events.push(AppEvent::ScreenshotSaved { key, path });
            }
            Command::Recenter { key } => {
                // Unreachable through `DeskApp` (it answers recenter on the UI
                // thread and declines via `Backend::recenter`); if a caller
                // ever forwards it here, say so instead of lying.
                events.push(self.log(
                    LogLevel::Warn,
                    "desk",
                    format!(
                        "Recenter for {} is handled on the UI thread; the demo backend has no window to bring to front",
                        key.0
                    ),
                ));
            }
            Command::OpenFolder { path } => {
                events.push(self.log(
                    LogLevel::Info,
                    "desk",
                    format!("Opening the folder of {path} (demo)"),
                ));
            }
            Command::ListCameras { key } => {
                events.push(self.log(
                    LogLevel::Info,
                    "scrcpy",
                    format!("scrcpy --list-cameras -s {} → 2 cameras (demo)", key.0),
                ));
                events.push(AppEvent::CamerasListed {
                    key,
                    cameras: vec![
                        CameraOption {
                            id: 0,
                            facing: String::from("back"),
                            size: String::from("4096x3072"),
                        },
                        CameraOption {
                            id: 1,
                            facing: String::from("front"),
                            size: String::from("1920x1080"),
                        },
                    ],
                });
            }
            Command::CopyArgs { key } => {
                events.push(self.log(
                    LogLevel::Info,
                    "desk",
                    format!("scrcpy arguments for {} copied (demo)", key.0),
                ));
            }
            Command::RestartApply {
                key,
                generation,
                draft,
            } => {
                events.push(self.log(
                    LogLevel::Warn,
                    "desk",
                    format!(
                        "Restart and apply for {} at generation {generation} ({}) is a demo action",
                        key.0,
                        draft.codec.label()
                    ),
                ));
            }
            Command::Refresh => {
                events.push(self.log(
                    LogLevel::Info,
                    "adb",
                    "Device list refreshed (demo data stays)",
                ));
            }
            Command::Pair { endpoint, code: _ } => {
                // The code is intentionally never formatted: demo pairing does
                // not pretend to check it.
                events.push(self.log(
                    LogLevel::Info,
                    "adb",
                    format!("Pairing with {endpoint} is simulated in the demo"),
                ));
                events.push(AppEvent::PairFinished {
                    endpoint: endpoint.clone(),
                    status: PairStatus::Paired,
                    message: String::from("demo pairing accepted"),
                });
                // The demo has no adb, so the debug-port lookup ends here; the
                // dialog says so instead of waiting forever.
                events.push(AppEvent::WirelessTarget {
                    endpoint,
                    target: None,
                });
            }
            Command::WirelessConnect { endpoint } => {
                events.push(self.log(
                    LogLevel::Info,
                    "adb",
                    format!("adb connect {endpoint} (demo)"),
                ));
                events.push(AppEvent::WirelessLink {
                    endpoint,
                    link: crate::state::WirelessLink::Connected,
                });
            }
            Command::SetWirelessEndpoints { endpoints } => {
                if self.wireless != endpoints {
                    events.push(self.log(
                        LogLevel::Debug,
                        "wireless",
                        format!("{} saved endpoint(s) (demo)", endpoints.len()),
                    ));
                    self.wireless = endpoints;
                }
            }
            Command::WirelessDisconnect { endpoint } => {
                events.push(self.log(
                    LogLevel::Info,
                    "adb",
                    format!("adb disconnect {endpoint} (demo)"),
                ));
            }
            Command::CopyReport => {
                events.push(self.log(LogLevel::Info, "desk", "Diagnostics report copied"));
            }
            Command::CheckUpdate => {
                events.push(self.log(
                    LogLevel::Info,
                    "desk",
                    "Update check: demo backend reports up to date",
                ));
                events.push(AppEvent::UpdateChecked(
                    crate::state::UpdateStatus::UpToDate {
                        version: env!("CARGO_PKG_VERSION").to_string(),
                    },
                ));
            }
            Command::RestartAdb => {
                events.push(self.log(
                    LogLevel::Warn,
                    "desk",
                    "Restarting adb belongs to the real supervisor; skipped in the demo",
                ));
                events.push(AppEvent::AdbRestarted {
                    ok: true,
                    detail: String::new(),
                });
            }
            Command::RediscoverTools { .. } => {
                events.push(self.log(
                    LogLevel::Info,
                    "desk",
                    "Tool rediscovery belongs to the real supervisor; skipped in the demo",
                ));
            }
            Command::OpenLogDirectory => {
                events.push(self.log(
                    LogLevel::Warn,
                    "desk",
                    "Opening the log folder is not wired yet",
                ));
            }
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{DeskState, apply};

    #[test]
    fn start_answers_with_a_log_then_started_for_the_same_generation() {
        let mut backend = FakeBackend::new();
        let key = DeviceKey("PX7DEMO01".into());
        let events = backend.execute(Command::Start {
            key: key.clone(),
            generation: 7,
            draft: Draft::default(),
        });

        let logs = events
            .iter()
            .filter(|event| matches!(event, AppEvent::Log(_)))
            .count();
        assert!(logs >= 1);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, AppEvent::Started { generation: 7, .. }))
        );
    }

    #[test]
    fn start_event_drives_the_reducer_to_running() {
        let now = Instant::now();
        let mut state = DeskState::demo(now);
        let key = DeviceKey("PX7DEMO01".into());
        let generation = match state.request_start(&key, now).expect("start command") {
            Command::Start { generation, .. } => generation,
            other => panic!("expected start, got {other:?}"),
        };
        let mut backend = FakeBackend::new();
        for event in backend.execute(Command::Start {
            key: key.clone(),
            generation,
            draft: Draft::default(),
        }) {
            apply(&mut state, event);
        }
        assert!(state.device(&key).unwrap().is_running());
    }

    #[test]
    fn stop_answers_with_stopped_for_the_same_generation() {
        let mut backend = FakeBackend::new();
        let key = DeviceKey("PIXEL8PRO".into());
        let events = backend.execute(Command::Stop {
            key: key.clone(),
            generation: 4,
        });
        assert!(
            events
                .iter()
                .any(|event| matches!(event, AppEvent::Stopped { generation: 4, .. }))
        );
    }

    /// The pairing code is never printed: `Command` derives `Debug`, so the
    /// redaction lives in [`PairCode`]'s own `Debug`.
    #[test]
    fn a_pair_command_never_prints_its_code() {
        let command = Command::Pair {
            endpoint: String::from("192.168.1.42:37123"),
            code: PairCode::new("123456"),
        };
        let debug = format!("{command:?}");
        assert!(debug.contains("192.168.1.42:37123"), "{debug}");
        assert!(!debug.contains("123456"), "{debug}");
        assert!(debug.contains("redacted"), "{debug}");
    }

    /// The demo backend answers a connect with a link state so the sidebar can
    /// be exercised without adb.
    #[test]
    fn the_demo_connect_updates_the_saved_endpoint() {
        let mut backend = FakeBackend::new();
        let endpoint = String::from("192.168.1.42:39555");
        let events = backend.execute(Command::WirelessConnect {
            endpoint: endpoint.clone(),
        });
        assert!(
            events.iter().any(|event| matches!(
                event,
                AppEvent::WirelessLink { endpoint: known, link: crate::state::WirelessLink::Connected }
                    if known == &endpoint
            )),
            "{events:?}"
        );
    }

    /// The demo backend has no window to move: `recenter` declines (so
    /// `DeskApp` shows the honest failure toast) and a forwarded command
    /// logs a warning instead of pretending.
    #[test]
    fn the_demo_recenter_declines_instead_of_pretending() {
        let mut backend = FakeBackend::new();
        let key = DeviceKey("PIXEL8PRO".into());
        assert!(!backend.recenter(&key));
        let events = backend.execute(Command::Recenter { key: key.clone() });
        assert!(
            events.iter().any(|event| matches!(
                event,
                AppEvent::Log(line)
                    if line.level == LogLevel::Warn
                        && line.text.contains("demo backend")
                        && line.text.contains(key.0.as_str())
            )),
            "{events:?}"
        );
    }

    /// "Forget" also sends a disconnect; the demo backend logs the argv it
    /// would run instead of touching adb.
    #[test]
    fn the_demo_disconnect_logs_the_command() {
        let mut backend = FakeBackend::new();
        let endpoint = String::from("192.168.1.42:39555");
        let events = backend.execute(Command::WirelessDisconnect {
            endpoint: endpoint.clone(),
        });
        assert!(
            events.iter().any(|event| matches!(
                event,
                AppEvent::Log(line)
                    if line.text.contains("adb disconnect")
                        && line.text.contains(endpoint.as_str())
            )),
            "{events:?}"
        );
    }
}
