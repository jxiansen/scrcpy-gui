//! Tool discovery: `scrcpy`, `adb` and `scrcpy-server` (scheme §2.3).
//!
//! Order: the path saved in the settings file ([`ToolOverrides`]), then
//! `SCRCPY_DESK_SCRCPY` / `SCRCPY_DESK_ADB`, then `PATH`, then the managed
//! install under [`tools_root`]. `adb` may also be taken from the directory
//! `scrcpy` sits in, because the release ships them together.
//!
//! A settings path that no longer names an executable is a note, not a
//! failure: discovery continues with the automatic sources, so an old entry
//! can never leave the app without a working tool.
//!
//! First run: when discovery finds no scrcpy, the supervisor installs the
//! pinned release (`scrcpy_desk_core::tools::PINNED_SCRCPY_VERSION`) into the
//! tools root and discovers again. [`auto_download_decision`] is that whole
//! policy as a pure function; `SCRCPY_DESK_NO_DOWNLOAD` turns it off and
//! `SCRCPY_DESK_TOOLS_ROOT` moves the root (tests, portable installs). A
//! missing tool never aborts the app: the supervisor reports it and every Start
//! fails with a tool-layer classification instead of spawning a shell or
//! guessing a path.
//!
//! Discovery itself is synchronous and cheap (file checks only); version
//! probing launches the tools, so it is async and bounded by a timeout.

use std::ffi::OsString;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use scrcpy_desk_core::error::CoreError;
use scrcpy_desk_core::scrcpy::parse_scrcpy_version;
use scrcpy_desk_core::tools::{
    GitHubReleaseSource, HostPlatform, InstalledRelease, ReleaseAsset, ReleaseSource,
    install_pinned,
};

use crate::state::ToolStatus;
use crate::win32;

/// Override for the scrcpy executable.
pub const SCRCPY_ENV: &str = "SCRCPY_DESK_SCRCPY";
/// Override for the adb executable.
pub const ADB_ENV: &str = "SCRCPY_DESK_ADB";
/// `1`/`true`/`yes`/`on` disables the first-run download entirely.
pub const NO_DOWNLOAD_ENV: &str = "SCRCPY_DESK_NO_DOWNLOAD";
/// Moves the managed tools root: tests and portable installs use it.
pub const TOOLS_ROOT_ENV: &str = "SCRCPY_DESK_TOOLS_ROOT";
/// Staging area the core extracts into before the atomic rename.
pub const STAGING_DIR: &str = ".tmp";
/// The server jar ships next to the scrcpy executable.
pub const SERVER_FILE: &str = "scrcpy-server";
/// Version probes may not hang the first frame.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
/// What [`probe`] reports for a tool it did not find at all.
pub const NOT_FOUND: &str = "not found";

/// Where the tools were found.
#[derive(Clone, Debug, Default)]
pub struct Tools {
    pub scrcpy: Option<PathBuf>,
    pub adb: Option<PathBuf>,
    pub server: Option<PathBuf>,
    /// Human-readable discovery notes, in the order they were obtained.
    pub notes: Vec<String>,
}

impl Tools {
    /// Resolves the tools with explicit paths in front of the automatic order:
    /// `override` → `SCRCPY_DESK_SCRCPY`/`SCRCPY_DESK_ADB` → `PATH` → managed.
    ///
    /// Both arguments are [`None`] for a pure automatic discovery. An override
    /// may name the executable or its folder; a value that names neither is
    /// reported in [`Tools::notes`] and discovery falls through, so a stale
    /// settings entry cannot break tool resolution.
    pub fn discover_with(scrcpy_override: Option<&Path>, adb_override: Option<&Path>) -> Tools {
        Tools::discover_in(scrcpy_override, adb_override, &Search::current())
    }

    /// [`Tools::discover_with`] over an injected environment, so tests can
    /// prove the precedence without touching process-global variables.
    fn discover_in(
        scrcpy_override: Option<&Path>,
        adb_override: Option<&Path>,
        search: &Search,
    ) -> Tools {
        let mut tools = Tools::default();
        let scrcpy = override_tool("scrcpy", scrcpy_override, &mut tools.notes)
            .or_else(|| {
                resolve(
                    SCRCPY_ENV,
                    "scrcpy",
                    search.scrcpy_env.as_deref(),
                    search,
                    &mut tools.notes,
                )
            })
            .or_else(|| managed_scrcpy(search.root.as_deref(), &mut tools.notes));
        let adb = override_tool("adb", adb_override, &mut tools.notes)
            .or_else(|| {
                resolve(
                    ADB_ENV,
                    "adb",
                    search.adb_env.as_deref(),
                    search,
                    &mut tools.notes,
                )
            })
            .or_else(|| adb_beside(scrcpy.as_deref(), &mut tools.notes));
        tools.scrcpy = scrcpy;
        tools.adb = adb;
        if let Some(scrcpy) = tools.scrcpy.as_deref() {
            tools.server = server_beside(scrcpy);
            tools.notes.push(match &tools.server {
                Some(server) => format!("scrcpy-server: {}", server.display()),
                None => format!("scrcpy-server: not found beside {}", scrcpy.display()),
            });
        }
        tools
    }

