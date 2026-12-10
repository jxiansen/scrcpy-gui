//! Windows process containment and window messaging (scheme §4.3/§4.7).
//!
//! Every session gets its own Job Object with
//! `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`: closing the handle (normal exit, panic
//! unwind or process teardown) kills the scrcpy tree, so a hard-killed GUI
//! cannot leave orphans. Stopping first asks the mirror window to close with
//! `PostMessageW(WM_CLOSE)` and only falls back to `TerminateJobObject`.
//!
//! The module also holds the Unix stand-in for the Job Object: a session
//! spawned with `setsid()` leads its own process group, and stopping signals
//! that group with SIGINT and then SIGKILL (see [`group_stop_action`]).
//!
//! The module compiles everywhere: on non-Windows targets the same functions
//! exist but do nothing (the core of the app is Windows-first, see §4.7). This
//! is the only file allowed to use `unsafe` (the crate lint is `deny`).
#![allow(unsafe_code)]

use std::io;

/// How long a graceful stop waits for the window/process to finish (§4.3).
pub const GRACEFUL_STOP: std::time::Duration = std::time::Duration::from_secs(3);
/// How long the force-kill path waits before reporting a failed stop (§4.3).
pub const FORCE_STOP: std::time::Duration = std::time::Duration::from_secs(2);

// ---------------------------------------------------------------------------
// Unix process groups (scheme §4.3/§4.7)
// ---------------------------------------------------------------------------
//
// The rules stay free of FFI and clocks so they are unit-tested on every host,
// Windows included; only `isolate_session`, `signal_group` and
// `terminate_group` touch libc, and only on Unix.

/// The process group of one session on Unix.
///
/// The group id is recorded from the *spawned* pid and used for the rest of
/// that session's life. Like [`close_windows_for_pid`], this carries a small
/// pid-reuse exposure: if the process exits and the OS recycles its pid before
/// a queued stop deadline runs, the signal could reach an unrelated group. The
/// actor narrows that window by dropping its session on `Exited` — a late
/// deadline then finds no session and returns — but a fully race-free stop
/// needs pidfd support, which this phase does not use.
#[cfg_attr(not(unix), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessGroup(i32);

#[cfg_attr(not(unix), allow(dead_code))]
impl ProcessGroup {
    /// The group of a child started with `setsid`: pid == pgid.
    ///
    /// `None` for pid 0 (`child.id()` was unavailable) and for a pid that does
    /// not fit `pid_t`, so an unknown child is never signalled by guesswork.
    pub fn from_pid(pid: u32) -> Option<ProcessGroup> {
        i32::try_from(pid)
            .ok()
            .filter(|pid| *pid > 0)
            .map(ProcessGroup)
    }

    /// The `pgid` a signal call takes.
    pub fn id(self) -> i32 {
        self.0
    }
}

/// The group a freshly spawned child was isolated into, or `None` on Windows
/// where the Job Object covers the tree.
pub fn session_group(pid: u32) -> Option<ProcessGroup> {
    #[cfg(unix)]
    {
        ProcessGroup::from_pid(pid)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        None
    }
}

/// The signal a Unix group stop sends, in escalation order.
#[cfg_attr(not(unix), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupSignal {
    /// Ask politely: scrcpy handles SIGINT by finalising the recording and
    /// stopping its server (scheme §4.3).
    Interrupt,
    /// The last resort: SIGKILL to the whole group.
    Kill,
}

/// Where a Unix group stop stands.
#[cfg_attr(not(unix), allow(dead_code))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroupStopPhase {
    /// SIGINT not sent yet.
    #[default]
    Idle,
    /// SIGINT sent; the graceful budget is running.
    Asked,
    /// SIGKILL sent; the forced budget is running.
    Forced,
}

