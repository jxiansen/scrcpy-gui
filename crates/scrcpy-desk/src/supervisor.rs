//! The real backend: one supervisor thread, two tokio workers (scheme §4.2).
//!
//! Threads and ownership:
//!
//! - the UI thread only calls [`Backend::execute`](crate::backend::Backend),
//!   which pushes a [`Command`] into an unbounded tokio channel. It never
//!   spawns, waits or reads a pipe.
//! - a dedicated thread owns a 2-worker tokio runtime. It runs one coordinator
//!   task (command routing, tool discovery, screenshots, adb restarts), one adb
//!   poll task (every 2 s) and one actor task per device.
//! - an actor serialises Start/Stop/Recording for its device, owns the child's
//!   Job Object (Windows) or process group (Unix: `setsid` at spawn, `killpg`
//!   to stop, see §4.3/§4.7) and turns process events into [`AppEvent`]s. It
//!   also publishes the child's pid in the shared [`PidTable`] (the pid-by-serial
//!   query behind the recenter accelerator) and removes that exact entry when
//!   the process exits or the session is replaced.
//!
//! Generation policy (the part that keeps the UI honest):
//!
//! - The UI mints generations (`request_start` / `request_stop` bump
//!   `device.generation` before the command is sent) and [`apply`] drops every
//!   event whose generation is not the device's current one. That makes the UI
//!   the single source of truth for generations.
//! - The actor therefore never invents a generation: every event it emits is
//!   tagged with the generation carried by the command that caused it.
//! - A stop is completed only by the exit of the process that the stop was
//!   asked for, reported with the *stop* generation. The process's own `Exited`
//!   notification carries the earlier start generation and is not reused as a
//!   stop result (scheme §4.3, problems 2 and 3). The pure rules are documented
//!   in `scrcpy-desk-core/src/session/state.rs`; the actor mirrors them instead
//!   of keeping a second generation counter that could drift from the UI's.
//! - A natural exit of a running session is projected as `Stopped` with the
//!   *start* generation (the UI is still on it), and a failed start as
//!   `StartFailed` with the start generation.

use std::collections::{HashMap, VecDeque};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc as std_mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpui::Waker;
use scrcpy_desk_core::adb::{
    self as adb_args, PairOutcome, PairRequest, PairStatus, parse_camera_list,
    parse_devices_devices_l, parse_mdns_services, parse_pair_output,
};
use scrcpy_desk_core::diagnostics::{self, ClassifiedError};
use scrcpy_desk_core::error::CoreError;
use scrcpy_desk_core::model::{
    Device as CoreDevice, DeviceState, ScrcpyConfig, SessionMode, Transport, friendly_name_command,
    friendly_name_from_getprop, is_emulator_serial, is_tcp_serial,
};
use scrcpy_desk_core::scrcpy::exit::ExitOutcome;
use scrcpy_desk_core::scrcpy::sanitize_record_component;
use scrcpy_desk_core::scrcpy::{
    LogLevel as CoreLogLevel, build_scrcpy_args, build_scrcpy_env, parse_log_line,
    suggested_record_path,
};
use scrcpy_desk_core::text::to_single_line;
use scrcpy_desk_core::tools::{
    HostPlatform, InstalledRelease, PINNED_SCRCPY_VERSION, ReleaseAsset,
};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader};
use tokio::sync::{Notify, mpsc, oneshot};
use tokio::time::sleep;

use crate::backend::Command;
use crate::state::{
    AppEvent, AudioMode, CameraOption, Connection as UiConnection, DeviceKey, Draft, Health,
    LaunchMode, LogLevel, LogLine, PairCode, ToolStatus, WirelessEndpoint, WirelessLink,
    endpoint_host,
};
use crate::tools::{self as tool_discovery, AutoDownload, ToolOverrides, Tools};
use crate::win32;

/// The start observation window (scheme §4.3): a process that survives it is
/// "running"; one that exits inside it is a start failure.
pub const OBSERVATION: Duration = Duration::from_millis(1200);
/// Device poll cadence.
pub const POLL_INTERVAL: Duration = Duration::from_secs(2);
/// Wireless debugging services change slowly; 15 s is plenty.
pub const MDNS_INTERVAL: Duration = Duration::from_secs(15);
/// One `adb pair` gets this long before its child is killed (scheme §3.4).
pub const PAIR_TIMEOUT: Duration = Duration::from_secs(30);
/// After a successful pair, how long to wait for a new `adb devices` entry.
pub const PAIR_CONNECT_WAIT: Duration = Duration::from_secs(15);
/// Delays between reconnect attempts, in order (scheme §3.4).
///
/// With [`RECONNECT_MAX_ATTEMPTS`] at five, attempts are made immediately and
/// then 1 s, 2 s, 5 s and 10 s later; the 30 s step is the documented last
/// rung and only matters if that cap is raised.
pub const RECONNECT_BACKOFF: [Duration; 5] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(30),
];
/// Attempts per outage before the loop stops until the device reappears.
pub const RECONNECT_MAX_ATTEMPTS: u8 = crate::state::RECONNECT_MAX_ATTEMPTS;
/// The reconnect decision runs this often so the 1 s backoff is honest;
/// presence comes from the 2 s adb poll, not from another adb call.
pub const WIRELESS_INTERVAL: Duration = Duration::from_secs(1);
/// Budget for one adb listing.
const ADB_TIMEOUT: Duration = Duration::from_secs(5);
/// Budget for one `adb shell getprop` friendly-name query.
const GETPROP_TIMEOUT: Duration = Duration::from_secs(2);
/// Budget for one `scrcpy --list-cameras` (scheme §6 Phase 3).
const CAMERA_LIST_TIMEOUT: Duration = Duration::from_secs(10);
/// Keep the last console lines for error classification.
const TAIL_LINES: usize = 60;
/// Critical events are unbounded; logs are bounded so a chatty device cannot
/// grow memory without limit (scheme §4.2).
const LOG_CAPACITY: usize = 4096;

// ---------------------------------------------------------------------------
// Event bus
// ---------------------------------------------------------------------------

/// The supervisor's half of the bridge: critical events, bounded logs and the
/// waker.
#[derive(Clone)]
pub struct EventBus {
    inner: Arc<BusInner>,
}

struct BusInner {
    critical: std_mpsc::Sender<AppEvent>,
    logs: mpsc::Sender<AppEvent>,
    dropped: AtomicU64,
    waker: Mutex<Option<Waker>>,
}

/// The UI thread's half of the bridge.
pub struct EventReceivers {
    critical: std_mpsc::Receiver<AppEvent>,
    logs: mpsc::Receiver<AppEvent>,
}

impl EventBus {
    fn new() -> (EventBus, EventReceivers) {
        let (critical, critical_rx) = std_mpsc::channel();
        let (logs, logs_rx) = mpsc::channel(LOG_CAPACITY);
        (
            EventBus {
                inner: Arc::new(BusInner {
                    critical,
                    logs,
                    dropped: AtomicU64::new(0),
                    waker: Mutex::new(None),
                }),
            },
            EventReceivers {
                critical: critical_rx,
                logs: logs_rx,
            },
        )
    }

    /// Posts a critical event (device list, session state) and wakes the app.
    pub fn event(&self, event: AppEvent) {
        if self.inner.critical.send(event).is_err() {
            return;
        }
        self.wake();
    }

    /// Posts one console line. Never blocks the caller and never unwakes the
    /// app forever: a full channel drops the line and counts it.
    pub fn log(&self, level: LogLevel, source: &'static str, text: impl Into<String>) {
        let line = LogLine::new(win32::local_hms(), level, source, text.into());
        if self.inner.logs.try_send(AppEvent::Log(line)).is_err() {
            self.inner.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        }
        self.wake();
    }

    pub fn set_waker(&self, waker: Waker) {
        if let Ok(mut slot) = self.inner.waker.lock() {
            *slot = Some(waker);
        }
    }

    fn wake(&self) {
        if let Ok(slot) = self.inner.waker.lock()
            && let Some(waker) = slot.as_ref()
        {
            waker.wake();
        }
    }

    fn take_dropped(&self) -> u64 {
        self.inner.dropped.swap(0, Ordering::Relaxed)
    }
}

impl EventReceivers {
    /// Everything posted since the last frame. Critical events are taken whole;
    /// logs are capped by the channel capacity.
    fn drain(&mut self, dropped: u64) -> Vec<AppEvent> {
        let mut events: Vec<AppEvent> = self.critical.try_iter().collect();
        while let Ok(event) = self.logs.try_recv() {
            events.push(event);
        }
        if dropped > 0 {
            events.push(AppEvent::Log(LogLine::new(
                win32::local_hms(),
                LogLevel::Warn,
                "desk",
                format!("{dropped} console line(s) dropped: the log channel is full"),
            )));
        }
        events
    }
}

// ---------------------------------------------------------------------------
// PID table: the pid-by-serial query the recenter accelerator reads
// ---------------------------------------------------------------------------

/// One live session as the UI thread sees it: the process the actor owns and
/// the generation the UI minted for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionPid {
    pub pid: u32,
    pub generation: u64,
}

/// `serial -> (pid, generation)` for every session an actor currently owns.
///
/// The actors are the only writers and the UI thread is the only reader, so a
/// small mutex is all this needs. Two rules keep the table honest:
///
/// - [`PidTable::register`] overwrites the slot on every successful spawn, so a
///   relaunch (recording restart or "apply") publishes the new pid at once and
///   a reader can never receive the previous process;
/// - [`PidTable::remove_if`] only removes the exact entry it was given, so a
///   late exit of a replaced process cannot erase the session that took its
///   place, and an old generation can never clear a newer one.
#[derive(Debug, Default)]
pub struct PidTable {
    entries: Mutex<HashMap<String, SessionPid>>,
}

impl PidTable {
    pub fn new() -> PidTable {
        PidTable::default()
    }

    /// Publishes `pid` for `serial`; returns the entry it replaced.
    pub fn register(&self, serial: &str, pid: u32, generation: u64) -> Option<SessionPid> {
        let entry = SessionPid { pid, generation };
        self.with(|entries| entries.insert(serial.to_string(), entry))
    }

    /// Drops the slot only when it still holds `expected`.
    pub fn remove_if(&self, serial: &str, expected: SessionPid) -> Option<SessionPid> {
        self.with(|entries| match entries.get(serial) {
            Some(entry) if *entry == expected => entries.remove(serial),
            _ => None,
        })
    }

    /// The current session of `serial`, if one is live.
    pub fn get(&self, serial: &str) -> Option<SessionPid> {
        self.with(|entries| entries.get(serial).copied())
    }

    /// Forgets everything; used on shutdown, never while a session runs.
    pub fn clear(&self) {
        self.with(HashMap::clear);
    }