    /// Whether every executable needed for a mirror session was found.
    pub fn ready(&self) -> bool {
        self.scrcpy.is_some() && self.adb.is_some()
    }

    /// The tool-layer error text for the first missing executable.
    pub fn missing(&self) -> Option<&'static str> {
        if self.scrcpy.is_none() {
            Some("scrcpy executable not found; set SCRCPY_DESK_SCRCPY or install scrcpy")
        } else if self.adb.is_none() {
            Some("adb executable not found; set SCRCPY_DESK_ADB or install platform-tools")
        } else {
            None
        }
    }
}

/// Explicit tool locations from the settings file (`[tools]` in
/// `config.toml`), carried by the supervisor so a rediscovery keeps them.
///
/// Blank strings mean "discover automatically" — that is the documented
/// behaviour of the two text boxes in Settings, and it is also what an absent
/// `config.toml` produces.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolOverrides {
    pub scrcpy: Option<PathBuf>,
    pub adb: Option<PathBuf>,
}

impl ToolOverrides {
    /// The two settings text boxes, as saved.
    pub fn from_settings(scrcpy: &str, adb: &str) -> ToolOverrides {
        ToolOverrides {
            scrcpy: settings_path(scrcpy),
            adb: settings_path(adb),
        }
    }

    /// Discovery with these paths in front of the automatic sources.
    pub fn discover(&self) -> Tools {
        Tools::discover_with(self.scrcpy.as_deref(), self.adb.as_deref())
    }
}

/// One settings field as a path: trimmed, unquoted, blank is `None`.
fn settings_path(value: &str) -> Option<PathBuf> {
    let value = value.trim().trim_matches('"').trim();
    (!value.is_empty()).then(|| PathBuf::from(value))
}

/// The environment one discovery run reads, captured before the first check.
///
/// Taking a snapshot keeps [`Tools::discover_in`] a pure function of its
/// inputs: `std::env::set_var` is unsafe in edition 2024 and process-wide, so
/// tests inject this struct instead of rewriting the real environment.
#[derive(Clone, Debug, Default)]
struct Search {
    scrcpy_env: Option<OsString>,
    adb_env: Option<OsString>,
    path: Option<OsString>,
    pathext: Option<OsString>,
    /// The managed install root; `None` when the host has no config directory.
    root: Option<PathBuf>,
}

impl Search {
    fn current() -> Search {
        Search {
            scrcpy_env: std::env::var_os(SCRCPY_ENV),
            adb_env: std::env::var_os(ADB_ENV),
            path: std::env::var_os("PATH"),
            pathext: std::env::var_os("PATHEXT"),
            root: tools_root(),
        }
    }
}

/// An explicit settings path, when it still names an executable or a folder
/// that holds one.
fn override_tool(
    name: &str,
    configured: Option<&Path>,
    notes: &mut Vec<String>,
) -> Option<PathBuf> {
    let configured = configured?;
    let found = if configured.is_dir() {
        executable_in(configured, name)
    } else if configured.is_file() {
        Some(configured.to_path_buf())
    } else {
        None
    };
    match found {
        Some(found) => {
            notes.push(format!(
                "{name}: {} (from the settings file)",
                found.display()
            ));
            Some(found)
        }
        None => {
            notes.push(format!(
                "the settings file points {name} at {} but no {name} executable is there; \
                 falling back to automatic discovery",
                configured.display()
            ));
            None
        }
    }
}

/// Environment override, then `PATH`.
fn resolve(
    variable: &str,
    name: &str,
    value: Option<&std::ffi::OsStr>,
    search: &Search,
    notes: &mut Vec<String>,
) -> Option<PathBuf> {
    if let Some(raw) = value {
        let raw = raw.to_string_lossy();
        let raw = raw.trim().trim_matches('"');
        if !raw.is_empty() {
            let path = PathBuf::from(raw);
            let found = if path.is_dir() {
                executable_in(&path, name)
            } else if path.is_file() {
                Some(path)
            } else {
                None
            };
            match found {
                Some(found) => {
                    notes.push(format!("{name}: {} (from {variable})", found.display()));
                    return Some(found);
                }
                None => notes.push(format!(
                    "{variable} is set to {raw:?} but no {name} executable is there"
                )),
            }
        }
    }
    match find_in(name, search.path.as_deref(), search.pathext.as_deref()) {
        Some(path) => {
            notes.push(format!("{name}: {} (PATH)", path.display()));
            Some(path)
        }
        None => {
            notes.push(format!("{name}: not found in PATH"));
            None
        }
    }
}