/// What one step of the Unix stop does.
#[cfg_attr(not(unix), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupStopAction {
    /// Send `signal` to the group, then wait `wait` for the next step.
    Signal {
        signal: GroupSignal,
        wait: std::time::Duration,
    },
    /// The group outlived SIGKILL: the stop failed.
    GaveUp,
}

/// The Unix stop policy (scheme §4.3), pure: phase -> next phase and action.
///
/// `Idle` sends SIGINT and waits the same [`GRACEFUL_STOP`] the Windows
/// `WM_CLOSE` path gives; `Asked` escalates to SIGKILL and waits the same
/// [`FORCE_STOP`] `TerminateJobObject` gets; `Forced` gives up. Both platforms
/// therefore report `StopFailed` on the same timeline.
#[cfg_attr(not(unix), allow(dead_code))]
pub fn group_stop_action(phase: GroupStopPhase) -> (GroupStopPhase, GroupStopAction) {
    match phase {
        GroupStopPhase::Idle => (
            GroupStopPhase::Asked,
            GroupStopAction::Signal {
                signal: GroupSignal::Interrupt,
                wait: GRACEFUL_STOP,
            },
        ),
        GroupStopPhase::Asked => (
            GroupStopPhase::Forced,
            GroupStopAction::Signal {
                signal: GroupSignal::Kill,
                wait: FORCE_STOP,
            },
        ),
        GroupStopPhase::Forced => (GroupStopPhase::Forced, GroupStopAction::GaveUp),
    }
}

/// Starts the child in the platform's containment.
///
/// Unix: `setsid()` between `fork` and `exec`, so the child leads a new session
/// and process group (`pid == pgid`) and is detached from the terminal. The
/// hook is `tokio::process::Command::pre_exec`, which forwards to the std
/// `std::os::unix::process::CommandExt::pre_exec` hook; it only calls `setsid`,
/// which is async-signal-safe and touches no allocator. A failure becomes the
/// spawn error instead of a child that cannot be signalled as a group. Windows
/// does nothing here — the Job Object is assigned right after `spawn`.
pub fn isolate_session(command: &mut tokio::process::Command) {
    #[cfg(unix)]
    {
        // Captured before spawn: the supervisor process that will be this
        // child's parent. PDEATHSIG fires when the parent *thread* dies, so
        // in practice this covers supervisor/runtime shutdown on Linux; on
        // macOS there is no PDEATHSIG and the second call is a no-op error
        // we deliberately ignore (group signalling still applies).
        let parent_pid = std::process::id() as libc::pid_t;
        // SAFETY: `setsid`/`prctl`/`getppid` are async-signal-safe and
        // allocation-free; the closure captures only the parent pid copy.
        unsafe {
            command.pre_exec(move || {
                // SAFETY: `setsid` takes no arguments and has no memory effects.
                if libc::setsid() == -1 {
                    return Err(io::Error::last_os_error());
                }
                #[cfg(target_os = "linux")]
                {
                    // Ask the kernel to SIGTERM us when the supervisor exits,
                    // so a hard-killed GUI does not orphan the mirror. Guard
                    // the fork→prctl race: if we were already reparented,
                    // exit immediately instead of lingering unsupervised.
                    // SAFETY: fixed option/signum integers.
                    let _ = libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM as usize);
                    if libc::getppid() != parent_pid {
                        libc::_exit(127);
                    }
                }
                Ok(())
            });
        }
    }
    #[cfg(not(unix))]
    {
        let _ = command;
    }
}

