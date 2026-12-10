//! The Scrcpy Desk executable: a thin wrapper over [`scrcpy_desk::main_entry`].
//!
//! Every module lives in the library (`src/lib.rs`), so integration tests such
//! as `tests/visual.rs` import the same code the window runs. This file only
//! keeps what belongs to the executable itself.

// No console window in any build (scheme §4.7): the GUI is the interface,
// and a console black window behind it reads as a bug. Dev diagnostics go
// to the in-app console pane and the watcher log instead of stderr.
#![windows_subsystem = "windows"]

fn main() -> Result<(), cpui::Error> {
    scrcpy_desk::main_entry()
}