fn executable_in(directory: &Path, name: &str) -> Option<PathBuf> {
    let mut names = vec![name.to_string()];
    if cfg!(windows) {
        for extension in ["exe", "cmd", "bat"] {
            names.push(format!("{name}.{extension}"));
        }
    }
    names
        .into_iter()
        .map(|candidate| directory.join(candidate))
        .find(|candidate| candidate.is_file())
}

/// Looks `name` up in an injected `PATH`, trying `PATHEXT` on Windows.
fn find_in(
    name: &str,
    path: Option<&std::ffi::OsStr>,
    pathext: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    let path = path?;
    let extensions: Vec<String> = if cfg!(windows) {
        let pathext = pathext
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|| String::from(".COM;.EXE;.BAT;.CMD"));
        let mut extensions: Vec<String> = pathext
            .split(';')
            .filter(|extension| !extension.is_empty())
            .map(|extension| extension.to_ascii_lowercase())
            .collect();
        // A bare file (no extension) is legal in a PATH entry too.
        extensions.push(String::new());
        extensions
    } else {
        vec![String::new()]
    };
    for directory in std::env::split_paths(&path) {
        if directory.as_os_str().is_empty() {
            continue;
        }
        for extension in &extensions {
            let candidate = directory.join(format!("{name}{extension}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn server_beside(scrcpy: &Path) -> Option<PathBuf> {
    let directory = scrcpy.parent()?;
    let candidate = directory.join(SERVER_FILE);
    candidate.is_file().then_some(candidate)
}

/// The managed copy under the tools root, when discovery found none elsewhere.
fn managed_scrcpy(root: Option<&Path>, notes: &mut Vec<String>) -> Option<PathBuf> {
    let Some(root) = root else {
        notes.push(String::from(
            "scrcpy: no managed tools directory is available on this host",
        ));
        return None;
    };
    if let Some(found) = managed_install(root) {
        notes.push(format!(
            "scrcpy: {} (managed install under {})",
            found.display(),
            root.display()
        ));
        return Some(found);
    }
    notes.push(format!(
        "scrcpy: no managed install under {}",
        root.display()
    ));
    None
}

/// `<root>/<pinned version>/<platform>/scrcpy[.exe]`, or a root that points
/// straight at an extracted release (portable `SCRCPY_DESK_TOOLS_ROOT`).
fn managed_install(root: &Path) -> Option<PathBuf> {
    if let Some(platform) = HostPlatform::current() {
        let directory = ReleaseAsset::pinned(platform).install_directory(root);
        if let Some(found) = executable_in(&directory, "scrcpy") {
            return Some(found);
        }
    }
    executable_in(root, "scrcpy")
}

/// `adb` from the directory `scrcpy` sits in. The official release bundles
/// both, so a managed install is usable without touching `PATH` (§2.3).
fn adb_beside(scrcpy: Option<&Path>, notes: &mut Vec<String>) -> Option<PathBuf> {
    let directory = scrcpy?.parent()?;
    let found = executable_in(directory, "adb")?;
    notes.push(format!("adb: {} (beside scrcpy)", found.display()));
    Some(found)
}

// ---------------------------------------------------------------------------
// First-run install policy (scheme §2.3)
// ---------------------------------------------------------------------------

/// What the supervisor should do about a missing `scrcpy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoDownload {
    /// Discovery found scrcpy: the environment, `PATH` or a managed install wins.
    NotNeeded,
    /// [`NO_DOWNLOAD_ENV`] is set: the user manages the tools.
    Disabled,
    /// No official scrcpy asset exists for this host (Linux arm64).
    Unsupported,
    /// Nothing usable was found: install the pinned release, once.
    Install,
}

/// The first-run policy, as a pure function of discovery, the kill switch and
/// the host platform.
///
/// The supervisor passes what it resolved so this stays testable without a
/// network, a filesystem or a running app. Precedence: an existing tool is
/// always used, an explicit opt-out beats an install, an unsupported host is
/// never attempted.
pub fn auto_download_decision(
    found: Option<&Path>,
    disabled: bool,
    platform: Option<HostPlatform>,
) -> AutoDownload {
    if found.is_some() {
        AutoDownload::NotNeeded
    } else if disabled {
        AutoDownload::Disabled
    } else if platform.is_none() {
        AutoDownload::Unsupported
    } else {
        AutoDownload::Install
    }
}

/// Whether [`NO_DOWNLOAD_ENV`] turns the first-run install off.
pub fn downloads_disabled() -> bool {
    env_flag(std::env::var_os(NO_DOWNLOAD_ENV).as_deref())
}

/// `1`, `true`, `yes` or `on` (trimmed, case-insensitive) mean "on".
pub fn env_flag(value: Option<&std::ffi::OsStr>) -> bool {
    value
        .and_then(|value| value.to_str())
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

/// Where managed releases live: `%LOCALAPPDATA%\ScrcpyDesk\tools\scrcpy`, or
/// `<home>\.scrcpy-desk\tools` when that variable is missing.
pub fn tools_root() -> Option<PathBuf> {
    tools_root_from(
        std::env::var_os(TOOLS_ROOT_ENV),
        std::env::var_os("LOCALAPPDATA"),
        std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")),
    )
}

/// [`tools_root`] with the environment injected, so it is testable.
///
/// `SCRCPY_DESK_TOOLS_ROOT` wins (tests, portable installs), then
/// `%LOCALAPPDATA%\ScrcpyDesk\tools\scrcpy`, then the home-directory layout.
/// Empty values are treated as unset, never as a path.
pub fn tools_root_from(
    override_value: Option<OsString>,
    local_app_data: Option<OsString>,
    home: Option<OsString>,
) -> Option<PathBuf> {
    if let Some(raw) = override_value {
        let raw = raw.to_string_lossy();
        let trimmed = raw.trim().trim_matches('"').trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    if let Some(local) = non_empty(local_app_data) {
        return Some(
            PathBuf::from(local)
                .join("ScrcpyDesk")
                .join("tools")
                .join("scrcpy"),
        );
    }
    non_empty(home).map(|home| PathBuf::from(home).join(".scrcpy-desk").join("tools"))
}

fn non_empty(value: Option<OsString>) -> Option<OsString> {
    value.filter(|value| !value.is_empty())
}

/// Removes leftovers under `<root>/.tmp` from an interrupted install.
///
/// Only the staging area is touched: version directories (`<root>/<version>/`)
/// are never read or removed, and a missing `.tmp` is not an error. The parent
/// itself stays, because the core reuses it for the next install.
pub fn clean_staging(root: &Path) -> io::Result<usize> {
    let staging = root.join(STAGING_DIR);
    let entries = match std::fs::read_dir(&staging) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    let mut removed = 0usize;
    let mut first_error = None;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                first_error.get_or_insert(error);
                continue;
            }
        };
        let path = entry.path();
        let is_directory = entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false);
        let outcome = if is_directory {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        match outcome {
            Ok(()) => removed += 1,
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    match first_error {
        Some(error) => Err(error),
        None => Ok(removed),
    }
}

/// One whole progress step: the asset body reports every full MiB.
///
/// The label the supervisor prints for a step is "N MB" (scheme §3.1 keeps
/// download lines terse); the step itself is a binary MiB so the console and
/// the byte counts in the log stay consistent.
pub const PROGRESS_STEP: u64 = 1024 * 1024;

/// Counts downloaded bytes and reports each whole [`PROGRESS_STEP`] once.
///
/// Pure: it reads nothing and logs nothing, so "one report per MiB, none for a
/// short body, no double report" is unit-tested without a socket or a channel.
/// A read may cross several steps at once; every one of them is counted, so the
/// console never skips a milestone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProgressCounter {
    read: u64,
    reported: u64,
}

impl ProgressCounter {
    /// Records one read of `bytes` and returns how many new steps it completed.
    pub fn add(&mut self, bytes: usize) -> u64 {
        self.read = self.read.saturating_add(bytes as u64);
        let steps = self.read / PROGRESS_STEP;
        let new = steps.saturating_sub(self.reported);
        self.reported = steps;
        new
    }

    /// The byte total of the last completed step; `0` before the first one.
    pub fn reported_bytes(self) -> u64 {
        self.reported * PROGRESS_STEP
    }
}

/// A reader that reports the asset body's progress through `on_step`.
struct CountingReader<R> {
    inner: R,
    counter: ProgressCounter,
    on_step: Arc<dyn Fn(u64) + Send + Sync>,
}

impl<R: Read> Read for CountingReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let bytes = self.inner.read(buffer)?;
        if bytes > 0 {
            for _ in 0..self.counter.add(bytes) {
                (self.on_step)(self.counter.reported_bytes());
            }
        }
        Ok(bytes)
    }
}