/// Sends `signal` to every process in `group` (`killpg`).
#[cfg(unix)]
pub fn signal_group(group: ProcessGroup, signal: GroupSignal) -> io::Result<()> {
    let number = signal_number(signal);
    // SAFETY: `killpg` takes two integers and has no memory side effects.
    let sent = unsafe { libc::killpg(group.id(), number) };
    if sent == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// The last-resort kill used by shutdown and session replacement: the recorded
/// group when there is one, the single pid otherwise.
#[cfg(unix)]
pub fn terminate_group(pid: u32, group: Option<ProcessGroup>) {
    if let Some(group) = group {
        let _ = signal_group(group, GroupSignal::Kill);
        return;
    }
    let Ok(pid) = i32::try_from(pid) else {
        return;
    };
    if pid <= 0 {
        return;
    }
    // SAFETY: `kill` takes two integers and has no memory side effects.
    unsafe {
        libc::kill(pid, libc::SIGKILL);
    }
}

/// The libc numbers behind [`GroupSignal`], kept next to the mapping.
#[cfg(unix)]
fn signal_number(signal: GroupSignal) -> i32 {
    match signal {
        GroupSignal::Interrupt => libc::SIGINT,
        GroupSignal::Kill => libc::SIGKILL,
    }
}

/// A per-session Job Object. Dropping it kills every process still in the job.
#[cfg(windows)]
pub struct SessionJob {
    /// `HANDLE` kept as `usize` so the type stays `Send` without an unsafe impl.
    raw: usize,
}

#[cfg(windows)]
impl SessionJob {
    /// Creates the job and enables "kill the whole tree when the handle closes".
    pub fn create() -> io::Result<SessionJob> {
        use std::mem::{size_of, zeroed};
        use std::ptr;
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::{
            CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };

        // SAFETY: the null security attributes and name are the documented
        // "anonymous job" form; the handle is checked before use.
        unsafe {
            let handle = CreateJobObjectW(ptr::null(), ptr::null());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let configured = SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if configured == 0 {
                let error = io::Error::last_os_error();
                CloseHandle(handle);
                return Err(error);
            }
            Ok(SessionJob {
                raw: handle as usize,
            })
        }
    }

    fn handle(&self) -> windows_sys::Win32::Foundation::HANDLE {
        self.raw as windows_sys::Win32::Foundation::HANDLE
    }

    /// Puts the freshly spawned child into the job.
    ///
    /// There is a tiny window between `spawn` and this call; scheme §4.3 calls
    /// it out and defers the atomic `CreateProcessW` variant to Phase 2.
    pub fn assign_child(&self, child: &tokio::process::Child) -> io::Result<()> {
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;

        let Some(raw) = child.raw_handle() else {
            return Err(io::Error::other("child process handle is gone"));
        };
        // SAFETY: both handles are valid for the duration of the call.
        let assigned = unsafe {
            AssignProcessToJobObject(self.handle(), raw as windows_sys::Win32::Foundation::HANDLE)
        };
        if assigned == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    /// `TerminateJobObject`: kills the child and everything it spawned.
    pub fn terminate(&self) -> io::Result<()> {
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;

        // SAFETY: the job handle is owned by `self`.
        let terminated = unsafe { TerminateJobObject(self.handle(), 1) };
        if terminated == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
}

#[cfg(windows)]
impl Drop for SessionJob {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;

        if self.raw != 0 {
            // SAFETY: the handle is owned by `self` and closed exactly once.
            unsafe {
                CloseHandle(self.handle());
            }
        }
    }
}

/// Fallback for non-Windows targets: no containment, no-op calls.
#[cfg(not(windows))]
pub struct SessionJob;

#[cfg(not(windows))]
impl SessionJob {
    pub fn create() -> io::Result<SessionJob> {
        Ok(SessionJob)
    }

    pub fn assign_child(&self, _child: &tokio::process::Child) -> io::Result<()> {
        Ok(())
    }

    /// Windows-only call site: the Unix stop path kills the process group
    /// through `terminate_group` instead.
    #[cfg_attr(unix, allow(dead_code))]
    pub fn terminate(&self) -> io::Result<()> {
        Ok(())
    }
}

/// Keeps a console child from flashing a window on Windows (§4.7).
pub fn hide_console(command: &mut tokio::process::Command) {
    #[cfg(windows)]
    {
        command.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    {
        let _ = command;
    }
}

/// The `std::process` twin of [`hide_console`], for blocking helpers.
pub fn hide_std_console(command: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        command.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    {
        let _ = command;
    }
}

/// Asks every visible top-level window owned by `pid` to close (`WM_CLOSE`).
///
/// Returns how many messages were posted. scrcpy translates SDL_QUIT into a
/// clean shutdown, which is what lets it finalise a recording (§4.3).
///
/// Windows-only call site: on Unix the stop path signals the process group, so
/// the unused no-op has to be allowed there.
#[cfg_attr(unix, allow(dead_code))]
pub fn close_windows_for_pid(pid: u32) -> usize {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{LPARAM, TRUE};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible,
            PostMessageW, WM_CLOSE,
        };

        struct Search {
            pid: u32,
            windows: Vec<isize>,
        }

        unsafe extern "system" fn visit(
            window: windows_sys::Win32::Foundation::HWND,
            data: LPARAM,
        ) -> windows_sys::Win32::Foundation::BOOL {
            // SAFETY: `data` is the `&mut Search` passed to `EnumWindows`.
            let search = unsafe { &mut *(data as *mut Search) };
            let mut owner = 0u32;
            // SAFETY: the callback receives a valid window handle.
            unsafe {
                GetWindowThreadProcessId(window, &mut owner);
            }
            if owner == search.pid
                // SAFETY: the handle stays valid for the duration of the call.
                && unsafe { IsWindowVisible(window) } != 0
                // SAFETY: same handle, read-only query.
                && unsafe { GetWindowTextLengthW(window) } > 0
            {
                search.windows.push(window as isize);
            }
            TRUE
        }

        let mut search = Search {
            pid,
            windows: Vec::new(),
        };
        // SAFETY: the callback is `extern "system"` and only touches `Search`.
        unsafe {
            EnumWindows(
                Some(visit),
                (&mut search as *mut Search).cast::<std::ffi::c_void>() as LPARAM,
            );
        }
        let mut posted = 0;
        for window in search.windows {
            let window = window as windows_sys::Win32::Foundation::HWND;
            // SAFETY: the handles came from `EnumWindows` in this call.
            if unsafe { PostMessageW(window, WM_CLOSE, 0, 0) } != 0 {
                posted += 1;
            }
        }
        posted
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        0
    }
}

/// Force-terminates one process by PID (fallback when the Job is unavailable).
///
/// Part of the Windows stop path only; Unix kills the process group instead.
#[cfg_attr(unix, allow(dead_code))]
pub fn terminate_pid(pid: u32) -> io::Result<()> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, FALSE};
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_TERMINATE, TerminateProcess,
        };

        // SAFETY: the handle is checked, used once and closed.
        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE, FALSE, pid);
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let terminated = TerminateProcess(handle, 1);
            let error = io::Error::last_os_error();
            CloseHandle(handle);
            if terminated == 0 { Err(error) } else { Ok(()) }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Ok(())
    }
}

