//! The Scrcpy Desk executable: a thin wrapper over [`scrcpy_desk::main_entry`].
//!
//! Every module lives in the library (`src/lib.rs`), so integration tests such
//! as `tests/visual.rs` import the same code the window runs. This file only
//! keeps what belongs to the executable itself.

// Hide the console window in release builds (scheme §4.7); keep it in debug so
// adb/scrcpy logs stay visible while developing.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> Result<(), cpui::Error> {
    scrcpy_desk::main_entry()
}