/// Wraps a [`ReleaseSource`] so the asset body reports progress.
///
/// Only `asset_url` is counted: `SHA256SUMS.txt` is a few hundred bytes, its
/// `open` is not the download the user is waiting for, and counting it could
/// print a bogus step for a tiny manifest. Everything else — errors, the
/// reader, the checksum check, the atomic install — passes through untouched,
/// so this changes no verification or install semantics.
pub struct CountingSource<S> {
    inner: S,
    asset_url: String,
    on_step: Arc<dyn Fn(u64) + Send + Sync>,
}

impl<S: ReleaseSource> CountingSource<S> {
    /// Wraps `inner`; `on_step` receives the reported byte total per step.
    pub fn new(
        inner: S,
        asset_url: &str,
        on_step: impl Fn(u64) + Send + Sync + 'static,
    ) -> CountingSource<S> {
        CountingSource {
            inner,
            asset_url: asset_url.to_string(),
            on_step: Arc::new(on_step),
        }
    }
}

impl<S: ReleaseSource> ReleaseSource for CountingSource<S> {
    fn open(&self, url: &str) -> Result<Box<dyn Read + Send>, CoreError> {
        let reader = self.inner.open(url)?;
        if url != self.asset_url {
            return Ok(reader);
        }
        Ok(Box::new(CountingReader {
            inner: reader,
            counter: ProgressCounter::default(),
            on_step: self.on_step.clone(),
        }))
    }
}