/// Centres the mirror window of `pid` on the work area of its monitor.
///
/// The scan is the one [`close_windows_for_pid`] uses (`EnumWindows`, same
/// process, visible, titled), narrowed to the largest window so a helper window
/// can never win. A minimized window is skipped: moving it would only change
/// where it reappears, and restoring it is the user's decision.
///
/// The window keeps its size (`SWP_NOSIZE`), its z-order (`SWP_NOZORDER`) and
/// its focus (`SWP_NOACTIVATE`); only the position changes. Returns whether a
/// window was found and moved, so the caller can report a miss instead of
/// claiming success.
pub fn recenter_window_for_pid(pid: u32) -> bool {
    #[cfg(windows)]
    {
        use std::mem::zeroed;
        use windows_sys::Win32::Foundation::{LPARAM, RECT, TRUE};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GetWindowRect, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic,
            IsWindowVisible, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
        };

        struct Search {
            pid: u32,
            largest: Option<(isize, i64)>,
        }

        unsafe extern "system" fn visit(
            window: windows_sys::Win32::Foundation::HWND,
            data: LPARAM,
        ) -> windows_sys::Win32::Foundation::BOOL {
            // SAFETY: `data` is the `&mut Search` passed to `EnumWindows`.
            let search = unsafe { &mut *(data as *mut Search) };
            let mut owner = 0u32;
            let mut rect: RECT = unsafe { zeroed() };
            // SAFETY: `window` comes from the enumeration; every call only
            // reads and none outlives this callback.
            let candidate = unsafe {
                GetWindowThreadProcessId(window, &mut owner);
                owner == search.pid
                    && IsWindowVisible(window) != 0
                    && IsIconic(window) == 0
                    && GetWindowTextLengthW(window) > 0
                    && GetWindowRect(window, &mut rect) != 0
            };
            if candidate {
                let area = i64::from(rect.right - rect.left) * i64::from(rect.bottom - rect.top);
                if search.largest.is_none_or(|(_, best)| area > best) {
                    search.largest = Some((window as isize, area));
                }
            }
            TRUE
        }

        let mut search = Search { pid, largest: None };
        // SAFETY: the callback is `extern "system"` and only touches `Search`.
        unsafe {
            EnumWindows(
                Some(visit),
                (&mut search as *mut Search).cast::<std::ffi::c_void>() as LPARAM,
            );
        }
        let Some((window, _)) = search.largest.filter(|(_, area)| *area > 0) else {
            return false;
        };
        let window = window as windows_sys::Win32::Foundation::HWND;

        let mut rect: RECT = unsafe { zeroed() };
        // SAFETY: the handle came from the enumeration above; read-only.
        if unsafe { GetWindowRect(window, &mut rect) } == 0 {
            return false;
        }
        let size = (rect.right - rect.left, rect.bottom - rect.top);
        // The monitor the window sits on now, so "centre" means its own screen;
        // the primary work area is the fallback when the query fails.
        let Some(work) = monitor_work_area(window).or_else(primary_work_area) else {
            return false;
        };
        let (x, y) = centered_origin(work, size);
        // SAFETY: the handle is still valid; a failed move is reported, not
        // retried.
        unsafe {
            SetWindowPos(
                window,
                std::ptr::null_mut(),
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            ) != 0
        }
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        false
    }
}