    fn with<T>(&self, action: impl FnOnce(&mut HashMap<String, SessionPid>) -> T) -> T {
        match self.entries.lock() {
            Ok(mut entries) => action(&mut entries),
            // A panicking writer must not take the supervisor down with it.
            Err(poisoned) => {
                let mut entries = poisoned.into_inner();
                action(&mut entries)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Supervisor handle (UI thread)
// ---------------------------------------------------------------------------

enum SupervisorMsg {
    Command(Command),
    /// Internal: the startup tools job finished. `tools` carries the
    /// rediscovered set when an install succeeded, and is `None` when nothing
    /// changed and only the status probe needs refreshing.
    InstallFinished {
        tools: Option<Tools>,
    },
    Shutdown {
        done: std_mpsc::Sender<()>,
    },
}

/// The UI-thread handle to the background supervisor.
pub struct Supervisor {
    commands: mpsc::UnboundedSender<SupervisorMsg>,
    bus: EventBus,
    events: EventReceivers,
    /// The pid-by-serial view of every live session (recenter accelerator).
    pids: Arc<PidTable>,
    thread: Option<std::thread::JoinHandle<()>>,
    stopped: std_mpsc::Receiver<()>,
}

impl Supervisor {
    /// Starts the dedicated thread and its 2-worker runtime. Tools are resolved
    /// on the caller's thread (cheap file checks) so a missing tool is reported
    /// from the first frame on.
    ///
    /// `overrides` are the paths from the settings file; they stay in the
    /// coordinator so a rediscovery after a first-run install keeps them.
    pub fn start(tools: Tools, overrides: ToolOverrides) -> io::Result<Supervisor> {
        let (bus, events) = EventBus::new();
        let (commands, command_rx) = mpsc::unbounded_channel();
        let (stopped_tx, stopped_rx) = std_mpsc::channel();
        let thread_bus = bus.clone();
        let pids = Arc::new(PidTable::new());
        let coordinator_pids = pids.clone();
        // The install job reports back through the same channel the UI uses;
        // ordering with user commands stays FIFO, which keeps the state updates
        // in the order they happened.
        let internal = commands.clone();
        let thread = std::thread::Builder::new()
            .name(String::from("scrcpy-desk-supervisor"))
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .thread_name("scrcpy-desk-worker")
                    .enable_time()
                    .enable_io()
                    .build();
                match runtime {
                    Ok(runtime) => {
                        runtime.block_on(async move {
                            Coordinator::new(
                                thread_bus,
                                tools,
                                overrides,
                                internal,
                                coordinator_pids,
                            )
                            .run(command_rx)
                            .await;
                        });
                        // Blocking helpers (window lookup) get two seconds to
                        // finish; the session jobs die when their handles drop.
                        runtime.shutdown_timeout(Duration::from_secs(2));
                    }
                    Err(error) => {
                        eprintln!("scrcpy-desk: could not start the supervisor runtime: {error}");
                    }
                }
                let _ = stopped_tx.send(());
            })?;
        Ok(Supervisor {
            commands,
            bus,
            events,
            pids,
            thread: Some(thread),
            stopped: stopped_rx,
        })
    }

    /// The pid the actor currently owns for `key`.
    ///
    /// The slot always holds the newest spawn of that serial: a relaunch
    /// overwrites it and an exit removes it only when the generation and pid
    /// still match. A restarted session therefore yields its new pid, never the
    /// old one.
    pub fn session_pid(&self, key: &DeviceKey) -> Option<SessionPid> {
        self.pids.get(&key.0)
    }

    pub fn execute(&mut self, command: Command) {
        let _ = self.commands.send(SupervisorMsg::Command(command));
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.bus.set_waker(waker);
    }

    pub fn drain(&mut self) -> Vec<AppEvent> {
        let dropped = self.bus.take_dropped();
        self.events.drain(dropped)
    }

    /// Kills every session and stops the thread, within `budget`.
    ///
    /// The Job Objects are the real guarantee: even if the coordinator misses
    /// the deadline, dropping the runtime closes the job handles and Windows
    /// kills the trees.
    pub fn shutdown(&mut self, budget: Duration) {
        if self.thread.is_none() {
            return;
        }
        let (done_tx, done_rx) = std_mpsc::channel();
        if self
            .commands
            .send(SupervisorMsg::Shutdown { done: done_tx })
            .is_ok()
        {
            let _ = done_rx.recv_timeout(budget);
        }
        // The runtime drops right after the coordinator returns; wait briefly
        // for the thread's "finished" signal so a normal quit also joins it.
        let deadline = Instant::now() + Duration::from_millis(800);
        while Instant::now() < deadline {
            match self.stopped.recv_timeout(Duration::from_millis(50)) {
                Ok(()) => {
                    if let Some(thread) = self.thread.take() {
                        let _ = thread.join();
                    }
                    return;
                }
                Err(std_mpsc::RecvTimeoutError::Timeout) => {}
                Err(std_mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
        // Detached: the process is exiting and the job handles will close.
        self.thread.take();
    }
}

// ---------------------------------------------------------------------------
// Coordinator
// ---------------------------------------------------------------------------

struct Coordinator {
    bus: EventBus,
    tools: Tools,
    /// The settings-file tool paths, kept for every rediscovery.
    overrides: ToolOverrides,
    /// A clone of the UI channel: background jobs report back through it.
    self_tx: mpsc::UnboundedSender<SupervisorMsg>,
    /// Every live session's pid, shared with the UI thread.
    pids: Arc<PidTable>,
    actors: HashMap<DeviceKey, mpsc::UnboundedSender<SessionMsg>>,
    refresh: Arc<Notify>,
    gate: Arc<tokio::sync::Mutex<()>>,
    status: Arc<Mutex<Option<ToolStatus>>>,
    /// Ready serials from the last adb poll; `None` until one has landed.
    serials: Arc<Mutex<Option<Vec<String>>>>,
    /// The last `adb mdns services` result, shared with the pairing task.
    mdns: Arc<Mutex<MdnsSnapshot>>,
    /// The saved endpoints the app pushed last (reconnect-loop input).
    wireless: Arc<Mutex<Vec<WirelessEndpoint>>>,
    /// The device and mDNS poll loops; restarted when the tool set changes.
    polls: Vec<tokio::task::JoinHandle<()>>,
    /// The `--version` probe, replaced whenever the tools are rediscovered.
    probe: Option<tokio::task::JoinHandle<()>>,
    /// At most one automatic install per run (scheme §2.3).
    install_started: bool,
}

impl Coordinator {
    fn new(
        bus: EventBus,
        tools: Tools,
        overrides: ToolOverrides,
        self_tx: mpsc::UnboundedSender<SupervisorMsg>,
        pids: Arc<PidTable>,
    ) -> Coordinator {
        Coordinator {
            bus,
            tools,
            overrides,
            self_tx,
            pids,
            actors: HashMap::new(),
            refresh: Arc::new(Notify::new()),
            gate: Arc::new(tokio::sync::Mutex::new(())),
            status: Arc::new(Mutex::new(None)),
            serials: Arc::new(Mutex::new(None)),
            mdns: Arc::new(Mutex::new(MdnsSnapshot::default())),
            wireless: Arc::new(Mutex::new(Vec::new())),
            polls: Vec::new(),
            probe: None,
            install_started: false,
        }
    }

    async fn run(mut self, mut commands: mpsc::UnboundedReceiver<SupervisorMsg>) {
        self.bus.log(
            LogLevel::Info,
            "desk",
            "supervisor started: 2 workers, adb poll every 2 s",
        );
        for note in tool_discovery::notes(&self.tools) {
            self.bus.log(LogLevel::Info, "tools", note.to_string());
        }
        if let Some(missing) = self.tools.missing() {
            self.bus.log(LogLevel::Error, "tools", missing);
        }

        self.bootstrap_tools();
        self.spawn_polls();
        self.spawn_probe();

        while let Some(message) = commands.recv().await {
            match message {
                SupervisorMsg::Command(command) => self.handle(command).await,
                SupervisorMsg::InstallFinished { tools } => self.install_finished(tools),
                SupervisorMsg::Shutdown { done } => {
                    let mut acks = Vec::new();
                    for (_, tx) in self.actors.drain() {
                        let (ack, ack_rx) = oneshot::channel();
                        if tx.send(SessionMsg::Shutdown { ack: Some(ack) }).is_ok() {
                            acks.push(ack_rx);
                        }
                    }
                    let _ = tokio::time::timeout(Duration::from_secs(4), async {
                        for ack in acks {
                            let _ = ack.await;
                        }
                    })
                    .await;
                    // Every actor removed its own entry on the way out; this
                    // also covers an actor whose channel had already closed.
                    self.pids.clear();
                    self.bus.log(LogLevel::Info, "desk", "supervisor stopped");
                    let _ = done.send(());
                    break;
                }
            }
        }
        if let Some(probe) = self.probe.take() {
            probe.abort();
        }
        for handle in self.polls.drain(..) {
            handle.abort();
        }
    }

    /// First run (scheme §2.3): a missing scrcpy gets the pinned release.
    ///
    /// The policy runs here on cheap inputs; the blocking work — stale staging
    /// cleanup, download, SHA-256 verification, extraction and rediscovery —
    /// runs on the blocking pool. The result arrives as
    /// [`SupervisorMsg::InstallFinished`]; a failure is logged once and never
    /// retried in this run.
    fn bootstrap_tools(&mut self) {
        let platform = HostPlatform::current();
        let install_platform = if self.overrides.scrcpy.is_some() && self.tools.scrcpy.is_none() {
            // The settings point at a path that no longer works. Installing a
            // second copy into the managed root would not help: the setting
            // still shadows it, so the honest action is to say so.
            let configured = self
                .overrides
                .scrcpy
                .as_deref()
                .map(|path| path.display().to_string())
                .unwrap_or_default();
            self.bus.log(
                LogLevel::Warn,
                "tools",
                format!(
                    "the scrcpy path in Settings → Tool paths is not usable ({configured}); \
                     fix or clear it. The automatic download is skipped while a path is set"
                ),
            );
            None
        } else {
            match tool_discovery::auto_download_decision(
                self.tools.scrcpy.as_deref(),
                tool_discovery::downloads_disabled(),
                platform,
            ) {
                AutoDownload::Install => platform,
                AutoDownload::NotNeeded => None,
                // Housekeeping still runs (stale staging below); only the network
                // part is skipped.
                AutoDownload::Disabled => {
                    self.bus.log(
                        LogLevel::Info,
                        "tools",
                        "automatic scrcpy download is off (SCRCPY_DESK_NO_DOWNLOAD); \
                     install scrcpy or set SCRCPY_DESK_SCRCPY",
                    );
                    None
                }
                AutoDownload::Unsupported => {
                    self.bus.log(
                        LogLevel::Warn,
                        "tools",
                        "this platform has no official scrcpy release; install scrcpy \
                     with the system package manager and set SCRCPY_DESK_SCRCPY",
                    );
                    None
                }
            }
        };
        let Some(root) = tool_discovery::tools_root() else {
            if install_platform.is_some() {
                self.bus.log(
                    LogLevel::Error,
                    "tools",
                    "scrcpy was not found and there is no tools directory to install \
                     into; set SCRCPY_DESK_TOOLS_ROOT",
                );
            }
            return;
        };
        let root_label = root.display().to_string();
        if let Some(platform) = install_platform {
            if self.install_started {
                return;
            }
            self.install_started = true;
            let asset = ReleaseAsset::pinned(platform);
            self.bus.log(
                LogLevel::Info,
                "tools",
                format!(
                    "scrcpy {} was not found; downloading {} → {}",
                    asset.version(),
                    asset.filename(),
                    root_label
                ),
            );
            self.bus.event(AppEvent::DownloadProgress {
                text: download_progress_line(asset.filename(), 0),
            });
            self.bus.log(
                LogLevel::Info,
                "tools",
                format!(
                    "source: {} (verified against SHA256SUMS.txt before extraction)",
                    asset.url()
                ),
            );
        }

        let bus = self.bus.clone();
        let tx = self.self_tx.clone();
        // A rediscovery after an install must keep the settings paths, so the
        // job carries the same overrides the coordinator holds.
        let overrides = self.overrides.clone();
        tokio::spawn(async move {
            // The blocking job reports download progress itself; a separate
            // clone keeps `bus` for the log lines below.
            let progress_bus = bus.clone();
            let job = tokio::task::spawn_blocking(move || {
                let staging = tool_discovery::clean_staging(&root);
                let install = install_platform.map(|platform| {
                    // One console line per MiB of the asset body (scheme §2.3);
                    // the install's own summary line closes the download.
                    let filename = ReleaseAsset::pinned(platform).filename().to_string();
                    let progress_bus = progress_bus.clone();
                    tool_discovery::install_pinned_release(&root, platform, move |bytes| {
                        let line = download_progress_line(&filename, bytes);
                        progress_bus.log(LogLevel::Info, "tools", line.clone());
                        // The same line drives the status bar, so a first
                        // run shows progress without opening the console.
                        progress_bus.event(AppEvent::DownloadProgress { text: line });
                    })
                });
                let tools = install
                    .as_ref()
                    .is_some_and(|installed| installed.is_ok())
                    .then(|| overrides.discover());
                Bootstrap {
                    staging,
                    install,
                    tools,
                }
            })
            .await;
            let job = match job {
                Ok(job) => job,
                Err(error) => {
                    bus.log(
                        LogLevel::Error,
                        "tools",
                        format!("the startup tools job failed: {error}"),
                    );
                    let _ = tx.send(SupervisorMsg::InstallFinished { tools: None });
                    return;
                }
            };
            match &job.staging {
                Ok(0) => {}
                Ok(removed) => bus.log(
                    LogLevel::Info,
                    "tools",
                    format!(
                        "removed {} stale staging entr{} from {root_label}",
                        removed,
                        if *removed == 1 { "y" } else { "ies" }
                    ),
                ),
                Err(error) => bus.log(
                    LogLevel::Warn,
                    "tools",
                    format!("could not clean the download staging area: {error}"),
                ),
            }
            match &job.install {
                Some(Ok(installed)) => {
                    bus.log(LogLevel::Info, "tools", install_summary(installed));
                }
                Some(Err(error)) => {
                    bus.log(
                        LogLevel::Error,
                        "tools",
                        format!(
                            "scrcpy {PINNED_SCRCPY_VERSION} install failed [{}]: {error}",
                            error.i18n_key()
                        ),
                    );
                    bus.log(LogLevel::Warn, "tools", install_hint(error));
                }
                None => {}
            }
            // A cleanup-only job changes nothing the UI can see; a status probe
            // refresh is only due after an install attempt (success or failure).
            if job.install.is_some() {
                let _ = tx.send(SupervisorMsg::InstallFinished { tools: job.tools });
            }
        });
    }

    /// Applies the startup job: new tool paths, then a fresh status probe. The
    /// poll loops restart because they returned early while adb was missing.
    fn install_finished(&mut self, tools: Option<Tools>) {
        if let Some(tools) = tools {
            self.tools = tools;
            for note in tool_discovery::notes(&self.tools) {
                self.bus.log(LogLevel::Info, "tools", note.to_string());
            }
            // Actors cache the paths they were spawned with; a Start that
            // arrived during the download must not keep the empty set.
            let tools = self.tools.clone();
            for actor in self.actors.values() {
                let _ = actor.send(SessionMsg::Tools(tools.clone()));
            }
            self.spawn_polls();
        }
        self.spawn_probe();
    }

    fn spawn_polls(&mut self) {
        for handle in self.polls.drain(..) {
            handle.abort();
        }
        self.polls.push(tokio::spawn(poll_devices(
            self.bus.clone(),
            self.tools.clone(),
            self.gate.clone(),
            self.refresh.clone(),
            self.status.clone(),
            self.serials.clone(),
        )));
        self.polls.push(tokio::spawn(poll_mdns(
            self.bus.clone(),
            self.tools.clone(),
            self.gate.clone(),
            self.refresh.clone(),
            self.mdns.clone(),
        )));
        self.polls.push(tokio::spawn(poll_wireless(
            self.bus.clone(),
            self.tools.clone(),
            self.wireless.clone(),
            self.serials.clone(),
            self.refresh.clone(),
        )));
    }

    /// Version probing launches the tools, so it runs off the command loop.
    fn spawn_probe(&mut self) {
        if let Some(handle) = self.probe.take() {
            handle.abort();
        }
        let bus = self.bus.clone();
        let tools = self.tools.clone();
        let status = self.status.clone();
        self.probe = Some(tokio::spawn(async move {
            let mut probed = tool_discovery::probe(&tools, false).await;
            if let Ok(mut slot) = status.lock() {
                if let Some(existing) = slot.as_ref() {
                    probed.adb_running |= existing.adb_running;
                }
                *slot = Some(probed.clone());
            }
            bus.event(AppEvent::Tools(probed));
        }));
    }

    async fn handle(&mut self, command: Command) {
        match command {
            Command::Start {
                key,
                generation,
                draft,
            } => self.send(&key, SessionMsg::Start { generation, draft }),
            Command::Stop { key, generation } => self.send(&key, SessionMsg::Stop { generation }),
            Command::SetRecording {
                key,
                generation,
                on,
                path,
            } => self.send(
                &key,
                SessionMsg::SetRecording {
                    generation,
                    on,
                    path,
                },
            ),
            Command::RestartApply {
                key,
                generation,
                draft,
            } => self.send(&key, SessionMsg::Restart { generation, draft }),
            Command::CopyArgs { key } => self.send(&key, SessionMsg::CopyArgs),
            Command::Screenshot { key } => {
                let bus = self.bus.clone();
                let adb = self.tools.adb.clone();
                tokio::spawn(screenshot(adb, key, bus));
            }
            Command::Recenter { key } => {
                // `DeskApp::ui` answers recenter synchronously on the UI thread
                // (pid table + Win32 move, so the log/toast can say whether it
                // worked); reaching the supervisor means a caller bypassed
                // that path. Log it instead of silently dropping the request.
                self.bus.log(
                    LogLevel::Warn,
                    "desk",
                    format!(
                        "Recenter for {} is handled on the UI thread; ignored by the supervisor",
                        key.0
                    ),
                );
            }
            Command::ListCameras { key } => {
                let bus = self.bus.clone();
                let scrcpy = self.tools.scrcpy.clone();
                let adb = self.tools.adb.clone();
                let server = self.tools.server.clone();
                tokio::spawn(list_cameras(scrcpy, adb, server, key, bus));
            }
            Command::Refresh => {
                self.bus
                    .log(LogLevel::Info, "adb", "refreshing the device list");
                self.refresh.notify_waiters();
            }
            Command::CheckUpdate => {
                let repo = std::env::var("SCRCPY_DESK_UPDATE_REPO")
                    .ok()
                    .filter(|value| !value.trim().is_empty());
                match repo {
                    None => {
                        self.bus.log(
                            LogLevel::Warn,
                            "update",
                            "update check skipped: SCRCPY_DESK_UPDATE_REPO is not set",
                        );
                        self.bus.event(AppEvent::UpdateChecked(
                            crate::state::UpdateStatus::Unavailable {
                                reason: "not-configured".to_string(),
                            },
                        ));
                    }
                    Some(repo) => {
                        let bus = self.bus.clone();
                        tokio::task::spawn_blocking(move || {
                            use scrcpy_desk_core::tools::download::GitHubReleaseSource;
                            let status = match scrcpy_desk_core::update::fetch_latest_release(
                                &GitHubReleaseSource::new(),
                                &repo,
                            ) {
                                Ok(release)
                                    if scrcpy_desk_core::update::is_newer(
                                        &release.version,
                                        env!("CARGO_PKG_VERSION"),
                                    ) =>
                                {
                                    bus.log(
                                        LogLevel::Info,
                                        "update",
                                        format!(
                                            "update available: {} ({})",
                                            release.version, release.url
                                        ),
                                    );
                                    crate::state::UpdateStatus::Available {
                                        version: release.version,
                                        url: release.url,
                                    }
                                }
                                Ok(release) => {
                                    bus.log(
                                        LogLevel::Info,
                                        "update",
                                        format!("Scrcpy Desk is up to date ({})", release.version),
                                    );
                                    crate::state::UpdateStatus::UpToDate {
                                        version: release.version,
                                    }
                                }
                                Err(error) => {
                                    bus.log(
                                        LogLevel::Warn,
                                        "update",
                                        format!("update check failed: {error}"),
                                    );
                                    crate::state::UpdateStatus::Unavailable {
                                        reason: "fetch-failed".to_string(),
                                    }
                                }
                            };
                            bus.event(AppEvent::UpdateChecked(status));
                        });
                    }
                }
            }
            Command::RestartAdb => {
                let bus = self.bus.clone();
                let adb = self.tools.adb.clone();
                let gate = self.gate.clone();
                let refresh = self.refresh.clone();
                tokio::spawn(restart_adb(adb, bus, gate, refresh));
            }
            Command::RediscoverTools {
                scrcpy_path,
                adb_path,
            } => {
                // Settings edits apply live: keep the new overrides for
                // every later rediscovery, then look the tools up off the
                // command loop and let `install_finished` adopt them
                // (actors, poll loops and the version probe all follow).
                self.overrides = ToolOverrides::from_settings(&scrcpy_path, &adb_path);
                let overrides = self.overrides.clone();
                let tx = self.self_tx.clone();
                tokio::spawn(async move {
                    let tools = tokio::task::spawn_blocking(move || overrides.discover())
                        .await
                        .ok();
                    let _ = tx.send(SupervisorMsg::InstallFinished { tools });
                });
            }
            Command::Pair { endpoint, code } => {
                let task = pair_device(
                    self.tools.adb.clone(),
                    endpoint,
                    code,
                    PairTask {
                        bus: self.bus.clone(),
                        gate: self.gate.clone(),
                        mdns: self.mdns.clone(),
                        serials: self.serials.clone(),
                        refresh: self.refresh.clone(),
                    },
                );
                tokio::spawn(task);
            }
            Command::WirelessConnect { endpoint } => {
                let bus = self.bus.clone();
                let adb = self.tools.adb.clone();
                let refresh = self.refresh.clone();
                tokio::spawn(wireless_connect(adb, endpoint, bus, refresh));
            }
            Command::WirelessDisconnect { endpoint } => {
                // "Forget" is a disconnect too (scheme §3.4). The row is already
                // gone from the UI; a failed `adb disconnect` is logged and
                // never rolls the removal back — the endpoint stays in adb's
                // list until it drops, and another connect can still reach it.
                let bus = self.bus.clone();
                let adb = self.tools.adb.clone();
                let refresh = self.refresh.clone();
                tokio::spawn(wireless_disconnect(adb, endpoint, bus, refresh));
            }
            Command::SetWirelessEndpoints { endpoints } => {
                let count = endpoints.len();
                let summary = if endpoints.is_empty() {
                    String::from("none")
                } else {
                    endpoints
                        .iter()
                        .map(|saved| saved.endpoint.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                let changed = {
                    let mut saved = match self.wireless.lock() {
                        Ok(saved) => saved,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    let changed = *saved != endpoints;
                    if changed {
                        *saved = endpoints;
                    }
                    changed
                };
                if changed {
                    self.bus.log(
                        LogLevel::Info,
                        "wireless",
                        format!("{count} saved endpoint(s): {summary}"),
                    );
                }
            }
            Command::CopyReport => self.placeholder(
                LogLevel::Info,
                "Diagnostics report: use Copy in the console for the visible log",
            ),
            Command::OpenFolder { path } => {
                // The path comes from the app's own screenshot writer, so its
                // parent is the folder to show.
                let dir = std::path::Path::new(&path)
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .map(|parent| parent.to_path_buf())
                    .unwrap_or_else(|| PathBuf::from(&path));
                self.bus
                    .log(LogLevel::Info, "desk", format!("opening {}", dir.display()));
                tokio::task::spawn_blocking(move || Self::open_folder(&dir));
            }
            Command::OpenLogDirectory => {
                match crate::persist::config_path()
                    .and_then(|path| path.parent().map(|dir| dir.to_path_buf()))
                {
                    Some(dir) => {
                        self.bus
                            .log(LogLevel::Info, "desk", format!("opening {}", dir.display()));
                        tokio::task::spawn_blocking(move || Self::open_folder(&dir));
                    }
                    None => self
                        .bus
                        .log(LogLevel::Warn, "desk", "no config directory to open"),
                }
            }
        }
    }

    fn open_folder(dir: &std::path::Path) {
        #[cfg(windows)]
        let _ = std::process::Command::new("explorer").arg(dir).spawn();
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("open").arg(dir).spawn();
        #[cfg(all(unix, not(target_os = "macos")))]
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }

    fn placeholder(&self, level: LogLevel, text: &'static str) {
        self.bus.log(level, "desk", text);
    }

    fn send(&mut self, key: &DeviceKey, message: SessionMsg) {
        let actor = self.actor(key);
        if actor.send(message).is_err() {
            self.bus.log(
                LogLevel::Error,
                "desk",
                "the session actor stopped unexpectedly",
            );
        }
    }

    fn actor(&mut self, key: &DeviceKey) -> mpsc::UnboundedSender<SessionMsg> {
        let existing = self
            .actors
            .get(key)
            .filter(|actor| !actor.is_closed())
            .cloned();
        if let Some(actor) = existing {
            return actor;
        }
        let actor = spawn_actor(
            key.clone(),
            self.bus.clone(),
            self.tools.clone(),
            self.pids.clone(),
        );
        self.actors.insert(key.clone(), actor.clone());
        actor
    }
}

// ---------------------------------------------------------------------------
// Startup tools job (scheme §2.3)
// ---------------------------------------------------------------------------

/// What one blocking startup job produced.
struct Bootstrap {
    /// Stale staging entries removed from `<root>/.tmp`.
    staging: io::Result<usize>,
    /// The install attempt, when one was due.
    install: Option<Result<InstalledRelease, CoreError>>,
    /// The rediscovered tools, only when the install succeeded.
    tools: Option<Tools>,
}

/// One progress line per downloaded MiB (`downloading <file>: 5 MB`).
///
/// Kept as a pure formatter so the console text is asserted in a unit test;
/// the closure in [`Coordinator::bootstrap_tools`] only supplies the reporter.
fn download_progress_line(filename: &str, bytes: u64) -> String {
    format!(
        "downloading {filename}: {} MB",
        bytes / tool_discovery::PROGRESS_STEP
    )
}

/// One log line for a finished install: bytes, directory, and whether the
/// cache was reused instead of downloading.
fn install_summary(installed: &InstalledRelease) -> String {
    let directory = installed.directory.display();
    if installed.downloaded {
        format!(
            "scrcpy {} installed → {directory} ({} bytes downloaded, SHA256 verified)",
            installed.version, installed.bytes
        )
    } else {
        format!(
            "scrcpy {} reused from the cache → {directory} (nothing downloaded)",
            installed.version
        )
    }
}

/// The action line under a failed install: retry or point at a manual folder.
fn install_hint(error: &CoreError) -> &'static str {
    if error.retryable() {
        "retry from Settings → Tool paths after the network recovers, or point \
         SCRCPY_DESK_SCRCPY at an existing scrcpy.exe; the automatic download \
         is not retried in this run"
    } else {
        "this will not fix itself; point SCRCPY_DESK_SCRCPY at an existing \
         scrcpy.exe or remove the broken install directory, then restart; the \
         automatic download is not retried in this run"
    }
}

// ---------------------------------------------------------------------------
// Wireless pairing and reconnect (scheme §3.4)
// ---------------------------------------------------------------------------

/// The two wireless-debugging families from the last `adb mdns services`,
/// split so the pairing dialog and the reconnect lookup never mix them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct MdnsSnapshot {
    /// `_adb-tls-pairing._tcp` — valid endpoints for `adb pair`.
    pairing: Vec<String>,
    /// `_adb-tls-connect._tcp` and legacy `_adb._tcp` — valid for `adb connect`.
    connect: Vec<String>,
}

impl MdnsSnapshot {
    /// The connect service of the phone at `host`, if one is advertised.
    fn connect_for(&self, host: &str) -> Option<&str> {
        self.connect
            .iter()
            .find(|endpoint| endpoint_host(endpoint).eq_ignore_ascii_case(host))
            .map(String::as_str)
    }
}

/// Pure split of one `adb mdns services` output. Invalid rows are dropped so
/// the dialog prefill and the connect lookup only ever see `host:port`.
fn mdns_snapshot(text: &str) -> MdnsSnapshot {
    let mut snapshot = MdnsSnapshot::default();
    for service in parse_mdns_services(text) {
        let endpoint = service.endpoint();
        if scrcpy_desk_core::adb::validate_endpoint(endpoint).is_err() {
            continue;
        }
        let bucket = if service.is_pairing() {
            &mut snapshot.pairing
        } else if service.is_connect() {
            &mut snapshot.connect
        } else {
            continue;
        };
        if !bucket.iter().any(|known| known == endpoint) {
            bucket.push(endpoint.to_string());
        }
    }
    snapshot
}

/// Per-endpoint reconnect bookkeeping for one outage (scheme §3.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ReconnectPlan {
    /// Attempts made since the phone was last listed.
    attempts: u8,
    /// When the last attempt started; the backoff is measured from here.
    last_attempt: Option<Instant>,
}

/// What the reconnect loop does for one saved endpoint at one tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReconnectStep {
    /// adb lists the endpoint: reset the counter and show "connected".
    Present,
    /// Auto-reconnect is off (or the plan was just reset): do nothing.
    Off,
    /// The next attempt is due at `next_at`.
    Wait { next_at: Instant, attempt: u8 },
    /// Run one `adb connect`; this is attempt `attempt` of five.
    Attempt { attempt: u8 },
    /// Five attempts failed: stop until the phone reappears.
    Exhausted { attempts: u8 },
}

/// The whole reconnect policy, pure: plan + presence + preference + clock ->
/// next plan and step. A phone that is listed resets everything, so the next
/// outage starts with an immediate attempt.
fn reconnect_step(
    plan: ReconnectPlan,
    present: bool,
    auto_reconnect: bool,
    now: Instant,
) -> (ReconnectPlan, ReconnectStep) {
    if present {
        return (ReconnectPlan::default(), ReconnectStep::Present);
    }
    if !auto_reconnect {
        return (ReconnectPlan::default(), ReconnectStep::Off);
    }
    if plan.attempts >= RECONNECT_MAX_ATTEMPTS {
        return (
            plan,
            ReconnectStep::Exhausted {
                attempts: plan.attempts,
            },
        );
    }
    let attempt = plan.attempts + 1;
    let Some(last) = plan.last_attempt else {
        // First miss: try at once, without waiting for a backoff step.
        let plan = ReconnectPlan {
            attempts: attempt,
            last_attempt: Some(now),
        };
        return (plan, ReconnectStep::Attempt { attempt });
    };
    let delay = RECONNECT_BACKOFF[usize::from(plan.attempts.saturating_sub(1))];
    let next_at = last + delay;
    if now < next_at {
        return (plan, ReconnectStep::Wait { next_at, attempt });
    }
    let plan = ReconnectPlan {
        attempts: attempt,
        last_attempt: Some(now),
    };
    (plan, ReconnectStep::Attempt { attempt })
}

/// A serial that appeared after `before` and is a network device: the debug
/// endpoint a successful pairing produced (scheme §3.4 step 4).
fn new_tcp_serial(before: &[String], listed: &[String]) -> Option<String> {
    listed
        .iter()
        .find(|serial| is_tcp_serial(serial) && !before.iter().any(|known| known == *serial))
        .cloned()
}

/// Whether `adb connect`'s output means success. adb exits 0 even when it
/// prints "failed to connect", so the text is the only signal.
fn connect_succeeded(output: &str) -> bool {
    let lower = output.to_ascii_lowercase();
    lower.contains("connected to")
        && !["failed", "cannot", "unable", "error", "refused"]
            .iter()
            .any(|marker| lower.contains(marker))
}

/// Runs `adb connect` once and classifies the answer.
async fn try_connect(adb: &Path, endpoint: &str) -> Result<(), String> {
    let args = adb_args::connect_args(endpoint).map_err(|error| error.to_string())?;
    let text = run_adb(adb, args, ADB_TIMEOUT).await?;
    if connect_succeeded(&text) {
        Ok(())
    } else {
        Err(to_single_line(text.trim()))
    }
}

/// One `adb pair` run, always classified: spawn and timeout failures become
/// outcomes too, so the caller has a single status path.
///
/// The code travels only through `stdin_payload`: argv, logs and events never
/// see it, and the local payload buffer is zeroed right after the write.
async fn run_pair(adb: &Path, request: &PairRequest) -> PairOutcome {
    let mut command = tokio::process::Command::new(adb);
    command.args(request.args());
    command.stdin(std::process::Stdio::piped());
    command.stdout(std::process::Stdio::piped());
    command.stderr(std::process::Stdio::piped());
    // A pairing attempt that outlives its budget must not leave adb running.
    command.kill_on_drop(true);
    win32::hide_console(&mut command);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return pair_failure(
                PairStatus::AdbUnavailable,
                format!("failed to run adb: {error}"),
            );
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        let mut payload = request.stdin_payload();
        let written = stdin.write_all(&payload).await;
        payload.fill(0);
        if let Err(error) = written {
            return pair_failure(
                PairStatus::Failed,
                format!("could not send the pairing code to adb: {error}"),
            );
        }
        // Closing stdin tells adb that the code is complete.
        drop(stdin);
    }
    match tokio::time::timeout(PAIR_TIMEOUT, child.wait_with_output()).await {
        Ok(Ok(output)) => parse_pair_output(
            &String::from_utf8_lossy(&output.stdout),
            &String::from_utf8_lossy(&output.stderr),
        ),
        Ok(Err(error)) => pair_failure(
            PairStatus::Failed,
            format!("adb pair failed to finish: {error}"),
        ),
        Err(_) => pair_failure(
            PairStatus::TimedOut,
            format!(
                "adb pair did not answer within {} s",
                PAIR_TIMEOUT.as_secs()
            ),
        ),
    }
}

fn pair_failure(status: PairStatus, message: String) -> PairOutcome {
    PairOutcome {
        status,
        message: to_single_line(&message),
        endpoint: None,
        guid: None,
    }
}

/// Removes the code from any text that may reach a log line or the dialog.
fn scrub_code(message: &str, code: &str) -> String {
    if code.is_empty() || !message.contains(code) {
        return message.to_string();
    }
    message.replace(code, "<redacted>")
}

/// The shared supervisor state one pairing task needs, bundled so the task
/// signature stays readable.
struct PairTask {
    bus: EventBus,
    gate: Arc<tokio::sync::Mutex<()>>,
    mdns: Arc<Mutex<MdnsSnapshot>>,
    serials: Arc<Mutex<Option<Vec<String>>>>,
    refresh: Arc<Notify>,
}

/// The pairing flow: pair, then resolve and connect the debug endpoint.
///
/// Every step is logged with the endpoint only; the code is never in a format
/// string. The UI learns the pairing status from `PairFinished`, the resolved
/// endpoint from `WirelessTarget` and each connect result from `WirelessLink`.
async fn pair_device(
    adb: Option<PathBuf>,
    endpoint: String,
    mut code: PairCode,
    context: PairTask,
) {
    let PairTask {
        bus,
        gate,
        mdns,
        serials,
        refresh,
    } = context;
    let Some(adb) = adb else {
        bus.log(
            LogLevel::Error,
            "adb",
            "pairing needs adb, which was not found",
        );
        bus.event(AppEvent::PairFinished {
            endpoint,
            status: PairStatus::AdbUnavailable,
            message: String::from("adb was not found"),
        });
        return;
    };
    code.normalize();
    // The core validates the endpoint (no option injection) and the six digits;
    // the code itself is never formatted into a log or an event.
    let request = match PairRequest::new(&endpoint, code.as_str()) {
        Ok(request) => request,
        Err(error) => {
            bus.log(LogLevel::Error, "adb", format!("pairing refused: {error}"));
            bus.event(AppEvent::PairFinished {
                endpoint,
                status: PairStatus::Unknown,
                message: error.to_string(),
            });
            return;
        }
    };
    let endpoint = request.endpoint().to_string();
    // A fresh list right before pairing, so "new tcp device" later cannot pick
    // an already-connected phone (the 2 s poll may not have run yet).
    let before = match listed_serials(&adb, &gate).await {
        Some(listed) => listed,
        None => serials
            .lock()
            .map(|slot| slot.clone())
            .unwrap_or_default()
            .unwrap_or_default(),
    };
    bus.log(
        LogLevel::Info,
        "adb",
        format!("pairing with {endpoint}; the code goes to stdin, never argv"),
    );
    let outcome = run_pair(&adb, &request).await;
    let status = outcome.status;
    let message = scrub_code(&outcome.message, code.as_str());
    let level = if status.is_success() {
        LogLevel::Info
    } else {
        LogLevel::Warn
    };
    bus.log(
        level,
        "adb",
        format!(
            "pairing {endpoint}: {} — {}",
            status.as_str(),
            status.summary()
        ),
    );
    bus.event(AppEvent::PairFinished {
        endpoint: endpoint.clone(),
        status,
        message,
    });
    if !status.is_success() {
        // The core's next step, e.g. "enter the code again" or "restart adb".
        bus.log(LogLevel::Info, "adb", outcome.action().hint());
        return;
    }

    // Step 4: find the phone's connect service. A fresh mDNS query is worth
    // one call here because the connect service often appears only once the
    // pairing starts; the shared snapshot is still the fallback.
    let host = endpoint_host(&endpoint).to_string();
    let snapshot = match refresh_mdns(&adb, &gate).await {
        Ok(snapshot) => {
            let changed = match mdns.lock() {
                Ok(mut shared) => {
                    let changed = *shared != snapshot;
                    if changed {
                        *shared = snapshot.clone();
                    }
                    changed
                }
                Err(poisoned) => {
                    let mut shared = poisoned.into_inner();
                    let changed = *shared != snapshot;
                    if changed {
                        *shared = snapshot.clone();
                    }
                    changed
                }
            };
            if changed {
                bus.event(AppEvent::MdnsServices {
                    pairing: snapshot.pairing.clone(),
                    connect: snapshot.connect.clone(),
                });
            }
            snapshot
        }
        Err(error) => {
            bus.log(
                LogLevel::Debug,
                "adb",
                format!(
                    "mDNS refresh after pairing failed: {}",
                    to_single_line(&error)
                ),
            );
            mdns.lock().map(|shared| shared.clone()).unwrap_or_default()
        }
    };
    let mut target = snapshot.connect_for(&host).map(str::to_string);
    if target.is_none() {
        bus.log(
            LogLevel::Info,
            "adb",
            format!(
                "no connect service for {host} in mDNS; waiting up to {} s for a new tcp device",
                PAIR_CONNECT_WAIT.as_secs()
            ),
        );
        target = wait_for_new_tcp(&adb, &gate, &before, &serials).await;
    }
    let Some(target) = target else {
        bus.log(
            LogLevel::Warn,
            "adb",
            "paired, but no debug endpoint appeared; enter the phone's IP:port and connect manually",
        );
        bus.event(AppEvent::WirelessTarget {
            endpoint,
            target: None,
        });
        return;
    };
    bus.log(
        LogLevel::Info,
        "adb",
        format!("paired; connecting to the debug endpoint {target}"),
    );
    bus.event(AppEvent::WirelessTarget {
        endpoint,
        target: Some(target.clone()),
    });
    // The row may already exist (re-pairing); show "Connecting" until the
    // result lands, exactly like a sidebar click.
    bus.event(AppEvent::WirelessLink {
        endpoint: target.clone(),
        link: WirelessLink::Connecting,
    });
    let connected = match try_connect(&adb, &target).await {
        Ok(()) => {
            bus.log(LogLevel::Info, "adb", format!("{target}: connected"));
            true
        }
        Err(error) => {
            bus.log(
                LogLevel::Warn,
                "adb",
                format!("{target}: connect failed: {error}"),
            );
            false
        }
    };
    bus.event(AppEvent::WirelessLink {
        endpoint: target,
        link: if connected {
            WirelessLink::Connected
        } else {
            WirelessLink::Disconnected
        },
    });
    if connected {
        refresh.notify_waiters();
    }
}

/// One guarded `adb mdns services` run, parsed into the two families.
async fn refresh_mdns(adb: &Path, gate: &tokio::sync::Mutex<()>) -> Result<MdnsSnapshot, String> {
    let guard = gate.lock().await;
    let result = run_adb(adb, adb_args::mdns_services_args(), ADB_TIMEOUT).await;
    drop(guard);
    result.map(|text| mdns_snapshot(&text))
}

/// One guarded `adb devices -l`, reduced to the ready serials. `None` means the
/// call failed; callers fall back to the last poll's list.
async fn listed_serials(adb: &Path, gate: &tokio::sync::Mutex<()>) -> Option<Vec<String>> {
    let guard = gate.lock().await;
    let listed = adb_devices(adb).await;
    drop(guard);
    let text = listed.ok()?;
    Some(
        parse_devices_devices_l(&text)
            .ready()
            .map(|device| device.serial.clone())
            .collect(),
    )
}

/// Polls `adb devices` for up to [`PAIR_CONNECT_WAIT`], looking for a network
/// device that was not listed before the pairing started.
async fn wait_for_new_tcp(
    adb: &Path,
    gate: &tokio::sync::Mutex<()>,
    before: &[String],
    serials: &Mutex<Option<Vec<String>>>,
) -> Option<String> {
    let deadline = Instant::now() + PAIR_CONNECT_WAIT;
    loop {
        // The 2 s device poll may already have seen the new endpoint.
        let known = serials.lock().map(|slot| slot.clone()).unwrap_or_default();
        if let Some(known) = known
            && let Some(found) = new_tcp_serial(before, &known)
        {
            return Some(found);
        }
        let guard = gate.lock().await;
        let listed = adb_devices(adb).await;
        drop(guard);
        if let Ok(text) = listed {
            let ready: Vec<String> = parse_devices_devices_l(&text)
                .ready()
                .map(|device| device.serial.clone())
                .collect();
            if let Ok(mut slot) = serials.lock() {
                *slot = Some(ready.clone());
            }
            if let Some(found) = new_tcp_serial(before, &ready) {
                return Some(found);
            }
        }
        if Instant::now() >= deadline {
            return None;
        }
        sleep(Duration::from_secs(1)).await;
    }
}

/// `adb connect` from the sidebar: logs, posts the link state and refreshes the
/// device list on success.
async fn wireless_connect(
    adb: Option<PathBuf>,
    endpoint: String,
    bus: EventBus,
    refresh: Arc<Notify>,
) {
    let Some(adb) = adb else {
        bus.log(
            LogLevel::Error,
            "adb",
            "connecting to a wireless endpoint needs adb, which was not found",
        );
        bus.event(AppEvent::WirelessLink {
            endpoint,
            link: WirelessLink::Disconnected,
        });
        return;
    };
    bus.event(AppEvent::WirelessLink {
        endpoint: endpoint.clone(),
        link: WirelessLink::Connecting,
    });
    bus.log(LogLevel::Info, "adb", format!("connecting to {endpoint}"));
    match try_connect(&adb, &endpoint).await {
        Ok(()) => {
            bus.log(LogLevel::Info, "adb", format!("{endpoint}: connected"));
            bus.event(AppEvent::WirelessLink {
                endpoint,
                link: WirelessLink::Connected,
            });
            refresh.notify_waiters();
        }
        Err(error) => {
            bus.log(
                LogLevel::Warn,
                "adb",
                format!("{endpoint}: connect failed: {error}"),
            );
            bus.event(AppEvent::WirelessLink {
                endpoint,
                link: WirelessLink::Disconnected,
            });
        }
    }
}

/// `adb disconnect` for a forgotten endpoint (scheme §3.4).
///
/// Best effort: the endpoint was already removed from the saved list, so a
/// failure is only logged. adb may print "disconnected" or "no such device";
/// both are informational, and a nonzero exit becomes a warn line.
async fn wireless_disconnect(
    adb: Option<PathBuf>,
    endpoint: String,
    bus: EventBus,
    refresh: Arc<Notify>,
) {
    let Some(adb) = adb else {
        bus.log(
            LogLevel::Warn,
            "adb",
            format!("disconnecting {endpoint} needs adb, which was not found"),
        );
        return;
    };
    // The core validates the endpoint (no option injection) and builds argv,
    // never a shell string.
    let args = match adb_args::disconnect_args(&endpoint) {
        Ok(args) => args,
        Err(error) => {
            bus.log(
                LogLevel::Warn,
                "adb",
                format!("disconnect of {endpoint} refused: {error}"),
            );
            return;
        }
    };
    bus.log(LogLevel::Info, "adb", format!("disconnecting {endpoint}"));
    match run_adb(&adb, args, ADB_TIMEOUT).await {
        Ok(text) => {
            let detail = to_single_line(text.trim());
            if detail.is_empty() {
                bus.log(LogLevel::Info, "adb", format!("{endpoint}: disconnected"));
            } else {
                bus.log(
                    LogLevel::Info,
                    "adb",
                    format!("{endpoint}: disconnected ({detail})"),
                );
            }
            refresh.notify_waiters();
        }
        Err(error) => bus.log(
            LogLevel::Warn,
            "adb",
            format!("{endpoint}: disconnect failed: {}", to_single_line(&error)),
        ),
    }
}

/// One reconnect attempt from the loop, with its order in the log line.
async fn reconnect_attempt(adb: &Path, endpoint: &str, attempt: u8, bus: &EventBus) -> bool {
    bus.log(
        LogLevel::Info,
        "wireless",
        format!(
            "{endpoint}: reconnect attempt {attempt}/{RECONNECT_MAX_ATTEMPTS} \
             (the device is not listed by adb)"
        ),
    );
    match try_connect(adb, endpoint).await {
        Ok(()) => {
            bus.log(
                LogLevel::Info,
                "wireless",
                format!("{endpoint}: reconnected on attempt {attempt}/{RECONNECT_MAX_ATTEMPTS}"),
            );
            true
        }
        Err(error) => {
            bus.log(
                LogLevel::Warn,
                "wireless",
                format!("{endpoint}: attempt {attempt}/{RECONNECT_MAX_ATTEMPTS} failed: {error}"),
            );
            false
        }
    }
}

/// Posts a link state only when it changed, so the 1 s tick does not flood the
/// UI with identical events.
fn emit_link(
    bus: &EventBus,
    links: &mut HashMap<String, WirelessLink>,
    endpoint: &str,
    link: WirelessLink,
) {
    if links.get(endpoint) == Some(&link) {
        return;
    }
    links.insert(endpoint.to_string(), link);
    bus.event(AppEvent::WirelessLink {
        endpoint: endpoint.to_string(),
        link,
    });
}

/// The auto-reconnect loop (scheme §3.4): every second, decide for each saved
/// endpoint whether to reset, wait or attempt `adb connect`.
async fn poll_wireless(
    bus: EventBus,
    tools: Tools,
    wireless: Arc<Mutex<Vec<WirelessEndpoint>>>,
    serials: Arc<Mutex<Option<Vec<String>>>>,
    refresh: Arc<Notify>,
) {
    let Some(adb) = tools.adb.clone() else {
        // Already reported at startup; there is nothing to connect with.
        return;
    };
    let mut plans: HashMap<String, ReconnectPlan> = HashMap::new();
    let mut links: HashMap<String, WirelessLink> = HashMap::new();
    let mut ticker = tokio::time::interval(WIRELESS_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        ticker.tick().await;
        let endpoints = match wireless.lock() {
            Ok(saved) => saved.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        // No adb poll has landed yet: guessing "missing" would fire a connect
        // before the first list is known.
        let present = match serials.lock() {
            Ok(slot) => slot.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        let Some(present) = present else {
            continue;
        };
        let now = Instant::now();
        plans.retain(|endpoint, _| endpoints.iter().any(|saved| &saved.endpoint == endpoint));
        links.retain(|endpoint, _| endpoints.iter().any(|saved| &saved.endpoint == endpoint));
        for saved in &endpoints {
            let listed = present.iter().any(|serial| serial == &saved.endpoint);
            let plan = plans.get(&saved.endpoint).copied().unwrap_or_default();
            let (next, step) = reconnect_step(plan, listed, saved.auto_reconnect, now);
            if next != plan {
                plans.insert(saved.endpoint.clone(), next);
            }
            match step {
                ReconnectStep::Present => {
                    if plan.attempts > 0 {
                        bus.log(
                            LogLevel::Info,
                            "wireless",
                            format!(
                                "{}: listed by adb again; the reconnect counter is cleared",
                                saved.endpoint
                            ),
                        );
                    }
                    emit_link(&bus, &mut links, &saved.endpoint, WirelessLink::Connected);
                }
                ReconnectStep::Off => {
                    emit_link(
                        &bus,
                        &mut links,
                        &saved.endpoint,
                        WirelessLink::Disconnected,
                    );
                }
                ReconnectStep::Exhausted { .. } => {
                    emit_link(
                        &bus,
                        &mut links,
                        &saved.endpoint,
                        WirelessLink::Disconnected,
                    );
                }
                ReconnectStep::Wait { .. } => {}
                ReconnectStep::Attempt { attempt } => {
                    emit_link(
                        &bus,
                        &mut links,
                        &saved.endpoint,
                        WirelessLink::Reconnecting { attempt },
                    );
                    if reconnect_attempt(&adb, &saved.endpoint, attempt, &bus).await {
                        plans.insert(saved.endpoint.clone(), ReconnectPlan::default());
                        emit_link(&bus, &mut links, &saved.endpoint, WirelessLink::Connected);
                        refresh.notify_waiters();
                    } else if attempt >= RECONNECT_MAX_ATTEMPTS {
                        bus.log(
                            LogLevel::Warn,
                            "wireless",
                            format!(
                                "{}: gave up after {attempt} attempts; click Connect to retry",
                                saved.endpoint
                            ),
                        );
                        emit_link(
                            &bus,
                            &mut links,
                            &saved.endpoint,
                            WirelessLink::Disconnected,
                        );
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Device polling
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct DeviceInfo {
    name: String,
    manufacturer: String,
    android: String,
}

async fn poll_devices(
    bus: EventBus,
    tools: Tools,
    gate: Arc<tokio::sync::Mutex<()>>,
    refresh: Arc<Notify>,
    status: Arc<Mutex<Option<ToolStatus>>>,
    serials: Arc<Mutex<Option<Vec<String>>>>,
) {
    let Some(adb) = tools.adb.clone() else {
        // Already reported at startup; there is nothing to poll.
        return;
    };
    let mut interval = tokio::time::interval(POLL_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut info: HashMap<String, DeviceInfo> = HashMap::new();
    let mut last_error: Option<String> = None;
    let mut adb_running = false;

    loop {
        tokio::select! {
            _ = interval.tick() => {}
            _ = refresh.notified() => {}
        }
        let guard = gate.lock().await;
        match adb_devices(&adb).await {
            Ok(text) => {
                last_error = None;
                if !adb_running {
                    adb_running = true;
                    mark_adb_running(&status, &bus);
                }
                let parsed = parse_devices_devices_l(&text);
                // The reconnect loop and the pairing wait read this list; it is
                // ready devices only, so an offline phone still reconnects.
                let ready: Vec<String> =
                    parsed.ready().map(|device| device.serial.clone()).collect();
                if let Ok(mut slot) = serials.lock() {
                    *slot = Some(ready);
                }
                for device in parsed.ready() {
                    if !info.contains_key(&device.serial)
                        && let Some(found) = query_device(&adb, &device.serial).await
                    {
                        info.insert(device.serial.clone(), found);
                    }
                }
                let devices = parsed
                    .devices
                    .iter()
                    .map(|device| project_device(device, info.get(&device.serial)))
                    .collect();
                bus.event(AppEvent::DeviceSnapshot(devices));
            }
            Err(error) => {
                // A transient failure keeps the last list: clearing it would
                // flash "no devices" on every adb hiccup.
                if last_error.as_deref() != Some(error.as_str()) {
                    bus.log(
                        LogLevel::Warn,
                        "adb",
                        format!("device poll failed: {}", to_single_line(&error)),
                    );
                    last_error = Some(error);
                }
            }
        }
        drop(guard);
    }
}

/// Wireless debugging discovery: one `adb mdns services` every
/// [`MDNS_INTERVAL`]. The shared snapshot feeds the pairing dialog and the
/// paired-phone lookup; the UI event is posted only when the set changes.
async fn poll_mdns(
    bus: EventBus,
    tools: Tools,
    gate: Arc<tokio::sync::Mutex<()>>,
    refresh: Arc<Notify>,
    mdns: Arc<Mutex<MdnsSnapshot>>,
) {
    let Some(adb) = tools.adb.clone() else {
        return;
    };
    let mut interval = tokio::time::interval(MDNS_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut known = MdnsSnapshot::default();
    let mut last_error: Option<String> = None;
    loop {
        tokio::select! {
            _ = interval.tick() => {}
            _ = refresh.notified() => {}
        }
        let guard = gate.lock().await;
        let result = run_adb(&adb, adb_args::mdns_services_args(), ADB_TIMEOUT).await;
        drop(guard);
        match result {
            Ok(text) => {
                last_error = None;
                let snapshot = mdns_snapshot(&text);
                if snapshot != known {
                    if snapshot.pairing.is_empty() && snapshot.connect.is_empty() {
                        bus.log(
                            LogLevel::Info,
                            "adb",
                            "mDNS: no wireless debugging services advertised",
                        );
                    } else {
                        bus.log(
                            LogLevel::Info,
                            "adb",
                            format!(
                                "mDNS: pairing {}; connect {}",
                                if snapshot.pairing.is_empty() {
                                    "none".to_string()
                                } else {
                                    snapshot.pairing.join(", ")
                                },
                                if snapshot.connect.is_empty() {
                                    "none".to_string()
                                } else {
                                    snapshot.connect.join(", ")
                                }
                            ),
                        );
                    }
                    known = snapshot.clone();
                    if let Ok(mut shared) = mdns.lock() {
                        *shared = snapshot.clone();
                    }
                    bus.event(AppEvent::MdnsServices {
                        pairing: snapshot.pairing,
                        connect: snapshot.connect,
                    });
                }
            }
            Err(error) => {
                if last_error.as_deref() != Some(error.as_str()) {
                    bus.log(
                        LogLevel::Debug,
                        "adb",
                        format!("mDNS discovery failed: {}", to_single_line(&error)),
                    );
                    last_error = Some(error);
                }
            }
        }
    }
}

fn mark_adb_running(status: &Mutex<Option<ToolStatus>>, bus: &EventBus) {
    let updated = {
        let Ok(mut slot) = status.lock() else {
            return;
        };
        match slot.as_mut() {
            Some(current) if !current.adb_running => {
                current.adb_running = true;
                Some(current.clone())
            }
            _ => None,
        }
    };
    if let Some(updated) = updated {
        bus.event(AppEvent::Tools(updated));
    }
}

fn project_device(device: &CoreDevice, info: Option<&DeviceInfo>) -> crate::state::Device {
    let mut projected = crate::state::Device::new(
        device.serial.clone(),
        info.map(|info| info.name.clone())
            .unwrap_or_else(|| device.label().to_string()),
        info.map(|info| info.manufacturer.clone())
            .unwrap_or_else(|| String::from("Android")),
        info.map(|info| info.android.clone())
            .unwrap_or_else(|| String::from("Android")),
        connection(device.transport),
    );
    projected.serial = device.serial.clone();
    projected.health = health(device.state);
    projected
}

fn connection(transport: Transport) -> UiConnection {
    match transport {
        Transport::Usb => UiConnection::Usb,
        Transport::Tcp | Transport::Mdns => UiConnection::Wifi,
        Transport::Emulator => UiConnection::Emulator,
    }
}

fn health(state: DeviceState) -> Health {
    match state {
        DeviceState::Device => Health::Ready,
        DeviceState::Unauthorized => Health::Unauthorized,
        _ => Health::Offline,
    }
}

async fn adb_devices(adb: &Path) -> Result<String, String> {
    run_adb(adb, adb_args::devices_args(), ADB_TIMEOUT).await
}

/// One shell call for the friendly name, manufacturer and Android release.
async fn query_device(adb: &Path, serial: &str) -> Option<DeviceInfo> {
    let command = format!(
        "{}; getprop ro.build.version.release",
        friendly_name_command(serial)
    );
    let args = adb_args::shell_args(serial, &command).ok()?;
    let text = run_adb(adb, args, GETPROP_TIMEOUT).await.ok()?;
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let android = lines
        .last()
        .copied()
        .filter(|line| !line.is_empty())
        .unwrap_or("Android")
        .to_string();
    let head = &lines[..lines.len().saturating_sub(1)];
    let name =
        friendly_name_from_getprop(serial, &head.join("\n")).unwrap_or_else(|| serial.to_string());
    let manufacturer = if is_emulator_serial(serial) {
        String::from("Emulator")
    } else {
        head.get(1)
            .copied()
            .filter(|line| !line.is_empty())
            .unwrap_or("Android")
            .to_string()
    };
    Some(DeviceInfo {
        name,
        manufacturer,
        android,
    })
}

/// Runs an adb argv (never a shell) and returns combined output.
async fn run_adb(adb: &Path, args: Vec<OsString>, budget: Duration) -> Result<String, String> {
    let mut command = tokio::process::Command::new(adb);
    command.args(&args);
    command.stdin(std::process::Stdio::null());
    win32::hide_console(&mut command);
    let output = tokio::time::timeout(budget, command.output())
        .await
        .map_err(|_| String::from("adb timed out"))?
        .map_err(|error| format!("failed to run adb: {error}"))?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.stderr.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&String::from_utf8_lossy(&output.stderr));
    }
    if !output.status.success() {
        let detail = to_single_line(text.trim());
        return Err(if detail.is_empty() {
            format!("adb exited with {:?}", output.status.code())
        } else {
            detail
        });
    }
    Ok(text)
}

/// Adb writes the screenshot bytes itself, so this one runs as blocking work:
/// `adb exec-out screencap -p` is a one-shot capture, and the blocking pool is
/// exactly where a `std::process::Command` belongs (§4.2: never on a worker).
fn screencap_blocking(adb: &Path, args: &[OsString]) -> Result<Vec<u8>, String> {
    let mut command = std::process::Command::new(adb);
    command.args(args);
    command.stdin(std::process::Stdio::null());
    win32::hide_std_console(&mut command);
    let output = command
        .output()
        .map_err(|error| format!("failed to run adb: {error}"))?;
    if !output.status.success() {
        let detail = to_single_line(String::from_utf8_lossy(&output.stderr).trim());
        return Err(if detail.is_empty() {
            String::from("adb screencap failed")
        } else {
            detail
        });
    }
    Ok(output.stdout)
}

// ---------------------------------------------------------------------------
// Screenshot, adb restart, placeholder actions
// ---------------------------------------------------------------------------

async fn screenshot(adb: Option<PathBuf>, key: DeviceKey, bus: EventBus) {
    match capture_screenshot(adb, &key).await {
        Ok((path, len)) => {
            bus.log(
                LogLevel::Info,
                "desk",
                format!("screenshot saved → {} ({len} bytes)", path.display()),
            );
            // The UI answers with a toast that can reveal the folder, so the
            // path travels as an event and not only as a console line.
            bus.event(AppEvent::ScreenshotSaved {
                key,
                path: path.to_string_lossy().into_owned(),
            });
        }
        Err(message) => {
            bus.log(LogLevel::Error, "adb", message.clone());
            bus.event(AppEvent::ScreenshotFailed { key, message });
        }
    }
}

/// One `adb exec-out screencap -p` into the pictures folder. The error is the
/// line the console shows; `screenshot` also turns it into a toast.
async fn capture_screenshot(
    adb: Option<PathBuf>,
    key: &DeviceKey,
) -> Result<(PathBuf, usize), String> {
    let Some(adb) = adb else {
        return Err(String::from("screenshot needs adb, which was not found"));
    };
    let serial = key.0.as_str();
    // `adb exec-out screencap -p` from the core, so the serial is validated the
    // same way as every other serial-bearing command; still argv-only, no shell.
    let args =
        adb_args::screencap_args(serial).map_err(|error| format!("screenshot refused: {error}"))?;
    let capture_adb = adb.clone();
    let capture = tokio::task::spawn_blocking(move || screencap_blocking(&capture_adb, &args))
        .await
        .map_err(|error| format!("screenshot task failed: {error}"))?;
    let bytes = capture.map_err(|error| format!("screenshot failed: {error}"))?;
    if bytes.is_empty() {
        return Err(String::from("screencap returned no data"));
    }
    let directory = pictures_dir();
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("could not create {}: {error}", directory.display()))?;
    let path = directory.join(format!(
        "scrcpy-desk-{}-{}.png",
        sanitize_record_component(serial),
        win32::local_stamp()
    ));
    let target = path.clone();
    let written =
        tokio::task::spawn_blocking(move || std::fs::write(&target, &bytes).map(|()| bytes.len()))
            .await
            .map_err(|error| format!("screenshot writer failed: {error}"))?;
    let len = written.map_err(|error| format!("could not write {}: {error}", path.display()))?;
    Ok((path, len))
}

fn pictures_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .map(|home| home.join("Pictures"))
        .unwrap_or_else(std::env::temp_dir)
}

// ---------------------------------------------------------------------------
// Camera listing (scheme §6 Phase 3)
// ---------------------------------------------------------------------------

/// `scrcpy --list-cameras` connects to the device and exits; this is its whole
/// budget. A failure or timeout still answers with an empty list, so the view
/// falls back to its presets instead of waiting forever.
async fn list_cameras(
    scrcpy: Option<PathBuf>,
    adb: Option<PathBuf>,
    server: Option<PathBuf>,
    key: DeviceKey,
    bus: EventBus,
) {
    let Some(scrcpy) = scrcpy else {
        bus.log(
            LogLevel::Warn,
            "scrcpy",
            "the camera list needs scrcpy, which was not found",
        );
        bus.event(AppEvent::CamerasListed {
            key,
            cameras: Vec::new(),
        });
        return;
    };
    let mut command = tokio::process::Command::new(&scrcpy);
    command.args(["--list-cameras", "-s", key.0.as_str()]);
    command.stdin(std::process::Stdio::null());
    command.stdout(std::process::Stdio::piped());
    command.stderr(std::process::Stdio::piped());
    // The same ADB/SCRCPY_SERVER_PATH environment a real session gets, so the
    // listing talks to the adb this app discovered.
    command.envs(build_scrcpy_env(
        &ScrcpyConfig::new(key.0.as_str()),
        adb.as_deref(),
        server.as_deref(),
    ));
    win32::hide_console(&mut command);

    let output = tokio::time::timeout(CAMERA_LIST_TIMEOUT, command.output()).await;
    let cameras: Vec<CameraOption> = match output {
        Ok(Ok(output)) => {
            let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
            text.push('\n');
            text.push_str(&String::from_utf8_lossy(&output.stderr));
            parse_camera_list(&text)
                .into_iter()
                .map(|camera| CameraOption {
                    id: camera.id,
                    facing: camera.facing,
                    size: camera.size,
                })
                .collect()
        }
        Ok(Err(error)) => {
            bus.log(
                LogLevel::Warn,
                "scrcpy",
                format!("camera list failed for {}: {error}", to_single_line(&key.0)),
            );
            Vec::new()
        }
        Err(_) => {
            bus.log(
                LogLevel::Warn,
                "scrcpy",
                format!("camera list timed out for {}", key.0),
            );
            Vec::new()
        }
    };
    if cameras.is_empty() {
        bus.log(
            LogLevel::Info,
            "scrcpy",
            format!(
                "no cameras reported for {}; the picker keeps its presets",
                key.0
            ),
        );
    } else {
        let detail = cameras
            .iter()
            .map(|camera| format!("{} {} ({})", camera.facing, camera.size, camera.id))
            .collect::<Vec<_>>()
            .join(", ");
        bus.log(
            LogLevel::Info,
            "scrcpy",
            format!("{} camera(s) on {}: {detail}", cameras.len(), key.0),
        );
    }
    bus.event(AppEvent::CamerasListed { key, cameras });
}

async fn restart_adb(
    adb: Option<PathBuf>,
    bus: EventBus,
    gate: Arc<tokio::sync::Mutex<()>>,
    refresh: Arc<Notify>,
) {
    let Some(adb) = adb else {
        bus.log(
            LogLevel::Error,
            "adb",
            "restart adb needs adb, which was not found",
        );
        bus.event(AppEvent::AdbRestarted {
            ok: false,
            detail: String::from("adb was not found"),
        });
        return;
    };
    bus.log(
        LogLevel::Info,
        "adb",
        "restarting adb: kill-server, then start-server",
    );
    let guard = gate.lock().await;
    let mut failure = None;
    for (args, label) in [
        (adb_args::kill_server_args(), "kill-server"),
        (adb_args::start_server_args(), "start-server"),
    ] {
        match run_adb(&adb, args, ADB_TIMEOUT).await {
            Ok(text) => {
                let detail = to_single_line(text.trim());
                if detail.is_empty() {
                    bus.log(LogLevel::Info, "adb", format!("{label}: ok"));
                } else {
                    bus.log(LogLevel::Info, "adb", format!("{label}: {detail}"));
                }
            }
            Err(error) => {
                let line = to_single_line(&error);
                bus.log(LogLevel::Error, "adb", format!("{label} failed: {line}"));
                failure = Some(format!("{label}: {line}"));
            }
        }
    }
    drop(guard);
    refresh.notify_waiters();
    // The outcome reaches the user as a toast: the device list refills by
    // itself, so nothing else on screen would say whether this worked.
    match failure {
        None => {
            bus.log(
                LogLevel::Info,
                "adb",
                "adb server restarted; other adb clients were interrupted",
            );
            bus.event(AppEvent::AdbRestarted {
                ok: true,
                detail: String::new(),
            });
        }
        Some(detail) => bus.event(AppEvent::AdbRestarted { ok: false, detail }),
    }
}

// ---------------------------------------------------------------------------
// Device session actor
// ---------------------------------------------------------------------------

enum SessionMsg {
    Start {
        generation: u64,
        draft: Draft,
    },
    Stop {
        generation: u64,
    },
    SetRecording {
        generation: u64,
        on: bool,
        path: String,
    },
    Restart {
        generation: u64,
        draft: Draft,
    },
    CopyArgs,
    /// New tool paths after the first-run install; a live session keeps its
    /// already-spawned process, later launches use these.
    Tools(Tools),
    Shutdown {
        ack: Option<oneshot::Sender<()>>,
    },
    Observed {
        id: u64,
    },
    StopDeadline {
        id: u64,
    },
    StopHardDeadline {
        id: u64,
    },
    Exited {
        id: u64,
        code: Option<i32>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LivePhase {
    Starting,
    Running,
}

struct Stop {
    generation: u64,
    reason: StopReason,
}

enum StopReason {
    /// The user asked to stop; the completion is `Stopped { generation }`.
    User,
    /// Recording flipped: stop, then start again with `--record` or without.
    Recording { on: bool, directory: PathBuf },
    /// "Restart and apply": stop, then start with the new draft.
    Reconfigure { draft: Draft },
}

struct Live {
    id: u64,
    generation: u64,
    started_at: Instant,
    pid: u32,
    /// Windows: the Job Object that owns the tree. Unread on Unix, where the
    /// process group replaces it.
    #[cfg_attr(unix, allow(dead_code))]
    job: Option<win32::SessionJob>,
    /// Whether `AssignProcessToJobObject` succeeded.
    #[cfg_attr(unix, allow(dead_code))]
    contained: bool,
    /// Unix: the process group `setsid` created (pid == pgid). Always `None`
    /// on Windows, where the Job Object is the containment.
    #[cfg_attr(not(unix), allow(dead_code))]
    group: Option<win32::ProcessGroup>,
    /// Unix: where this session's group stop stands. Windows never reads it.
    #[cfg_attr(not(unix), allow(dead_code))]
    group_stop: win32::GroupStopPhase,
    draft: Draft,
    args: Vec<String>,
    recording: bool,
    record_path: Option<PathBuf>,
    /// `Some(on)` when this session is a recording restart: the observation
    /// window ends with a `Recording` event instead of `Started`.
    toggle: Option<bool>,
    phase: LivePhase,
    stop: Option<Stop>,
    tail: Arc<Mutex<VecDeque<String>>>,
    readers: Vec<tokio::task::JoinHandle<()>>,
}

impl Live {
    /// The identity the shared pid table holds for this session.
    fn pid_entry(&self) -> SessionPid {
        SessionPid {
            pid: self.pid,
            generation: self.generation,
        }
    }
}

struct Actor {
    key: DeviceKey,
    bus: EventBus,
    tools: Tools,
    /// The shared pid table: the only way the UI thread can reach this actor.
    pids: Arc<PidTable>,
    tx: mpsc::UnboundedSender<SessionMsg>,
    live: Option<Live>,
    next_id: u64,
}

fn spawn_actor(
    key: DeviceKey,
    bus: EventBus,
    tools: Tools,
    pids: Arc<PidTable>,
) -> mpsc::UnboundedSender<SessionMsg> {
    let (tx, rx) = mpsc::unbounded_channel();
    let actor = Actor {
        key,
        bus,
        tools,
        pids,
        tx: tx.clone(),
        live: None,
        next_id: 0,
    };
    tokio::spawn(actor.run(rx));
    tx
}

impl Actor {
    async fn run(mut self, mut rx: mpsc::UnboundedReceiver<SessionMsg>) {
        while let Some(message) = rx.recv().await {
            match message {
                SessionMsg::Start { generation, draft } => self.start(generation, draft).await,
                SessionMsg::Stop { generation } => self.stop(generation).await,
                SessionMsg::SetRecording {
                    generation,
                    on,
                    path,
                } => self.set_recording(generation, on, path).await,
                SessionMsg::Restart { generation, draft } => self.restart(generation, draft).await,
                SessionMsg::CopyArgs => self.copy_args(),
                SessionMsg::Tools(tools) => self.tools = tools,
                SessionMsg::Observed { id } => self.observed(id),
                SessionMsg::StopDeadline { id } => self.stop_deadline(id),
                SessionMsg::StopHardDeadline { id } => self.stop_hard_deadline(id),
                SessionMsg::Exited { id, code } => self.exited(id, code).await,
                SessionMsg::Shutdown { ack } => {
                    self.terminate_now();
                    if let Some(ack) = ack {
                        let _ = ack.send(());
                    }
                    return;
                }
            }
        }
    }

    // ---- Start ----------------------------------------------------------

    async fn start(&mut self, generation: u64, draft: Draft) {
        if self.live.is_some() {
            // The UI is authoritative: a Start it sent means the previous
            // session is over from its point of view. Never reject it into a
            // dead end; drop the tracked process and launch the new one.
            self.bus.log(
                LogLevel::Warn,
                "desk",
                format!(
                    "{}: start at generation {generation} replaced a session the actor still tracked",
                    self.key.0
                ),
            );
            self.terminate_now();
        }
        let (config, record_path) = initial_config(&self.key.0, &draft);
        self.launch(generation, draft, config, record_path, None)
            .await;
    }

    async fn launch(
        &mut self,
        generation: u64,
        draft: Draft,
        config: ScrcpyConfig,
        record_path: Option<PathBuf>,
        toggle: Option<bool>,
    ) -> bool {
        let Some(scrcpy) = self.tools.scrcpy.clone() else {
            self.fail_start(generation, toggle, tool_failure("scrcpy"));
            return false;
        };
        if self.tools.adb.is_none() {
            self.fail_start(generation, toggle, tool_failure("adb"));
            return false;
        }

        let build = build_scrcpy_args(&config);
        for warning in &build.warnings {
            self.bus.log(
                LogLevel::Warn,
                "scrcpy",
                format!("{}: {}", warning.field, warning.message),
            );
        }
        let args = build.args_lossy();
        let mut command = tokio::process::Command::new(&scrcpy);
        command.args(&build.args);
        command.stdin(std::process::Stdio::null());
        command.stdout(std::process::Stdio::piped());
        command.stderr(std::process::Stdio::piped());
        command.envs(build_scrcpy_env(
            &config,
            self.tools.adb.as_deref(),
            self.tools.server.as_deref(),
        ));
        win32::hide_console(&mut command);
        // Unix: a new session and process group, so one signal reaches the
        // whole tree. Windows: nothing — the Job Object below contains it
        // (§4.7). The helper is a no-op there, so no cfg is needed here.
        win32::isolate_session(&mut command);

        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                let classified = if error.kind() == io::ErrorKind::NotFound {
                    tool_failure("scrcpy")
                } else {
                    diagnostics::classify_launch_failure(
                        &format!("failed to start scrcpy: {error}"),
                        Some(1),
                    )
                };
                self.fail_start(generation, toggle, classified);
                return false;
            }
        };
        let pid = child.id().unwrap_or(0);
        self.next_id += 1;
        let id = self.next_id;
        // Unix: `setsid` in the child makes the pid the group id; recorded once
        // and reused by every stop path (see `ProcessGroup`).
        let group = win32::session_group(pid);

        let (job, contained) = match win32::SessionJob::create() {
            Ok(job) => match job.assign_child(&child) {
                Ok(()) => (Some(job), true),
                Err(error) => {
                    self.bus.log(
                        LogLevel::Warn,
                        "desk",
                        format!(
                            "Job Object assignment failed ({error}); stopping falls back to PID termination"
                        ),
                    );
                    (Some(job), false)
                }
            },
            Err(error) => {
                self.bus.log(
                    LogLevel::Warn,
                    "desk",
                    format!("no Job Object for this session ({error}); orphan cleanup is weaker"),
                );
                (None, false)
            }
        };

        let tail = Arc::new(Mutex::new(VecDeque::new()));
        let mut readers = Vec::new();
        if let Some(stdout) = child.stdout.take() {
            readers.push(tokio::spawn(read_stream(
                stdout,
                self.bus.clone(),
                tail.clone(),
            )));
        }
        if let Some(stderr) = child.stderr.take() {
            readers.push(tokio::spawn(read_stream(
                stderr,
                self.bus.clone(),
                tail.clone(),
            )));
        }

        let watcher_tx = self.tx.clone();
        tokio::spawn(async move {
            let code = child.wait().await.ok().and_then(|status| status.code());
            let _ = watcher_tx.send(SessionMsg::Exited { id, code });
        });

        self.bus.log(
            LogLevel::Debug,
            "desk",
            format!("spawn {} {}", scrcpy.display(), args.join(" ")),
        );
        self.bus.log(
            LogLevel::Info,
            "scrcpy",
            format!(
                "started pid {pid}; observing {} ms",
                OBSERVATION.as_millis()
            ),
        );

        let recording = config.record;
        self.live = Some(Live {
            id,
            generation,
            started_at: Instant::now(),
            pid,
            job,
            contained,
            group,
            group_stop: win32::GroupStopPhase::Idle,
            draft,
            args,
            recording,
            record_path,
            toggle,
            phase: LivePhase::Starting,
            stop: None,
            tail,
            readers,
        });
        // Publish the pid now: a recenter during the observation window moves
        // the window the process already created, and every later relaunch
        // overwrites this slot with its own pid.
        self.pids.register(&self.key.0, pid, generation);
        self.schedule(SessionMsg::Observed { id }, OBSERVATION);
        true
    }

    /// Reports a failed spawn/observation as the event the UI can accept.
    fn fail_start(&self, generation: u64, toggle: Option<bool>, classified: ClassifiedError) {
        if toggle.is_some() {
            // The UI never left Running for a recording restart, so it cannot
            // consume `StartFailed`; clearing the session is the honest state.
            self.bus.event(AppEvent::Stopped {
                key: self.key.clone(),
                generation,
            });
        } else {
            self.bus.event(AppEvent::StartFailed {
                key: self.key.clone(),
                generation,
                message: classified.english_message(),
            });
        }
        self.bus.log(
            LogLevel::Error,
            "desk",
            format!(
                "start failed [{}]: {}",
                classified.code.as_str(),
                classified.excerpt
            ),
        );
    }

    fn observed(&mut self, id: u64) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        if live.id != id || live.phase != LivePhase::Starting || live.stop.is_some() {
            return;
        }
        live.phase = LivePhase::Running;
        if let Some(on) = live.toggle {
            self.bus.event(AppEvent::Recording {
                key: self.key.clone(),
                generation: live.generation,
                on,
            });
            match (&live.record_path, on) {
                (Some(path), true) => self.bus.log(
                    LogLevel::Info,
                    "recorder",
                    format!("recording → {}", path.display()),
                ),
                (Some(path), false) => self.bus.log(
                    LogLevel::Info,
                    "recorder",
                    format!("recording stopped; file kept at {}", path.display()),
                ),
                (None, _) => {}
            }
        } else {
            self.bus.event(AppEvent::Started {
                key: self.key.clone(),
                generation: live.generation,
                at: live.started_at,
            });
            // The reducer's `Started` has no recording flag; a session launched
            // with the "record to" box ticked announces it separately.
            if live.recording {
                self.bus.event(AppEvent::Recording {
                    key: self.key.clone(),
                    generation: live.generation,
                    on: true,
                });
                if let Some(path) = &live.record_path {
                    self.bus.log(
                        LogLevel::Info,
                        "recorder",
                        format!("recording → {}", path.display()),
                    );
                }
            }
            self.bus.log(
                LogLevel::Info,
                "desk",
                format!(
                    "session {} running (generation {})",
                    self.key.0, live.generation
                ),
            );
        }
    }

    // ---- Stop -----------------------------------------------------------

    async fn stop(&mut self, generation: u64) {
        if self.live.is_none() {
            // Nothing left to stop: answer with the stop generation the UI is
            // waiting for. `Stopped` is idempotent in the reducer.
            self.bus.event(AppEvent::Stopped {
                key: self.key.clone(),
                generation,
            });
            return;
        }
        let Some(current) = self.live.as_ref().map(|live| live.generation) else {
            return;
        };
        if generation < current {
            // The UI mints increasing generations; anything older is a stale
            // command and must not be allowed to finish the *current* session.
            self.bus.log(
                LogLevel::Warn,
                "desk",
                format!("ignored a stop at generation {generation}; the live session is {current}"),
            );
            return;
        }
        let pending = self
            .live
            .as_ref()
            .and_then(|live| live.stop.as_ref().map(|stop| stop.generation));
        if let Some(pending_generation) = pending {
            // A newer stop supersedes a pending recording/reconfigure restart.
            if generation > pending_generation
                && let Some(live) = self.live.as_mut()
                && let Some(stop) = live.stop.as_mut()
            {
                stop.generation = generation;
                stop.reason = StopReason::User;
            }
            return;
        }
        let Some(live) = self.live.as_mut() else {
            return;
        };
        let id = live.id;
        live.stop = Some(Stop {
            generation,
            reason: StopReason::User,
        });
        self.bus.log(
            LogLevel::Info,
            "desk",
            format!(
                "stop requested for {} (generation {generation})",
                self.key.0
            ),
        );
        self.begin_stop(id).await;
    }

    async fn set_recording(&mut self, generation: u64, on: bool, path: String) {
        let Some(live) = self.live.as_ref() else {
            self.bus
                .log(LogLevel::Warn, "recorder", "no live session to record");
            return;
        };
        if live.generation != generation {
            self.bus.log(
                LogLevel::Warn,
                "recorder",
                format!("recording toggle for a stale generation {generation}"),
            );
            return;
        }
        if live.phase != LivePhase::Running || live.stop.is_some() {
            self.bus.log(
                LogLevel::Warn,
                "recorder",
                "recording needs a running session that is not already stopping",
            );
            return;
        }
        if live.recording == on {
            self.bus.event(AppEvent::Recording {
                key: self.key.clone(),
                generation,
                on,
            });
            return;
        }
        let directory = if path.trim().is_empty() {
            PathBuf::from(Draft::default().record_path)
        } else {
            PathBuf::from(path.trim())
        };
        let id = live.id;
        if let Some(live) = self.live.as_mut() {
            live.stop = Some(Stop {
                generation,
                reason: StopReason::Recording { on, directory },
            });
        }
        self.bus.log(
            LogLevel::Info,
            "recorder",
            if on {
                "recording on: restarting the session with --record"
            } else {
                "recording off: restarting the session without --record"
            },
        );
        self.begin_stop(id).await;
    }

    async fn restart(&mut self, generation: u64, draft: Draft) {
        let Some(live) = self.live.as_ref() else {
            self.bus
                .log(LogLevel::Warn, "desk", "restart needs a running session");
            return;
        };
        if live.generation != generation || live.phase != LivePhase::Running || live.stop.is_some()
        {
            self.bus.log(
                LogLevel::Warn,
                "desk",
                "restart ignored: the session is stale, starting or already stopping",
            );
            return;
        }
        let id = live.id;
        if let Some(live) = self.live.as_mut() {
            live.stop = Some(Stop {
                generation,
                reason: StopReason::Reconfigure { draft },
            });
        }
        self.bus.log(
            LogLevel::Info,
            "desk",
            "restarting the session with the current launch settings",
        );
        self.begin_stop(id).await;
    }

    /// Graceful first, Windows: ask the mirror window to close, then wait
    /// [`win32::GRACEFUL_STOP`] before the force-kill deadline.
    #[cfg(not(unix))]
    async fn begin_stop(&mut self, id: u64) {
        let Some(live) = self.live.as_ref() else {
            return;
        };
        let pid = live.pid;
        let windows = tokio::task::spawn_blocking(move || win32::close_windows_for_pid(pid))
            .await
            .unwrap_or(0);
        if windows > 0 {
            self.bus.log(
                LogLevel::Info,
                "desk",
                format!(
                    "asked {windows} mirror window(s) to close; waiting up to {} s",
                    win32::GRACEFUL_STOP.as_secs()
                ),
            );
        } else {
            self.bus.log(
                LogLevel::Warn,
                "desk",
                format!(
                    "no mirror window found; waiting up to {} s for scrcpy to exit",
                    win32::GRACEFUL_STOP.as_secs()
                ),
            );
        }
        self.schedule(SessionMsg::StopDeadline { id }, win32::GRACEFUL_STOP);
    }

    /// Graceful first, Unix: SIGINT to the process group `setsid` created
    /// (scheme §4.3/§4.7), then the same [`win32::GRACEFUL_STOP`] budget as the
    /// Windows `WM_CLOSE` path.
    #[cfg(unix)]
    async fn begin_stop(&mut self, id: u64) {
        let Some(live) = self.live.as_ref() else {
            return;
        };
        let pid = live.pid;
        let group = live.group;
        let (next, action) = win32::group_stop_action(win32::GroupStopPhase::Idle);
        let win32::GroupStopAction::Signal { signal, wait } = action else {
            return;
        };
        match group {
            Some(group) => {
                self.bus.log(
                    LogLevel::Info,
                    "desk",
                    format!(
                        "asked process group {} to stop (SIGINT); waiting up to {} s",
                        group.id(),
                        wait.as_secs()
                    ),
                );
                if let Err(error) = win32::signal_group(group, signal) {
                    self.bus.log(
                        LogLevel::Warn,
                        "desk",
                        format!("could not signal process group {}: {error}", group.id()),
                    );
                }
            }
            None => self.bus.log(
                LogLevel::Warn,
                "desk",
                format!(
                    "no process group recorded for pid {pid}; waiting up to {} s for scrcpy to exit",
                    wait.as_secs()
                ),
            ),
        }
        if let Some(live) = self.live.as_mut() {
            live.group_stop = next;
        }
        self.schedule(SessionMsg::StopDeadline { id }, wait);
    }

    /// The graceful budget ran out, Windows: terminate the job or the pid and
    /// give the kill [`win32::FORCE_STOP`] to land.
    #[cfg(not(unix))]
    fn stop_deadline(&mut self, id: u64) {
        let Some(live) = self.live.as_ref() else {
            return;
        };
        if live.id != id || live.stop.is_none() {
            return;
        }
        let terminated = if live.contained {
            live.job
                .as_ref()
                .map(|job| job.terminate().is_ok())
                .unwrap_or(false)
        } else {
            false
        };
        let pid = live.pid;
        if !terminated {
            let _ = win32::terminate_pid(pid);
        }
        self.bus.log(
            LogLevel::Warn,
            "desk",
            "graceful stop timed out; terminating the process tree",
        );
        self.schedule(SessionMsg::StopHardDeadline { id }, win32::FORCE_STOP);
    }

    /// The graceful budget ran out, Unix: SIGKILL the whole group and give it
    /// [`win32::FORCE_STOP`] before reporting `StopFailed`.
    #[cfg(unix)]
    fn stop_deadline(&mut self, id: u64) {
        let Some((live_id, stopping, pid, group, phase)) = self.live.as_ref().map(|live| {
            (
                live.id,
                live.stop.is_some(),
                live.pid,
                live.group,
                live.group_stop,
            )
        }) else {
            return;
        };
        if live_id != id || !stopping {
            return;
        }
        let (next, action) = win32::group_stop_action(phase);
        let win32::GroupStopAction::Signal { signal, wait } = action else {
            return;
        };
        if let Some(live) = self.live.as_mut() {
            live.group_stop = next;
        }
        match group {
            Some(group) => {
                self.bus.log(
                    LogLevel::Warn,
                    "desk",
                    format!(
                        "graceful stop timed out; killing process group {} (SIGKILL)",
                        group.id()
                    ),
                );
                if let Err(error) = win32::signal_group(group, signal) {
                    self.bus.log(
                        LogLevel::Warn,
                        "desk",
                        format!("could not kill process group {}: {error}", group.id()),
                    );
                }
            }
            None => {
                // No group was recorded (pid unavailable at spawn): fall back
                // to the single process.
                win32::terminate_group(pid, None);
                self.bus.log(
                    LogLevel::Warn,
                    "desk",
                    format!("graceful stop timed out; no process group for pid {pid}"),
                );
            }
        }
        self.schedule(SessionMsg::StopHardDeadline { id }, wait);
    }

    fn stop_hard_deadline(&mut self, id: u64) {
        let Some(live) = self.live.as_ref() else {
            return;
        };
        if live.id != id {
            return;
        }
        let Some(stop) = live.stop.as_ref() else {
            return;
        };
        let generation = stop.generation;
        self.pids.remove_if(&self.key.0, live.pid_entry());
        self.live = None;
        self.bus.event(AppEvent::StopFailed {
            key: self.key.clone(),
            generation,
            message: String::from("scrcpy did not exit after the process tree was terminated"),
        });
        self.bus.log(
            LogLevel::Error,
            "desk",
            "stop failed: scrcpy is still running after a forced termination",
        );
    }

    // ---- Process exit ---------------------------------------------------

    async fn exited(&mut self, id: u64, code: Option<i32>) {
        let Some(mut live) = self.live.take() else {
            return;
        };
        if live.id != id {
            // A late exit from a replaced session: keep the current one.
            self.live = Some(live);
            return;
        }
        // The exact entry is gone; a relaunch below publishes its own pid.
        self.pids.remove_if(&self.key.0, live.pid_entry());
        // Let the pipe readers drain so the classification sees the last lines.
        for reader in live.readers {
            let _ = tokio::time::timeout(Duration::from_millis(250), reader).await;
        }
        let tail = live
            .tail
            .lock()
            .map(|tail| tail.iter().cloned().collect::<Vec<_>>().join("\n"))
            .unwrap_or_default();
        let outcome = ExitOutcome::from_code(code);
        let stop = live.stop.take();

        match stop {
            Some(Stop {
                generation,
                reason: StopReason::User,
            }) => {
                self.bus.event(AppEvent::Stopped {
                    key: self.key.clone(),
                    generation,
                });
                self.bus.log(
                    LogLevel::Info,
                    "desk",
                    format!("session {} stopped (generation {generation})", self.key.0),
                );
                self.log_exit(&outcome, code, true);
            }
            Some(Stop {
                generation: _,
                reason: StopReason::Recording { on, directory },
            }) => {
                self.bus.log(
                    LogLevel::Info,
                    "recorder",
                    if on {
                        "session stopped for a recording restart"
                    } else {
                        "session stopped to end the recording"
                    },
                );
                let (config, record_path) =
                    recording_config(&self.key.0, &live.draft, on, &directory);
                if !self
                    .launch(
                        live.generation,
                        live.draft.clone(),
                        config,
                        record_path,
                        Some(on),
                    )
                    .await
                {
                    // The UI is still running; clear it so the failure is visible.
                    self.bus.event(AppEvent::Stopped {
                        key: self.key.clone(),
                        generation: live.generation,
                    });
                }
            }
            Some(Stop {
                generation: _,
                reason: StopReason::Reconfigure { draft },
            }) => {
                self.bus.log(
                    LogLevel::Info,
                    "desk",
                    "session stopped to apply the new launch settings",
                );
                let (config, record_path) = initial_config(&self.key.0, &draft);
                if !self
                    .launch(live.generation, draft, config, record_path, None)
                    .await
                {
                    self.bus.event(AppEvent::Stopped {
                        key: self.key.clone(),
                        generation: live.generation,
                    });
                }
            }
            None => match live.phase {
                LivePhase::Starting => {
                    let classified = diagnostics::classify_launch_failure(&tail, code);
                    self.fail_start(live.generation, live.toggle, classified);
                    self.log_exit(&outcome, code, false);
                }
                LivePhase::Running => {
                    self.bus.event(AppEvent::Stopped {
                        key: self.key.clone(),
                        generation: live.generation,
                    });
                    self.bus.log(
                        LogLevel::Warn,
                        "desk",
                        format!("session {} ended on its own", self.key.0),
                    );
                    self.log_exit(&outcome, code, false);
                    if outcome.meaning.is_error() {
                        let classified = diagnostics::classify_launch_failure(&tail, code);
                        self.bus.log(
                            LogLevel::Error,
                            "desk",
                            format!(
                                "exit classified as [{}]: {}",
                                classified.code.as_str(),
                                classified.excerpt
                            ),
                        );
                    }
                }
            },
        }
    }

    fn log_exit(&self, outcome: &ExitOutcome, code: Option<i32>, expected: bool) {
        let code = code
            .map(|code| code.to_string())
            .unwrap_or_else(|| String::from("signal"));
        let level = if expected || !outcome.meaning.is_error() {
            LogLevel::Info
        } else {
            LogLevel::Error
        };
        self.bus.log(
            level,
            "scrcpy",
            format!("exit code {code} ({})", outcome.meaning.as_str()),
        );
    }

    fn copy_args(&self) {
        match self.live.as_ref() {
            Some(live) if !live.args.is_empty() => {
                self.bus.log(
                    LogLevel::Info,
                    "desk",
                    format!("scrcpy arguments: {}", live.args.join(" ")),
                );
            }
            _ => self.bus.log(
                LogLevel::Info,
                "desk",
                "no live session; the argv is logged when a session starts",
            ),
        }
    }

    fn terminate_now(&mut self) {
        let Some(live) = self.live.take() else {
            return;
        };
        self.pids.remove_if(&self.key.0, live.pid_entry());
        #[cfg(not(unix))]
        {
            let killed = if live.contained {
                live.job
                    .as_ref()
                    .map(|job| job.terminate().is_ok())
                    .unwrap_or(false)
            } else {
                false
            };
            if !killed {
                let _ = win32::terminate_pid(live.pid);
            }
        }
        // Unix: kill the group so scrcpy's children cannot outlive the session
        // on shutdown or a replacement start (scheme §4.3, §4.7).
        #[cfg(unix)]
        win32::terminate_group(live.pid, live.group);
    }

    fn schedule(&self, message: SessionMsg, after: Duration) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            sleep(after).await;
            let _ = tx.send(message);
        });
    }
}

/// Reads scrcpy's stdout/stderr line by line, cleans each line and forwards it.
async fn read_stream(
    stream: impl AsyncRead + Unpin + Send + 'static,
    bus: EventBus,
    tail: Arc<Mutex<VecDeque<String>>>,
) {
    let mut lines = BufReader::new(stream).lines();
    while let Ok(Some(raw)) = lines.next_line().await {
        let Some(parsed) = parse_log_line(&raw) else {
            continue;
        };
        if let Ok(mut tail) = tail.lock() {
            if tail.len() >= TAIL_LINES {
                tail.pop_front();
            }
            tail.push_back(parsed.text.clone());
        }
        bus.log(map_level(parsed.level), "scrcpy", parsed.text);
    }
}

fn map_level(level: CoreLogLevel) -> LogLevel {
    match level {
        CoreLogLevel::Info => LogLevel::Info,
        CoreLogLevel::Warn => LogLevel::Warn,
        CoreLogLevel::Error => LogLevel::Error,
        CoreLogLevel::Debug => LogLevel::Debug,
        CoreLogLevel::Other => LogLevel::Info,
    }
}

fn tool_failure(tool: &str) -> ClassifiedError {
    diagnostics::classify_error(&format!("{tool} executable not found"))
}

// ---------------------------------------------------------------------------
// Draft -> ScrcpyConfig -> argv
// ---------------------------------------------------------------------------

/// Maps the UI draft onto the core launch model.
///
/// `Preset` is a UI-only convenience (it changes the values below); it never
/// reaches the engine. `record_path` is left as typed here; the caller resolves
/// a directory into a timestamped file before spawning.
///
/// Mode mapping (scheme §6 Phase 3): the core has one three-way
/// `session_mode` plus a separate `otg` flag, and it only reads the camera or
/// virtual-display fields in the matching mode. Values that cannot be expressed
/// (a non-numeric camera id) become "engine default"; conflicting combinations
/// are left to the core's warnings instead of being re-checked here.
pub fn config_from_draft(serial: &str, draft: &Draft) -> ScrcpyConfig {
    let mut config = ScrcpyConfig::new(serial);
    config.max_size = draft.max_size.value();
    config.max_fps = Some(draft.fps.value());
    config.video_bit_rate = Some(draft.bitrate.value().to_string());
    config.video_codec = Some(draft.codec.value().to_string());
    match draft.audio {
        AudioMode::Opus128 => {
            config.audio = true;
            config.audio_codec = Some(String::from("opus"));
            config.audio_bit_rate = Some(String::from("128K"));
        }
        AudioMode::Opus64 => {
            config.audio = true;
            config.audio_codec = Some(String::from("opus"));
            config.audio_bit_rate = Some(String::from("64K"));
        }
        AudioMode::Off => {
            config.audio = false;
            config.audio_codec = None;
            config.audio_bit_rate = None;
        }
    }
    config.stay_awake = draft.keep_awake;
    config.turn_screen_off = draft.turn_screen_off;
    config.no_control = draft.read_only;
    config.always_on_top = draft.always_on_top;
    config.fullscreen = draft.fullscreen;
    config.record = draft.record;
    if draft.record {
        let path = draft.record_path.trim();
        if !path.is_empty() {
            config.record_path = Some(PathBuf::from(path));
        }
    }

    config.session_mode = match draft.mode {
        LaunchMode::Mirror | LaunchMode::Otg => SessionMode::Mirror,
        LaunchMode::Camera => SessionMode::Camera,
        LaunchMode::VirtualDisplay => SessionMode::Desktop,
    };
    config.otg = draft.mode == LaunchMode::Otg;
    if config.otg {
        // OTG is AOA keyboard/mouse injection: scrcpy drops it without a HID
        // device and refuses `--no-control` next to it, so OTG owns both. No
        // uhid flag is emitted (the core returns before those lines).
        config.hid_keyboard = true;
        config.hid_mouse = true;
        config.no_control = false;
    }

    if draft.mode == LaunchMode::Camera {
        config.camera_facing = draft.camera_facing.value().map(String::from);
        config.camera_size = draft.camera_size_value();
        config.camera_id = draft.camera_id_value();
        config.camera_high_speed = draft.camera_high_speed;
        config.camera_torch = draft.camera_torch;
        config.camera_zoom = draft.camera_zoom_value();
    }

    if draft.mode == LaunchMode::VirtualDisplay {
        if let Some((width, height)) = draft.new_display_size.dimensions() {
            config.vd_width = Some(width);
            config.vd_height = Some(height);
        }
        config.flex_display = draft.flex_display_effective();
        config.no_vd_system_decorations = !draft.system_decorations;
        config.start_app = draft.start_app_value();
    }

    config
}

/// The copy-ready scrcpy command for a draft, built by the core exactly as a
/// start would be (scheme §3.4): the same mapping, the same validation, and
/// the recording directory resolved to the file the supervisor will write.
/// Returns the quoted command line and the core's warning messages.
pub fn command_preview(serial: &str, draft: &Draft) -> (String, Vec<String>) {
    let mut config = config_from_draft(serial, draft);
    if config.record {
        let raw = config
            .record_path
            .clone()
            .unwrap_or_else(|| PathBuf::from(Draft::default().record_path));
        config.record_path = Some(record_target(&raw, serial));
    }
    let build = build_scrcpy_args(&config);
    let mut line = String::from("scrcpy");
    for arg in build.args_lossy().iter().map(|arg| quote_arg(arg)) {
        line.push(' ');
        line.push_str(&arg);
    }
    let warnings = build
        .warnings
        .iter()
        .map(|warning| warning.message.clone())
        .collect();
    (line, warnings)
}

/// Quotes one argument for a copied command line: bare when it has no spaces
/// or quotes, double-quoted (with the escapes a Windows command line needs)
/// otherwise.
fn quote_arg(arg: &str) -> String {
    if !arg.is_empty()
        && !arg
            .chars()
            .any(|ch| ch.is_whitespace() || "\"'&|<>^".contains(ch))
    {
        return arg.to_string();
    }
    let mut quoted = String::from("\"");
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                for _ in 0..backslashes {
                    quoted.push('\\');
                }
                backslashes = 0;
                quoted.push('\\');
                quoted.push('"');
            }
            _ => {
                for _ in 0..backslashes {
                    quoted.push('\\');
                }
                backslashes = 0;
                quoted.push(ch);
            }
        }
    }
    // Backslashes at the end would escape the closing quote.
    for _ in 0..backslashes {
        quoted.push('\\');
    }
    quoted.push('"');
    quoted
}

/// A directory becomes `scrcpy_<serial>_<stamp>.mkv`; a file path is kept.
fn record_target(raw: &Path, serial: &str) -> PathBuf {
    if raw.extension().is_some() {
        raw.to_path_buf()
    } else {
        suggested_record_path(raw, serial, &win32::local_stamp(), Some("mkv"))
    }
}

fn ensure_parent(path: &Path) {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        eprintln!(
            "scrcpy-desk: could not create {}: {error}",
            parent.display()
        );
    }
}

fn initial_config(serial: &str, draft: &Draft) -> (ScrcpyConfig, Option<PathBuf>) {
    let mut config = config_from_draft(serial, draft);
    let mut record_path = None;
    if config.record {
        let raw = config
            .record_path
            .clone()
            .unwrap_or_else(|| PathBuf::from(Draft::default().record_path));
        let file = record_target(&raw, serial);
        ensure_parent(&file);
        config.record_path = Some(file.clone());
        record_path = Some(file);
    }
    (config, record_path)
}

fn recording_config(
    serial: &str,
    draft: &Draft,
    on: bool,
    directory: &Path,
) -> (ScrcpyConfig, Option<PathBuf>) {
    let mut config = config_from_draft(serial, draft);
    config.record = on;
    let mut record_path = None;
    if on {
        let fallback = Draft::default().record_path;
        let directory = if directory.as_os_str().is_empty() {
            Path::new(&fallback)
        } else {
            directory
        };
        let file = suggested_record_path(directory, serial, &win32::local_stamp(), Some("mkv"));
        ensure_parent(&file);
        config.record_path = Some(file.clone());
        record_path = Some(file);
    } else {
        config.record_path = None;
    }
    (config, record_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Bitrate, CameraFacing, Codec, DisplaySize, Fps, LaunchMode, MaxSize};

    fn args(config: &ScrcpyConfig) -> Vec<String> {
        build_scrcpy_args(config).args_lossy()
    }

    fn has_prefix(args: &[String], prefix: &str) -> bool {
        args.iter().any(|arg| arg.starts_with(prefix))
    }

    // ---- pid table (the recenter query) ---------------------------------

    #[test]
    fn the_pid_table_tracks_one_session_per_serial() {
        let table = PidTable::new();
        assert_eq!(table.get("SERIAL"), None);

        assert_eq!(table.register("SERIAL", 4242, 7), None);
        assert_eq!(
            table.get("SERIAL"),
            Some(SessionPid {
                pid: 4242,
                generation: 7
            })
        );
        // A relaunch replaces the slot, and readers never see the old process.
        assert_eq!(
            table.register("SERIAL", 5252, 8),
            Some(SessionPid {
                pid: 4242,
                generation: 7
            })
        );
        assert_eq!(
            table.get("SERIAL"),
            Some(SessionPid {
                pid: 5252,
                generation: 8
            })
        );
        assert_eq!(table.get("ANOTHER"), None, "serials do not share a slot");
    }

    /// An exit that arrives late must not erase the session that replaced it.
    #[test]
    fn a_stale_exit_cannot_remove_the_newer_session() {
        let table = PidTable::new();
        table.register("SERIAL", 5252, 8);

        let old = SessionPid {
            pid: 4242,
            generation: 7,
        };
        assert_eq!(table.remove_if("SERIAL", old), None);
        assert_eq!(table.get("SERIAL").map(|session| session.pid), Some(5252));

        let current = SessionPid {
            pid: 5252,
            generation: 8,
        };
        assert_eq!(table.remove_if("SERIAL", current), Some(current));
        assert_eq!(table.get("SERIAL"), None);
        assert_eq!(
            table.remove_if("SERIAL", current),
            None,
            "removal is idempotent"
        );
    }

    /// A recording restart keeps the UI generation but gets a new process;
    /// only the new pid may clear the slot.
    #[test]
    fn a_restart_with_the_same_generation_keeps_the_new_pid() {
        let table = PidTable::new();
        table.register("SERIAL", 4242, 7);
        table.register("SERIAL", 4343, 7);

        let replaced = SessionPid {
            pid: 4242,
            generation: 7,
        };
        assert_eq!(table.remove_if("SERIAL", replaced), None);
        assert_eq!(table.get("SERIAL").map(|session| session.pid), Some(4343));

        let current = SessionPid {
            pid: 4343,
            generation: 7,
        };
        assert_eq!(table.remove_if("SERIAL", current), Some(current));
    }

    #[test]
    fn draft_maps_resolution_fps_bitrate_and_codec_into_argv() {
        let draft = Draft {
            max_size: MaxSize::P720,
            fps: Fps::Fps30,
            bitrate: Bitrate::Mbps24,
            codec: Codec::H265,
            ..Draft::default()
        };

        let config = config_from_draft("ZY22MGW35T", &draft);
        assert_eq!(config.device, "ZY22MGW35T");
        assert_eq!(config.max_size, Some(720));
        assert_eq!(config.max_fps, Some(30));

        let args = args(&config);
        assert!(args.contains(&String::from("--max-size=720")), "{args:?}");
        assert!(args.contains(&String::from("--max-fps=30")), "{args:?}");
        assert!(
            args.contains(&String::from("--video-bit-rate=24000000")),
            "{args:?}"
        );
        assert!(
            args.contains(&String::from("--video-codec=h265")),
            "{args:?}"
        );
        assert!(args.windows(2).any(|pair| pair == ["-s", "ZY22MGW35T"]));
    }

    #[test]
    fn native_size_sends_no_max_size_flag() {
        let draft = Draft::default();
        let config = config_from_draft("SERIAL", &draft);
        let args = args(&config);
        assert!(!has_prefix(&args, "--max-size="), "{args:?}");
        assert!(args.contains(&String::from("--max-fps=60")), "{args:?}");
        assert!(args.contains(&String::from("--stay-awake")), "{args:?}");
        assert!(args.contains(&String::from("--always-on-top")), "{args:?}");
    }

    /// Mirror mode is the default and adds no mode flag at all (scheme §6
    /// Phase 3).
    #[test]
    fn mirror_mode_sends_no_mode_flags() {
        let config = config_from_draft("SERIAL", &Draft::default());
        assert_eq!(config.session_mode, SessionMode::Mirror);
        assert!(!config.otg);
        let args = args(&config);
        for flag in [
            "--otg",
            "--video-source=camera",
            "--flex-display",
            "--no-vd-system-decorations",
        ] {
            assert!(!args.contains(&String::from(flag)), "{flag} in {args:?}");
        }
        assert!(!has_prefix(&args, "--camera-"), "{args:?}");
        assert!(!has_prefix(&args, "--new-display"), "{args:?}");
        assert!(!args.contains(&String::from("--flex-display")), "{args:?}");
    }

    /// Camera mode: `--video-source=camera` plus the facing/size/high-speed
    /// flags, and `--max-fps` becomes `--camera-fps` (the core's rule).
    #[test]
    fn camera_mode_maps_facing_size_and_high_speed() {
        let draft = Draft {
            mode: LaunchMode::Camera,
            camera_facing: CameraFacing::Front,
            camera_size: String::from("1280x720"),
            camera_high_speed: true,
            ..Draft::default()
        };
        let config = config_from_draft("SERIAL", &draft);
        assert_eq!(config.session_mode, SessionMode::Camera);
        assert_eq!(config.camera_facing.as_deref(), Some("front"));
        assert_eq!(config.camera_size.as_deref(), Some("1280x720"));
        assert!(!config.otg);

        let args = args(&config);
        assert!(
            args.contains(&String::from("--video-source=camera")),
            "{args:?}"
        );
        assert!(
            args.contains(&String::from("--camera-facing=front")),
            "{args:?}"
        );
        assert!(
            args.contains(&String::from("--camera-size=1280x720")),
            "{args:?}"
        );
        assert!(
            args.contains(&String::from("--camera-high-speed")),
            "{args:?}"
        );
        assert!(args.contains(&String::from("--camera-fps")), "{args:?}");
        assert!(
            args.windows(2).any(|pair| pair == ["--camera-fps", "60"]),
            "{args:?}"
        );
        assert!(!has_prefix(&args, "--max-size="), "{args:?}");
    }

    /// An explicit id wins over the facing filter; the conflict is the core's
    /// warning, not a second check in the app (scheme §5.3).
    #[test]
    fn a_camera_id_wins_over_the_facing_filter_with_a_core_warning() {
        let draft = Draft {
            mode: LaunchMode::Camera,
            camera_id: String::from("2"),
            camera_facing: CameraFacing::Back,
            ..Draft::default()
        };
        let config = config_from_draft("SERIAL", &draft);
        assert_eq!(config.camera_id, Some(2));

        let build = build_scrcpy_args(&config);
        let args = build.args_lossy();
        assert!(args.contains(&String::from("--camera-id=2")), "{args:?}");
        assert!(!has_prefix(&args, "--camera-facing="), "{args:?}");
        // No explicit size: the core derives it from max_size (or 1920x1080).
        assert!(
            args.contains(&String::from("--camera-size=1920x1080")),
            "{args:?}"
        );
        assert!(
            build
                .warnings
                .iter()
                .any(|warning| warning.code == "camera-id-and-facing"),
            "{:?}",
            build.warnings
        );
    }

    /// Virtual display mode: `--new-display=WxH/DPI` from the preset plus the
    /// flex, decoration and start-app switches.
    #[test]
    fn virtual_display_mode_maps_size_flex_start_app_and_decorations() {
        let draft = Draft {
            mode: LaunchMode::VirtualDisplay,
            new_display_size: DisplaySize::Portrait1080p,
            flex_display: true,
            start_app: String::from("com.example.app"),
            system_decorations: false,
            ..Draft::default()
        };
        let config = config_from_draft("SERIAL", &draft);
        assert_eq!(config.session_mode, SessionMode::Desktop);
        assert_eq!(config.vd_width, Some(1080));
        assert_eq!(config.vd_height, Some(1920));
        assert!(config.flex_display);
        assert!(config.no_vd_system_decorations);
        assert_eq!(config.start_app.as_deref(), Some("com.example.app"));

        let args = args(&config);
        assert!(
            args.contains(&String::from("--new-display=1080x1920/420")),
            "{args:?}"
        );
        assert!(args.contains(&String::from("--flex-display")), "{args:?}");
        assert!(
            args.contains(&String::from("--no-vd-system-decorations")),
            "{args:?}"
        );
        assert!(
            args.contains(&String::from("--start-app=com.example.app")),
            "{args:?}"
        );
    }

    /// `auto` leaves the size to the core and the decorations switch defaults
    /// to scrcpy's "decorations on".
    #[test]
    fn a_default_virtual_display_keeps_the_core_defaults() {
        let draft = Draft {
            mode: LaunchMode::VirtualDisplay,
            ..Draft::default()
        };
        let config = config_from_draft("SERIAL", &draft);
        assert_eq!(config.vd_width, None);
        assert_eq!(config.vd_height, None);
        assert!(!config.flex_display);
        assert!(!config.no_vd_system_decorations);
        assert_eq!(config.start_app, None);

        let args = args(&config);
        assert!(
            args.contains(&String::from("--new-display=1920x1080/420")),
            "{args:?}"
        );
        assert!(!args.contains(&String::from("--no-vd-system-decorations")));
    }

    /// scrcpy refuses `--flex-display` with `--no-control`, so read-only wins
    /// and the flex switch stays off.
    #[test]
    fn read_only_suppresses_flex_display() {
        let draft = Draft {
            mode: LaunchMode::VirtualDisplay,
            flex_display: true,
            read_only: true,
            ..Draft::default()
        };
        let config = config_from_draft("SERIAL", &draft);
        assert!(config.no_control);
        assert!(!config.flex_display);
        let args = args(&config);
        assert!(args.contains(&String::from("--no-control")), "{args:?}");
        assert!(!args.contains(&String::from("--flex-display")), "{args:?}");
    }

    /// OTG mode is `--otg` on its own: it needs HID input and control, so the
    /// read-only switch cannot apply and no uhid flag is emitted.
    #[test]
    fn otg_mode_requests_the_otg_session_not_a_mirror() {
        let draft = Draft {
            mode: LaunchMode::Otg,
            read_only: true,
            ..Draft::default()
        };
        let config = config_from_draft("SERIAL", &draft);
        assert_eq!(config.session_mode, SessionMode::Mirror);
        assert!(config.otg);
        assert!(config.hid_keyboard && config.hid_mouse);
        assert!(!config.no_control, "OTG needs control");

        let args = args(&config);
        assert!(args.contains(&String::from("--otg")), "{args:?}");
        assert!(!args.contains(&String::from("--no-control")), "{args:?}");
        assert!(!has_prefix(&args, "--keyboard="), "{args:?}");
        assert!(!has_prefix(&args, "--mouse="), "{args:?}");
    }

    /// OTG over TCP cannot open an AOA handle; the core's fallback is UHID
    /// input without video, which is what the warning line promises.
    #[test]
    fn otg_over_tcp_falls_back_to_uhid_without_video() {
        let draft = Draft {
            mode: LaunchMode::Otg,
            ..Draft::default()
        };
        let config = config_from_draft("192.168.1.42:5555", &draft);
        let args = args(&config);
        assert!(!args.contains(&String::from("--otg")), "{args:?}");
        assert!(args.contains(&String::from("--no-video")), "{args:?}");
        assert!(args.contains(&String::from("--keyboard=uhid")), "{args:?}");
        assert!(args.contains(&String::from("--mouse=uhid")), "{args:?}");
    }

    #[test]
    fn read_only_becomes_no_control() {
        let draft = Draft {
            read_only: true,
            ..Draft::default()
        };
        let config = config_from_draft("SERIAL", &draft);
        assert!(config.no_control);
        assert!(args(&config).contains(&String::from("--no-control")));
    }

    #[test]
    fn recording_reaches_the_argv_with_a_matching_container() {
        let draft = Draft {
            record: true,
            record_path: String::from(r"C:\Users\me\Videos\clip"),
            ..Draft::default()
        };
        let (config, path) = initial_config("ZY22MGW35T", &draft);
        let path = path.expect("a recording target");
        assert_eq!(path.extension().and_then(|ext| ext.to_str()), Some("mkv"));
        assert!(config.record);
        let args = args(&config);
        assert!(args.contains(&String::from("--record")), "{args:?}");
        assert!(
            args.contains(&String::from("--record-format=mkv")),
            "{args:?}"
        );
        assert!(
            args.contains(&path.to_string_lossy().into_owned()),
            "{args:?}"
        );
    }

    #[test]
    fn audio_off_sends_no_audio() {
        let draft = Draft {
            audio: AudioMode::Off,
            ..Draft::default()
        };
        let config = config_from_draft("SERIAL", &draft);
        assert!(!config.audio);
        let args = args(&config);
        assert!(args.contains(&String::from("--no-audio")), "{args:?}");
        assert!(!has_prefix(&args, "--audio-bit-rate="), "{args:?}");
    }

    #[test]
    fn screen_off_requires_power_on_suppression() {
        let draft = Draft {
            turn_screen_off: true,
            ..Draft::default()
        };
        let config = config_from_draft("SERIAL", &draft);
        let args = args(&config);
        assert!(args.contains(&String::from("--turn-screen-off")));
        assert!(args.contains(&String::from("--no-power-on")));
    }

    #[test]
    fn recording_toggle_rebuilds_the_same_session_config() {
        let draft = Draft::default();
        let directory = Path::new(r"C:\Users\me\Videos");
        let (off, path) = recording_config("SERIAL", &draft, false, directory);
        assert!(!off.record);
        assert!(path.is_none());
        assert!(off.record_path.is_none());

        let (on, path) = recording_config("SERIAL", &draft, true, directory);
        let path = path.expect("recording on needs a target");
        assert!(on.record);
        assert_eq!(on.record_path.as_deref(), Some(path.as_path()));
        let args = args(&on);
        assert!(args.contains(&String::from("--record")), "{args:?}");
    }

    #[test]
    fn device_projection_maps_health_and_transport() {
        let mut ready = CoreDevice::new("emulator-5554", DeviceState::Device);
        ready.model = Some(String::from("Pixel 7"));
        let projected = project_device(&ready, None);
        assert_eq!(projected.key, DeviceKey(String::from("emulator-5554")));
        assert_eq!(projected.name, "Pixel 7");
        assert_eq!(projected.connection, UiConnection::Emulator);
        assert_eq!(projected.health, Health::Ready);

        let offline = CoreDevice::new("192.168.1.50:5555", DeviceState::Offline);
        let projected = project_device(&offline, None);
        assert_eq!(projected.health, Health::Offline);
        assert_eq!(projected.connection, UiConnection::Wifi);
    }

    fn release(downloaded: bool, bytes: u64) -> InstalledRelease {
        InstalledRelease {
            version: String::from(PINNED_SCRCPY_VERSION),
            platform: HostPlatform::WindowsX64,
            directory: PathBuf::from(r"C:\Tools\5.0.1\win64"),
            downloaded,
            bytes,
            report: Default::default(),
        }
    }

    #[test]
    fn a_fresh_install_is_logged_with_its_bytes_and_directory() {
        let summary = install_summary(&release(true, 12_582_912));
        assert!(summary.contains("scrcpy 5.0.1"), "{summary}");
        assert!(summary.contains(r"C:\Tools\5.0.1\win64"), "{summary}");
        assert!(summary.contains("12582912 bytes"), "{summary}");
        assert!(summary.contains("downloaded"), "{summary}");
    }

    /// The download line names the asset and counts whole MiB (scheme §2.3).
    #[test]
    fn download_progress_is_one_line_per_mib() {
        let line =
            download_progress_line("scrcpy-win64-v5.0.1.zip", 5 * tool_discovery::PROGRESS_STEP);
        assert_eq!(line, "downloading scrcpy-win64-v5.0.1.zip: 5 MB");
        assert_eq!(
            download_progress_line("scrcpy-win64-v5.0.1.zip", 262_144),
            "downloading scrcpy-win64-v5.0.1.zip: 0 MB",
            "a partial step is not reported by the counter"
        );
    }

    #[test]
    fn a_cached_install_says_nothing_was_downloaded() {
        let summary = install_summary(&release(false, 0));
        assert!(summary.contains("nothing downloaded"), "{summary}");
        assert!(summary.contains("cache"), "{summary}");
    }

    #[test]
    fn a_retryable_failure_suggests_a_retry_and_a_manual_folder() {
        let hint = install_hint(&CoreError::Download(String::from("connection reset")));
        assert!(hint.contains("retry"), "{hint}");
        assert!(hint.contains("SCRCPY_DESK_SCRCPY"), "{hint}");
        assert!(hint.contains("not retried in this run"), "{hint}");
    }

    #[test]
    fn a_policy_failure_points_at_the_broken_install_instead() {
        let hint = install_hint(&CoreError::Install(String::from("incomplete")));
        assert!(hint.contains("will not fix itself"), "{hint}");
        assert!(hint.contains("broken install"), "{hint}");
    }

    /// Scheme §3.4: the first miss is tried at once, without a backoff wait.
    #[test]
    fn the_first_missing_endpoint_is_tried_immediately() {
        let now = Instant::now();
        let (plan, step) = reconnect_step(ReconnectPlan::default(), false, true, now);
        assert_eq!(step, ReconnectStep::Attempt { attempt: 1 });
        assert_eq!(plan.attempts, 1);
        assert_eq!(plan.last_attempt, Some(now));
    }

    /// The waits after attempts 1–4 are 1 s, 2 s, 5 s and 10 s.
    #[test]
    fn the_backoff_grows_between_attempts() {
        let start = Instant::now();
        let (mut plan, step) = reconnect_step(ReconnectPlan::default(), false, true, start);
        assert_eq!(step, ReconnectStep::Attempt { attempt: 1 });
        let mut now = start;
        for (index, delay) in RECONNECT_BACKOFF.iter().take(4).enumerate() {
            // One millisecond early the step is a wait, not an attempt.
            let early = now + *delay - Duration::from_millis(1);
            let (unchanged, step) = reconnect_step(plan, false, true, early);
            assert!(
                matches!(step, ReconnectStep::Wait { attempt, .. } if attempt == index as u8 + 2),
                "{step:?}"
            );
            assert_eq!(unchanged, plan, "a wait does not spend an attempt");

            now += *delay;
            let (next, step) = reconnect_step(plan, false, true, now);
            assert_eq!(
                step,
                ReconnectStep::Attempt {
                    attempt: index as u8 + 2
                }
            );
            assert_eq!(next.attempts, index as u8 + 2);
            plan = next;
        }
        assert_eq!(
            RECONNECT_BACKOFF[4],
            Duration::from_secs(30),
            "the documented last rung"
        );
    }

    /// Five failures end the round; further ticks stay exhausted until the
    /// phone reappears.
    #[test]
    fn five_failures_stop_the_round() {
        let now = Instant::now();
        let plan = ReconnectPlan {
            attempts: RECONNECT_MAX_ATTEMPTS,
            last_attempt: Some(now),
        };
        for _ in 0..3 {
            let (unchanged, step) = reconnect_step(plan, false, true, now);
            assert_eq!(
                step,
                ReconnectStep::Exhausted {
                    attempts: RECONNECT_MAX_ATTEMPTS
                }
            );
            assert_eq!(unchanged, plan);
        }
    }

    /// A phone that adb lists again resets the counter, so the next outage
    /// starts with a fresh immediate attempt.
    #[test]
    fn a_reappearing_device_clears_the_attempts() {
        let now = Instant::now();
        let plan = ReconnectPlan {
            attempts: 3,
            last_attempt: Some(now - Duration::from_secs(30)),
        };
        let (next, step) = reconnect_step(plan, true, true, now);
        assert_eq!(step, ReconnectStep::Present);
        assert_eq!(next, ReconnectPlan::default());

        let (again, step) = reconnect_step(next, false, true, now);
        assert_eq!(step, ReconnectStep::Attempt { attempt: 1 });
        assert_eq!(again.attempts, 1);
    }

    /// Auto-reconnect off never spends an attempt, and re-enabling starts at
    /// attempt one.
    #[test]
    fn auto_reconnect_off_never_tries() {
        let now = Instant::now();
        let plan = ReconnectPlan {
            attempts: 2,
            last_attempt: Some(now),
        };
        let (next, step) = reconnect_step(plan, false, false, now);
        assert_eq!(step, ReconnectStep::Off);
        assert_eq!(next, ReconnectPlan::default());
    }

    /// `adb connect` exits 0 even on failure, so its text is the signal.
    #[test]
    fn connect_output_is_classified_by_text() {
        for success in [
            "connected to 192.168.1.42:39555",
            "already connected to 192.168.1.42:39555\n",
        ] {
            assert!(connect_succeeded(success), "{success:?}");
        }
        for failure in [
            "failed to connect to '192.168.1.42:39555': Connection refused",
            "cannot connect to 192.168.1.42:39555: Connection refused",
            "unable to connect to 192.168.1.42:39555",
            "error: protocol fault",
            "",
        ] {
            assert!(!connect_succeeded(failure), "{failure:?}");
        }
    }

    /// Only a network device that was not listed before the pairing counts as
    /// the endpoint the pairing produced.
    #[test]
    fn a_new_tcp_serial_is_the_pairing_target() {
        let before = vec![String::from("R5CT30ABC"), String::from("emulator-5554")];
        let listed = vec![
            String::from("R5CT30ABC"),
            String::from("emulator-5554"),
            String::from("192.168.1.42:39555"),
        ];
        assert_eq!(
            new_tcp_serial(&before, &listed).as_deref(),
            Some("192.168.1.42:39555")
        );
        assert_eq!(new_tcp_serial(&before, &before), None);
        assert_eq!(
            new_tcp_serial(&before, &[String::from("R5CT31NEW")]),
            None,
            "a new USB serial is not a wireless endpoint"
        );
    }

    /// mDNS rows are split by family, deduplicated and validated.
    #[test]
    fn mdns_rows_split_into_pairing_and_connect() {
        let output = "List of discovered mdns services\n\
            adb-R5CT30ABC-XyZ._adb-tls-pairing._tcp\t_adb-tls-pairing._tcp\t192.168.1.42:37123\n\
            adb-R5CT30ABC-AbC._adb-tls-connect._tcp\t_adb-tls-connect._tcp\t192.168.1.42:39555\n\
            adb-legacy._adb._tcp\t_adb._tcp\t192.168.1.42:5555\n\
            adb-dup._adb-tls-pairing._tcp\t_adb-tls-pairing._tcp\t192.168.1.42:37123\n\
            adb-bad._adb-tls-connect._tcp\t_adb-tls-connect._tcp\thost:0\n";
        let snapshot = mdns_snapshot(output);
        assert_eq!(snapshot.pairing, ["192.168.1.42:37123"]);
        assert_eq!(
            snapshot.connect,
            ["192.168.1.42:39555", "192.168.1.42:5555"]
        );
        assert_eq!(
            snapshot.connect_for("192.168.1.42"),
            Some("192.168.1.42:39555")
        );
        assert_eq!(snapshot.connect_for("10.0.0.2"), None);
    }

    /// The copied command quotes paths with spaces instead of breaking them.
    #[test]
    fn command_preview_quotes_the_record_path() {
        let draft = Draft {
            record: true,
            record_path: String::from(r"C:\My Videos\clip one.mkv"),
            ..Draft::default()
        };
        let (line, warnings) = command_preview("SERIAL", &draft);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(
            line.contains("\"C:\\My Videos\\clip one.mkv\""),
            "the record path must be one quoted argument: {line}"
        );
        assert!(line.starts_with("scrcpy -s SERIAL"), "{line}");
    }
}