/// Downloads, verifies and installs the pinned release under `root`.
///
/// Blocking and network-facing, so the caller uses `spawn_blocking`, never a
/// tokio worker. A complete earlier install is reused without opening a socket.
/// While the asset body streams in, `progress` receives its byte total once per
/// [`PROGRESS_STEP`]; the SHA-256 check and the atomic install are unchanged.
pub fn install_pinned_release(
    root: &Path,
    platform: HostPlatform,
    progress: impl Fn(u64) + Send + Sync + 'static,
) -> Result<InstalledRelease, CoreError> {
    let asset = ReleaseAsset::pinned(platform);
    let source = CountingSource::new(GitHubReleaseSource::new(), &asset.url(), progress);
    install_pinned(&source, platform, root)
}

/// Runs `--version` for both tools (bounded) and projects the chrome badge.
pub async fn probe(tools: &Tools, adb_running: bool) -> ToolStatus {
    let scrcpy = match tools.scrcpy.as_deref() {
        Some(path) => probe_scrcpy(path).await,
        None => String::from(NOT_FOUND),
    };
    let adb = match tools.adb.as_deref() {
        Some(path) => probe_adb(path).await,
        None => String::from(NOT_FOUND),
    };
    ToolStatus {
        scrcpy,
        adb,
        ready: tools.ready(),
        adb_running,
    }
}

async fn probe_scrcpy(path: &Path) -> String {
    match version_output(path, &["--version"]).await {
        Some(text) => parse_scrcpy_version(&text)
            .map(|version| version.to_string())
            .unwrap_or_else(|| String::from("found")),
        None => String::from("found"),
    }
}

async fn probe_adb(path: &Path) -> String {
    match version_output(path, &["version"]).await {
        Some(text) => parse_adb_version(&text).unwrap_or_else(|| String::from("found")),
        None => String::from("found"),
    }
}

/// Combined stdout/stderr of a bounded probe, or `None` on timeout/spawn error.
async fn version_output(path: &Path, args: &[&str]) -> Option<String> {
    let mut command = tokio::process::Command::new(path);
    command.args(args);
    command.stdin(std::process::Stdio::null());
    win32::hide_console(&mut command);
    let output = tokio::time::timeout(PROBE_TIMEOUT, command.output())
        .await
        .ok()?
        .ok()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push('\n');
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Some(text)
}

/// `adb version` prints `Version 37.0.1-…` on the second line; older builds
/// only print `Android Debug Bridge version 1.0.41`. The dedicated `Version`
/// line is preferred because it names the platform-tools release.
pub fn parse_adb_version(text: &str) -> Option<String> {
    let version = text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("Version ")?;
        let token = rest.split_whitespace().next()?;
        (!token.is_empty()).then(|| token.to_string())
    });
    if version.is_some() {
        return version;
    }
    text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("Android Debug Bridge version ")?;
        let token = rest.split_whitespace().next()?;
        (!token.is_empty()).then(|| token.to_string())
    })
}