/// The top-left corner that centres `size` in `work`, clamped so a window
/// larger than the monitor keeps its top-left corner on screen.
// On non-Windows hosts only the tests call this.
#[cfg_attr(not(windows), allow(dead_code))]
fn centered_origin(work: (i32, i32, i32, i32), size: (i32, i32)) -> (i32, i32) {
    let (left, top, width, height) = work;
    (
        (left + (width - size.0) / 2).max(left),
        (top + (height - size.1) / 2).max(top),
    )
}

/// `(left, top, width, height)` of the work area of the monitor `window` is on.
#[cfg(windows)]
fn monitor_work_area(window: windows_sys::Win32::Foundation::HWND) -> Option<(i32, i32, i32, i32)> {
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };

    // SAFETY: `window` is a live handle and the nearest monitor is the one the
    // user sees the window on.
    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
    if monitor.is_null() {
        return None;
    }
    let mut info: MONITORINFO = unsafe { zeroed() };
    info.cbSize = size_of::<MONITORINFO>() as u32;
    // SAFETY: `info` is sized and the monitor handle is valid for this call.
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return None;
    }
    Some((
        info.rcWork.left,
        info.rcWork.top,
        info.rcWork.right - info.rcWork.left,
        info.rcWork.bottom - info.rcWork.top,
    ))
}

