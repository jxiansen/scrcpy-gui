//! Scrcpy Desk: a CPUI console for scrcpy.
//!
//! Two entry paths, both behind [`main_entry`] so the binary in `main.rs` stays
//! a wrapper and integration tests can drive the very same modules the window
//! draws with:
//!
//! - the window: `RealBackend` (the supervisor from `supervisor.rs`) unless
//!   `SCRCPY_DESK_FAKE=1`, which keeps the in-memory demo backend;
//! - `--snap <out.png>`: one offscreen frame of the demo state, no window.
//!
//! The real path also loads `config.toml` (scheme §4.5), claims the
//! single-instance name and hands the listener to `DeskApp`, which creates the
//! tray and global shortcut from its first `update` (scheme §4.4).
//!
//! Every module is declared here once, as `pub mod`: `tests/visual.rs` imports
//! them instead of pulling the files in with `#[path]`, so the gate renders the
//! same code the application runs and module unit tests run once, not twice.
//!
//! See `README.md` for the wiring contract and `docs/cpui-scheme-from-scratch.md`
//! §4.2/§4.3/§4.4/§4.5/§4.7 for the rules this implements.

pub mod app;
pub mod backend;
pub mod i18n;
pub mod persist;
pub mod platform;
pub mod real_backend;
pub mod snapshot;
pub mod state;
pub mod supervisor;
pub mod theme;
pub mod tools;
pub mod view;
pub mod win32;

use std::path::PathBuf;

use crate::backend::FakeBackend;
use crate::platform::InstanceClaim;
use crate::real_backend::RealBackend;
use crate::state::{AppEvent, DeskState, LogLevel, LogLine};

/// The process entry point: `main.rs` calls this and nothing else.
///
/// The order is the contract: catalogs are installed before the first frame,
/// `--snap` exits before any window or single-instance work, then settings load
/// ahead of the window options, and the single instance is claimed before the
/// supervisor starts.
pub fn main_entry() -> Result<(), cpui::Error> {
    // Embedded Fluent catalogs (scheme §4.6), installed before the first frame
    // so the framework language is settled while no window exists.
    i18n::install();

    let snap = match snap_argument() {
        Ok(snap) => snap,
        Err(error) => {
            eprintln!("scrcpy-desk: {error}");
            std::process::exit(2);
        }
    };
    if let Some(path) = snap {
        return match snapshot::run(&path) {
            Ok(bytes) => {
                println!("snapshot: {} ({bytes} bytes)", path.display());
                Ok(())
            }
            Err(error) => {
                eprintln!("scrcpy-desk: snapshot failed: {error}");
                std::process::exit(1);
            }
        };
    }

    // `SCRCPY_DESK_FAKE=1` keeps the deterministic demo for UI work. It skips
    // the single instance, tray and global shortcut, but still loads and saves
    // the persisted settings.
    let fake = std::env::var("SCRCPY_DESK_FAKE").is_ok_and(|value| value.trim() == "1");
    if fake {
        eprintln!("scrcpy-desk: demo backend (SCRCPY_DESK_FAKE=1)");
        let loaded = persist::Loaded::load();
        let mut state = DeskState::demo(std::time::Instant::now());
        loaded.config.apply(&mut state);
        if let Some(notice) = &loaded.notice {
            log(&mut state, LogLevel::Warn, "config", notice.clone());
        }
        let appearance = state.settings.appearance;
        let theme = state.settings.theme.clone();
        let app = app::DeskApp::with_config(state, Box::new(FakeBackend::new()), loaded);
        return cpui::run_in_background(app::root_options(appearance, &theme), app);
    }

    // Persisted settings first: the window options and the first frame both
    // need the appearance, and a reset must be reported on the console.
    let loaded = persist::Loaded::load();
    let mut state = DeskState::blank();
    loaded.config.apply(&mut state);
    if let Some(notice) = &loaded.notice {
        log(&mut state, LogLevel::Warn, "config", notice.clone());
    }
    let appearance = state.settings.appearance;

    // Single instance: the first process binds and keeps the listener; a
    // second one asks the first to show its window and exits (scheme §4.4).
    let instance = match platform::claim_single_instance() {
        InstanceClaim::Secondary => {
            println!("Scrcpy Desk is already running; asked it to show its window.");
            return Ok(());
        }
        InstanceClaim::Primary(instance) => instance,
        InstanceClaim::Unavailable(reason) => {
            eprintln!("scrcpy-desk: single instance unavailable: {reason}");
            log(&mut state, LogLevel::Warn, "platform", reason);
            platform::SingleInstance::none()
        }
    };

    let backend = match RealBackend::start() {
        Ok(backend) => backend,
        Err(error) => {
            // A supervisor thread that cannot start is a programming or OS
            // limit error, not a reason to keep a black window: say so and
            // fall back to the demo so the UI still opens.
            eprintln!(
                "scrcpy-desk: the supervisor could not start ({error}); using the demo backend"
            );
            let app = app::DeskApp::new(Box::new(FakeBackend::new()));
            return cpui::run_in_background(
                app::root_options(appearance, &state.settings.theme),
                app,
            );
        }
    };

    let theme = state.settings.theme.clone();
    let app = app::DeskApp::with_persist(state, Box::new(backend), loaded, instance);
    cpui::run_in_background(app::root_options(appearance, &theme), app)
}

fn log(state: &mut DeskState, level: LogLevel, source: &'static str, text: String) {
    state::apply(
        state,
        AppEvent::Log(LogLine::new(win32::local_hms(), level, source, text)),
    );
}

/// `--snap out.png` or `--snap=out.png`; anything else is ignored so the
/// platform's own arguments never confuse the app.
fn snap_argument() -> Result<Option<PathBuf>, String> {
    let mut args = std::env::args_os().skip(1);
    while let Some(argument) = args.next() {
        if argument == "--snap" {
            return match args.next() {
                Some(path) => Ok(Some(PathBuf::from(path))),
                None => Err(String::from(
                    "--snap needs an output path: --snap <out.png>",
                )),
            };
        }
        if let Some(value) = argument
            .to_str()
            .and_then(|argument| argument.strip_prefix("--snap="))
        {
            return Ok(Some(PathBuf::from(value)));
        }
    }
    Ok(None)
}