/// One log line per discovery note, for the supervisor's startup burst.
pub fn notes(tools: &Tools) -> impl Iterator<Item = &str> {
    tools.notes.iter().map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// A temp directory that removes itself; no test here touches the network.
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "scrcpy-desk-tools-{}-{label}-{}",
                std::process::id(),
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

    #[test]
    fn reads_the_modern_adb_version_line() {
        let text = "Android Debug Bridge version 1.0.41\nVersion 37.0.1-13631117\nInstalled as C:\\tools\\adb.exe\n";
        assert_eq!(parse_adb_version(text).as_deref(), Some("37.0.1-13631117"));
    }

    #[test]
    fn falls_back_to_the_legacy_adb_version_line() {
        let text = "Android Debug Bridge version 1.0.41\n";
        assert_eq!(parse_adb_version(text).as_deref(), Some("1.0.41"));
    }

    #[test]
    fn missing_versions_are_reported_once() {
        assert_eq!(parse_adb_version(""), None);
        assert_eq!(parse_adb_version("daemon not running\n"), None);
    }

    #[test]
    fn a_missing_tool_names_the_override() {
        let tools = Tools::default();
        assert!(!tools.ready());
        let message = tools.missing().expect("missing scrcpy");
        assert!(message.contains("SCRCPY_DESK_SCRCPY"));
    }

    #[test]
    fn discovery_always_reports_both_tools() {
        let tools = Tools::discover_with(None, None);
        assert!(tools.notes.iter().any(|note| note.starts_with("scrcpy:")));
        assert!(tools.notes.iter().any(|note| note.starts_with("adb:")));
    }

    // ---- settings paths and the discovery order --------------------------

    /// A fake executable; Windows needs the extension, other hosts the bare
    /// name. Nothing is ever spawned from these files.
    fn write_exe(directory: &Path, name: &str) -> PathBuf {
        let file = if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.to_string()
        };
        let path = directory.join(file);
        std::fs::write(&path, b"exe").unwrap();
        path
    }

    #[test]
    fn settings_strings_are_trimmed_and_blank_means_automatic() {
        let overrides = ToolOverrides::from_settings(r#"  "D:\tools\scrcpy.exe"  "#, "   ");
        assert_eq!(
            overrides.scrcpy,
            Some(PathBuf::from(r"D:\tools\scrcpy.exe"))
        );
        assert_eq!(overrides.adb, None);
        assert_eq!(
            ToolOverrides::from_settings("", "\t"),
            ToolOverrides::default(),
            "blank fields mean automatic discovery"
        );
    }

    /// The settings path beats the environment, `PATH` and the managed install.
    #[test]
    fn a_settings_path_wins_over_every_other_source() {
        let chosen = TempDir::new("chosen");
        let env = TempDir::new("env");
        let path = TempDir::new("path");
        let root = TempDir::new("root");
        let chosen_scrcpy = write_exe(&chosen.path, "scrcpy");
        let chosen_adb = write_exe(&chosen.path, "adb");
        let env_scrcpy = write_exe(&env.path, "scrcpy");
        let env_adb = write_exe(&env.path, "adb");
        write_exe(&path.path, "scrcpy");
        write_exe(&root.path, "scrcpy");
        write_exe(&root.path, "adb");

        let search = Search {
            scrcpy_env: Some(env_scrcpy.into_os_string()),
            adb_env: Some(env_adb.into_os_string()),
            path: Some(path.path.as_os_str().to_os_string()),
            pathext: Some(OsString::from(".EXE")),
            root: Some(root.path.clone()),
        };
        let tools = Tools::discover_in(Some(&chosen_scrcpy), Some(&chosen_adb), &search);

        assert_eq!(tools.scrcpy, Some(chosen_scrcpy));
        assert_eq!(tools.adb, Some(chosen_adb));
        assert!(
            tools
                .notes
                .iter()
                .any(|note| note.contains("settings file")),
            "{:?}",
            tools.notes
        );
    }

    /// Without a settings path: environment, then `PATH`, then the managed
    /// install. `adb` follows `scrcpy` into its folder when `PATH` has none.
    #[test]
    fn discovery_falls_through_env_then_path_then_managed() {
        let env = TempDir::new("order-env");
        let path = TempDir::new("order-path");
        let root = TempDir::new("order-root");
        let env_scrcpy = write_exe(&env.path, "scrcpy");
        let env_adb = write_exe(&env.path, "adb");
        let path_scrcpy = write_exe(&path.path, "scrcpy");
        let managed_scrcpy = write_exe(&root.path, "scrcpy");
        let managed_adb = write_exe(&root.path, "adb");

        let full = Search {
            scrcpy_env: Some(env_scrcpy.clone().into_os_string()),
            adb_env: Some(env_adb.clone().into_os_string()),
            path: Some(path.path.as_os_str().to_os_string()),
            pathext: Some(OsString::from(".EXE")),
            root: Some(root.path.clone()),
        };
        let from_env = Tools::discover_in(None, None, &full);
        assert_eq!(from_env.scrcpy, Some(env_scrcpy));
        assert_eq!(from_env.adb, Some(env_adb));

        let no_env = Search {
            scrcpy_env: None,
            adb_env: None,
            ..full.clone()
        };
        let from_path = Tools::discover_in(None, None, &no_env);
        assert_eq!(from_path.scrcpy, Some(path_scrcpy));
        assert_eq!(from_path.adb, None, "no adb on PATH and none beside scrcpy");

        let managed_only = Search {
            path: None,
            ..no_env.clone()
        };
        let from_root = Tools::discover_in(None, None, &managed_only);
        assert_eq!(from_root.scrcpy, Some(managed_scrcpy));
        assert_eq!(from_root.adb, Some(managed_adb), "adb ships beside scrcpy");
    }

    /// A saved path that no longer exists cannot break discovery.
    #[test]
    fn a_stale_settings_path_falls_back_to_discovery() {
        let env = TempDir::new("stale-env");
        let env_scrcpy = write_exe(&env.path, "scrcpy");
        let search = Search {
            scrcpy_env: Some(env_scrcpy.clone().into_os_string()),
            ..Search::default()
        };
        let missing = env.path.join("gone").join("scrcpy.exe");

        let tools = Tools::discover_in(Some(&missing), None, &search);

        assert_eq!(tools.scrcpy, Some(env_scrcpy));
        assert!(
            tools.notes.iter().any(|note| note.contains("falling back")),
            "{:?}",
            tools.notes
        );
    }

    /// A settings folder resolves the executable inside it, through the public
    /// entry point the supervisor uses.
    #[test]
    fn a_settings_folder_resolves_the_executable_inside_it() {
        let folder = TempDir::new("settings-folder");
        let scrcpy = write_exe(&folder.path, "scrcpy");

        let tools = Tools::discover_with(Some(&folder.path), None);

        assert_eq!(tools.scrcpy, Some(scrcpy));
    }

    // ---- first-run install policy ---------------------------------------

    #[test]
    fn a_found_scrcpy_needs_no_download() {
        let found = Path::new(r"C:\tools\scrcpy\scrcpy.exe");
        assert_eq!(
            auto_download_decision(Some(found), false, Some(HostPlatform::WindowsX64)),
            AutoDownload::NotNeeded
        );
        // Even with the download allowed and a platform that has an asset.
        assert_eq!(
            auto_download_decision(Some(found), true, None),
            AutoDownload::NotNeeded
        );
    }

    #[test]
    fn a_missing_scrcpy_installs_the_pinned_release() {
        assert_eq!(
            auto_download_decision(None, false, Some(HostPlatform::WindowsX64)),
            AutoDownload::Install
        );
    }

    #[test]
    fn the_kill_switch_beats_a_missing_scrcpy() {
        assert_eq!(
            auto_download_decision(None, true, Some(HostPlatform::LinuxX86_64)),
            AutoDownload::Disabled
        );
    }

    #[test]
    fn a_host_without_an_official_asset_is_skipped() {
        assert_eq!(
            auto_download_decision(None, false, None),
            AutoDownload::Unsupported
        );
    }

    #[test]
    fn the_no_download_flag_accepts_the_documented_spellings() {
        for on in ["1", "true", "TRUE", " yes ", "on"] {
            assert!(
                env_flag(Some(std::ffi::OsStr::new(on))),
                "{on:?} should disable downloads"
            );
        }
        for off in ["", "0", "false", "no", "off", "2", "yes-ish"] {
            assert!(
                !env_flag(Some(std::ffi::OsStr::new(off))),
                "{off:?} should not disable downloads"
            );
        }
        assert!(!env_flag(None));
    }

    // ---- tools root ------------------------------------------------------

    #[test]
    fn the_tools_root_override_wins_over_local_app_data() {
        let root = tools_root_from(
            Some(OsString::from(r#"  "D:\portable\scrcpy-tools"  "#)),
            Some(OsString::from(r"C:\Users\me\AppData\Local")),
            Some(OsString::from(r"C:\Users\me")),
        )
        .expect("an override is a root");
        assert_eq!(root, PathBuf::from(r"D:\portable\scrcpy-tools"));
    }

    #[test]
    fn the_default_tools_root_lives_under_local_app_data() {
        let root = tools_root_from(
            None,
            Some(OsString::from(r"C:\Users\me\AppData\Local")),
            Some(OsString::from(r"C:\Users\me")),
        )
        .expect("local app data is enough");
        assert_eq!(
            root,
            PathBuf::from(r"C:\Users\me\AppData\Local\ScrcpyDesk\tools\scrcpy")
        );
    }

    #[test]
    fn without_local_app_data_the_home_directory_is_used() {
        let root = tools_root_from(None, None, Some(OsString::from(r"C:\Users\me")))
            .expect("the home directory is enough");
        assert_eq!(root, PathBuf::from(r"C:\Users\me\.scrcpy-desk\tools"));
    }

    #[test]
    fn empty_values_are_unset_and_no_environment_means_no_root() {
        assert_eq!(
            tools_root_from(Some(OsString::from("   ")), None, None),
            None
        );
        assert_eq!(
            tools_root_from(None, Some(OsString::new()), Some(OsString::new())),
            None
        );
    }

    // ---- managed install discovery --------------------------------------

    #[test]
    fn the_managed_install_is_found_under_the_versioned_layout() {
        let Some(platform) = HostPlatform::current() else {
            return; // no official asset on this host; nothing to discover
        };
        let root = TempDir::new("managed");
        let directory = ReleaseAsset::pinned(platform).install_directory(&root.path);
        std::fs::create_dir_all(&directory).unwrap();
        let name = platform.required_files()[0];
        std::fs::write(directory.join(name), b"exe").unwrap();

        assert_eq!(managed_install(&root.path), Some(directory.join(name)));
    }

    #[test]
    fn a_portable_root_may_point_straight_at_an_extracted_release() {
        let root = TempDir::new("portable");
        let name = if cfg!(windows) {
            "scrcpy.exe"
        } else {
            "scrcpy"
        };
        std::fs::write(root.path.join(name), b"exe").unwrap();

        assert_eq!(managed_install(&root.path), Some(root.path.join(name)));
    }

    #[test]
    fn an_empty_tools_root_has_no_managed_install() {
        let root = TempDir::new("empty");
        assert_eq!(managed_install(&root.path), None);
    }

    // ---- stale staging cleanup ------------------------------------------

    #[test]
    fn stale_staging_entries_are_removed_but_version_directories_survive() {
        let root = TempDir::new("staging");
        let staging = root.path.join(STAGING_DIR);
        std::fs::create_dir_all(staging.join("4242-0")).unwrap();
        std::fs::write(staging.join("4242-0").join("partial.zip"), b"half").unwrap();
        std::fs::write(staging.join("leftover.bin"), b"half").unwrap();
        let version = root.path.join("5.0.1").join("win64");
        std::fs::create_dir_all(&version).unwrap();
        std::fs::write(version.join("scrcpy.exe"), b"exe").unwrap();

        assert_eq!(clean_staging(&root.path).unwrap(), 2);
        assert!(
            staging.is_dir(),
            "the staging parent is reused, not removed"
        );
        assert_eq!(std::fs::read_dir(&staging).unwrap().count(), 0);
        assert!(
            version.join("scrcpy.exe").is_file(),
            "version directories are never touched"
        );
        assert_eq!(clean_staging(&root.path).unwrap(), 0);
    }

    #[test]
    fn cleaning_a_missing_staging_area_is_not_an_error() {
        let root = TempDir::new("nostaging");
        assert_eq!(clean_staging(&root.path).unwrap(), 0);
    }

    // ---- download progress (scheme §2.3) --------------------------------

    #[test]
    fn progress_reports_one_step_per_full_mib() {
        let mut counter = ProgressCounter::default();
        let half = (PROGRESS_STEP / 2) as usize;
        assert_eq!(counter.add(half), 0);
        assert_eq!(counter.add(half - 1), 0);
        assert_eq!(
            counter.reported_bytes(),
            0,
            "a body under one step reports nothing"
        );
        assert_eq!(counter.add(1), 1, "the step fires exactly at one MiB");
        assert_eq!(counter.reported_bytes(), PROGRESS_STEP);
        assert_eq!(counter.add(1), 0, "the same step never reports twice");
        assert_eq!(counter.reported_bytes(), PROGRESS_STEP);
    }

    #[test]
    fn a_read_that_crosses_several_steps_reports_each_of_them() {
        let mut counter = ProgressCounter::default();
        let three_plus = (3 * PROGRESS_STEP + 7) as usize;
        assert_eq!(counter.add(three_plus), 3, "no milestone is skipped");
        assert_eq!(counter.reported_bytes(), 3 * PROGRESS_STEP);
        assert_eq!(counter.add((PROGRESS_STEP - 7) as usize), 1);
        assert_eq!(counter.reported_bytes(), 4 * PROGRESS_STEP);
    }

    /// A source whose reads are as large as the caller's buffer, so the test
    /// controls exactly how many bytes each `read` returns.
    struct MemorySource {
        files: Vec<(String, Vec<u8>)>,
    }

    impl ReleaseSource for MemorySource {
        fn open(&self, url: &str) -> Result<Box<dyn Read + Send>, CoreError> {
            self.files
                .iter()
                .find(|(candidate, _)| candidate == url)
                .map(|(_, bytes)| {
                    Box::new(std::io::Cursor::new(bytes.clone())) as Box<dyn Read + Send>
                })
                .ok_or_else(|| CoreError::Download(format!("404 {url}")))
        }
    }

    #[test]
    fn only_the_asset_body_reports_progress() {
        let asset_url = "https://example.invalid/scrcpy-win64-v5.0.1.zip";
        let manifest_url = "https://example.invalid/SHA256SUMS.txt";
        let source = MemorySource {
            files: vec![
                (manifest_url.to_string(), vec![b'a'; 200]),
                (
                    asset_url.to_string(),
                    vec![b'x'; (PROGRESS_STEP + 10) as usize],
                ),
            ],
        };
        let reports = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = reports.clone();
        let counted = CountingSource::new(source, asset_url, move |bytes| {
            sink.lock().expect("the test sink").push(bytes);
        });

        let mut manifest = Vec::new();
        counted
            .open(manifest_url)
            .expect("the manifest")
            .read_to_end(&mut manifest)
            .expect("the manifest reads");
        assert_eq!(manifest.len(), 200);
        assert!(
            reports.lock().expect("the test sink").is_empty(),
            "the tiny manifest must not log a download step"
        );

        let mut body = Vec::new();
        counted
            .open(asset_url)
            .expect("the asset")
            .read_to_end(&mut body)
            .expect("the asset reads");
        assert_eq!(body.len() as u64, PROGRESS_STEP + 10);
        assert_eq!(
            *reports.lock().expect("the test sink"),
            vec![PROGRESS_STEP],
            "one complete MiB, one line; the trailing 10 bytes report nothing"
        );
    }
}