/// `SPI_GETWORKAREA`: the primary monitor's work area (without the taskbar),
/// used when [`monitor_work_area`] cannot answer.
#[cfg(windows)]
fn primary_work_area() -> Option<(i32, i32, i32, i32)> {
    use std::mem::zeroed;
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETWORKAREA, SystemParametersInfoW};

    let mut rect: RECT = unsafe { zeroed() };
    // SAFETY: `SPI_GETWORKAREA` fills the `RECT` it is given and reads nothing
    // else; the update flag is 0 (query only).
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            (&mut rect as *mut RECT).cast::<std::ffi::c_void>(),
            0,
        )
    };
    if read == 0 {
        return None;
    }
    Some((
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    ))
}

/// Local console clock, `hh:mm:ss`.
pub fn local_hms() -> String {
    let (year, month, day, hour, minute, second) = local_now();
    let _ = (year, month, day);
    format!("{hour:02}:{minute:02}:{second:02}")
}

/// Local recording-file stamp, `YYYYMMDD-HHMMSS`.
pub fn local_stamp() -> String {
    let (year, month, day, hour, minute, second) = local_now();
    format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}")
}

/// `(year, month, day, hour, minute, second)` in local time.
fn local_now() -> (u16, u16, u16, u16, u16, u16) {
    #[cfg(windows)]
    {
        use std::mem::zeroed;
        use windows_sys::Win32::Foundation::SYSTEMTIME;
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;

        // SAFETY: `GetLocalTime` writes a `SYSTEMTIME` and cannot fail.
        unsafe {
            let mut time: SYSTEMTIME = zeroed();
            GetLocalTime(&mut time);
            (
                time.wYear,
                time.wMonth,
                time.wDay,
                time.wHour,
                time.wMinute,
                time.wSecond,
            )
        }
    }
    #[cfg(not(windows))]
    {
        // UTC fallback: good enough for a console line on unsupported targets.
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs())
            .unwrap_or(0);
        let day = seconds / 86_400;
        let time = seconds % 86_400;
        (
            1970,
            1,
            1 + (day % 365) as u16,
            (time / 3600) as u16,
            ((time / 60) % 60) as u16,
            (time % 60) as u16,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_clock_fields_are_two_digits() {
        let clock = local_hms();
        assert_eq!(clock.len(), 8, "{clock}");
        assert_eq!(clock.matches(':').count(), 2);
        let stamp = local_stamp();
        assert_eq!(stamp.len(), 15, "{stamp}");
        assert_eq!(stamp.as_bytes()[8], b'-');
    }

    #[test]
    fn stop_budgets_match_the_scheme() {
        assert_eq!(GRACEFUL_STOP.as_secs(), 3);
        assert_eq!(FORCE_STOP.as_secs(), 2);
    }

    // ---- Unix process groups (scheme §4.3/§4.7) -------------------------

    /// `setsid` makes the child the leader of its own group, so the recorded
    /// group id is the spawned pid; an unknown pid must never be signalled.
    #[test]
    fn a_process_group_is_recorded_from_the_child_pid() {
        assert_eq!(ProcessGroup::from_pid(4242), Some(ProcessGroup(4242)));
        assert_eq!(
            ProcessGroup::from_pid(4242).map(ProcessGroup::id),
            Some(4242)
        );
        assert_eq!(ProcessGroup::from_pid(0), None, "no pid means no group");
        assert_eq!(
            ProcessGroup::from_pid(u32::MAX),
            None,
            "a pid that does not fit pid_t is not guessed at"
        );
    }

    /// Idle sends SIGINT and waits the graceful budget; the next step escalates
    /// to SIGKILL with the forced budget; after that the stop has failed.
    #[test]
    fn the_unix_stop_escalates_from_sigint_to_sigkill() {
        let (phase, action) = group_stop_action(GroupStopPhase::Idle);
        assert_eq!(phase, GroupStopPhase::Asked);
        assert_eq!(
            action,
            GroupStopAction::Signal {
                signal: GroupSignal::Interrupt,
                wait: GRACEFUL_STOP,
            }
        );

        let (phase, action) = group_stop_action(phase);
        assert_eq!(phase, GroupStopPhase::Forced);
        assert_eq!(
            action,
            GroupStopAction::Signal {
                signal: GroupSignal::Kill,
                wait: FORCE_STOP,
            }
        );

        let (phase, action) = group_stop_action(phase);
        assert_eq!(phase, GroupStopPhase::Forced, "no fourth step");
        assert_eq!(action, GroupStopAction::GaveUp);
    }

    /// Both platforms use the same 3 s + 2 s timeline, so a stop failure is
    /// reported at the same moment on Windows and Unix.
    #[test]
    fn the_unix_stop_shares_the_windows_budgets() {
        let (_, first) = group_stop_action(GroupStopPhase::Idle);
        let (_, second) = group_stop_action(GroupStopPhase::Asked);
        assert_eq!(
            first,
            GroupStopAction::Signal {
                signal: GroupSignal::Interrupt,
                wait: std::time::Duration::from_secs(3),
            }
        );
        assert_eq!(
            second,
            GroupStopAction::Signal {
                signal: GroupSignal::Kill,
                wait: std::time::Duration::from_secs(2),
            }
        );
    }

    /// A whole stop spends at most 5 s waiting before `StopFailed`, and the
    /// phase machine never loops back to an earlier signal.
    #[test]
    fn the_unix_stop_ends_in_five_seconds_at_most() {
        let mut phase = GroupStopPhase::default();
        let mut waited = std::time::Duration::ZERO;
        let mut signals = Vec::new();
        loop {
            let (next, action) = group_stop_action(phase);
            match action {
                GroupStopAction::Signal { signal, wait } => {
                    signals.push(signal);
                    waited += wait;
                    phase = next;
                }
                GroupStopAction::GaveUp => break,
            }
        }
        assert_eq!(signals, [GroupSignal::Interrupt, GroupSignal::Kill]);
        assert_eq!(waited, std::time::Duration::from_secs(5));
    }

    /// The libc mapping is what the enum promises (Unix only: the constants do
    /// not exist elsewhere).
    #[cfg(unix)]
    #[test]
    fn the_group_signals_map_to_sigint_and_sigkill() {
        assert_eq!(signal_number(GroupSignal::Interrupt), libc::SIGINT);
        assert_eq!(signal_number(GroupSignal::Kill), libc::SIGKILL);
        assert_ne!(libc::SIGINT, libc::SIGKILL);
    }

    /// Closing a PID that cannot exist is a quiet no-op.
    #[test]
    fn closing_windows_of_an_unknown_pid_finds_nothing() {
        assert_eq!(close_windows_for_pid(u32::MAX), 0);
    }

    /// Centring uses the work area of the window's own monitor.
    #[test]
    fn the_window_centre_lands_on_the_monitor_centre() {
        // Primary 1920x1080, a 960x540 mirror window.
        assert_eq!(centered_origin((0, 0, 1920, 1080), (960, 540)), (480, 270));
        // A second monitor to the right: centre relative to its work area,
        // which starts at the monitor's left edge, not at zero.
        assert_eq!(
            centered_origin((1920, 0, 1280, 1024), (640, 512)),
            (2240, 256)
        );
        // A work area with a taskbar on top.
        assert_eq!(centered_origin((0, 48, 1920, 1032), (960, 516)), (480, 306));
    }

    /// A window bigger than the monitor keeps its title bar on screen.
    #[test]
    fn an_oversized_window_is_clamped_to_the_work_area() {
        assert_eq!(centered_origin((100, 50, 800, 600), (1000, 700)), (100, 50));
        assert_eq!(
            centered_origin((-1920, 0, 1920, 1080), (2000, 400)),
            (-1920, 340)
        );
    }

    /// Recentring a PID that owns no window declines instead of moving
    /// something else.
    #[test]
    fn recentering_an_unknown_pid_declines() {
        assert!(!recenter_window_for_pid(u32::MAX));
    }
}
