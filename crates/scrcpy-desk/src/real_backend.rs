//! The real [`Backend`]: the supervisor behind the same one-line swap the
//! skeleton promised (scheme §4.2).
//!
//! `execute` only enqueues; every process, adb call and timeout lives on the
//! supervisor thread. `drain` takes what the workers posted and `set_waker`
//! hands over CPUI's redraw hook.
//!
//! Two seams live here because the UI thread is the only side that can answer
//! them synchronously:
//!
//! - the tool paths saved in `config.toml` are read before discovery; later
//!   edits in Settings → Tool paths reach the supervisor live through
//!   `Command::RediscoverTools`, and the file stays their launch-time source;
//! - [`Backend::recenter`] reads the supervisor's pid-by-serial table and asks
//!   `win32` to move that window.

use std::time::Duration;

use cpui::Waker;

use crate::backend::{Backend, Command};
use crate::state::{AppEvent, DeviceKey};
use crate::supervisor::Supervisor;
use crate::tools::ToolOverrides;
use crate::win32;

/// Five seconds is the scheme's shutdown budget (§4.3).
pub const SHUTDOWN_BUDGET: Duration = Duration::from_secs(5);

pub struct RealBackend {
    supervisor: Supervisor,
}

impl RealBackend {
    /// Resolves the tools and starts the supervisor thread.
    ///
    /// Tool overrides come from `[tools]` in `config.toml`. Reading the file
    /// here rather than taking the paths from `DeskState` keeps `main.rs`
    /// unchanged; the read is tolerant (missing file, unreadable file, invalid
    /// TOML all mean "discover automatically").
    pub fn start() -> std::io::Result<RealBackend> {
        Self::start_with(saved_tool_overrides())
    }

    /// The same start with the settings already in hand. `main.rs` could pass
    /// `ToolOverrides::from_settings(&loaded.config.tools.scrcpy,
    /// &loaded.config.tools.adb)` here to save the second file read.
    pub fn start_with(overrides: ToolOverrides) -> std::io::Result<RealBackend> {
        let tools = overrides.discover();
        Ok(RealBackend {
            supervisor: Supervisor::start(tools, overrides)?,
        })
    }
}

/// `[tools]` from `config.toml`, read without `persist::Loaded` so discovery
/// never backs up or rewrites the file. A missing or unparsable document is
/// simply "no overrides".
fn saved_tool_overrides() -> ToolOverrides {
    let Some(path) = crate::persist::config_path() else {
        return ToolOverrides::default();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        // First run, or a writer between the remove and the rename on Windows:
        // automatic discovery is the right answer for both.
        return ToolOverrides::default();
    };
    match toml::from_str::<crate::persist::Config>(&text) {
        Ok(config) => ToolOverrides::from_settings(&config.tools.scrcpy, &config.tools.adb),
        Err(_) => ToolOverrides::default(),
    }
}

impl Backend for RealBackend {
    fn name(&self) -> &'static str {
        "Real supervisor"
    }

    fn execute(&mut self, command: Command) -> Vec<AppEvent> {
        self.supervisor.execute(command);
        // Everything the command causes arrives later through `drain`.
        Vec::new()
    }

    fn drain(&mut self) -> Vec<AppEvent> {
        self.supervisor.drain()
    }

    fn set_waker(&mut self, waker: Waker) {
        self.supervisor.set_waker(waker);
    }

    /// The pid table always holds the newest spawn of the serial, so a session
    /// that was restarted is recentred on its new window, never on the old
    /// process; a device without a live entry declines.
    ///
    /// The Win32 scan and `SetWindowPos` are two cheap user32 calls on the UI
    /// thread — no worker round trip, because the answer is a `bool` the
    /// accelerator's log line needs right away.
    fn recenter(&mut self, key: &DeviceKey) -> bool {
        let Some(session) = self.supervisor.session_pid(key) else {
            return false;
        };
        win32::recenter_window_for_pid(session.pid)
    }

    fn shutdown(&mut self) {
        self.supervisor.shutdown(SHUTDOWN_BUDGET);
    }
}
