//! ScrcpyGUI, rebuilt on Rune's native UI framework.
//!
//! The React/Tauri frontend and the tauri command layer are gone. Rune owns the
//! window and event loop; `backend::commands` keeps the scrcpy/adb logic and
//! emits events into a channel that `Ui::poll` drains on the UI thread.

// Release builds are a GUI, not a console program: without this, Windows
// attaches a console window to the process when it is launched from Explorer or
// Start-Process. Debug builds keep the console so Rune's logs stay visible.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// Lints the ported command layer trips that are not worth restructuring.
#![allow(clippy::collapsible_if)]
#![allow(clippy::items_after_test_module)]
#![allow(clippy::too_many_arguments)]

mod backend;
mod i18n;
mod icons;
mod platform;
mod ui;

use rune::prefs::Prefs;
use rune::{AppSpec, Tx, Waker};

use crate::backend::commands;
use crate::ui::Ui;
use crate::ui::state::{Device, SavedWindow, SessionKind, SessionSnapshot};

fn scene_dark(s: &mut Ui) {
    s.apply_fixture(false, SessionKind::Mirror);
}

fn scene_light(s: &mut Ui) {
    s.apply_fixture(true, SessionKind::Mirror);
}

fn scene_camera(s: &mut Ui) {
    s.apply_fixture(false, SessionKind::Camera);
}

fn scene_desktop(s: &mut Ui) {
    s.apply_fixture(false, SessionKind::Desktop);
}

fn scene_en(s: &mut Ui) {
    s.apply_fixture(false, SessionKind::Mirror);
    s.set_locale("en");
}

fn scene_ar(s: &mut Ui) {
    s.apply_fixture(false, SessionKind::Mirror);
    s.set_locale("ar");
}

fn scene_empty(s: &mut Ui) {
    s.apply_fixture(false, SessionKind::Mirror);
    s.devices.clear();
    s.mdns.clear();
    s.history.clear();
    s.logs.clear();
    s.config.device.clear();
}

fn scene_running(s: &mut Ui) {
    s.apply_fixture(false, SessionKind::Mirror);
    let device = s.config.device.clone();
    s.running.insert(device.clone(), true);
    s.session_started.insert(
        device,
        std::time::Instant::now() - std::time::Duration::from_secs(754),
    );
    s.logs
        .push(("12:34:56".into(), "[SYSTEM] Session started".into()));
}

fn advanced_open(s: &mut Ui, tab: SessionKind) {
    s.apply_fixture(false, tab);
    s.advanced_open = true;
    s.advanced_group = Some("picture".into());
}

fn scene_adv_mirror(s: &mut Ui) {
    advanced_open(s, SessionKind::Mirror);
}

fn scene_adv_camera(s: &mut Ui) {
    advanced_open(s, SessionKind::Camera);
}

fn scene_adv_desktop(s: &mut Ui) {
    advanced_open(s, SessionKind::Desktop);
}

fn scene_about(s: &mut Ui) {
    s.apply_fixture(false, SessionKind::Mirror);
    s.about_open = true;
}

fn scene_default(s: &mut Ui) {
    s.apply_fixture(false, SessionKind::Mirror);
    s.dev_mode = false;
}

fn scene_shortcuts(s: &mut Ui) {
    s.apply_fixture(false, SessionKind::Mirror);
    s.shortcuts_open = true;
}

fn scene_drawer(s: &mut Ui) {
    s.apply_fixture(false, SessionKind::Mirror);
    s.settings_open = true;
}

fn scene_narrow(s: &mut Ui) {
    advanced_open(s, SessionKind::Desktop);
}

fn scene_blocked(s: &mut Ui) {
    s.apply_fixture(false, SessionKind::Mirror);
    s.scrcpy_ok = Some(false);
    s.scrcpy_message = "scrcpy not found".into();
}

fn scene_multi(s: &mut Ui) {
    s.apply_fixture(false, SessionKind::Mirror);
    s.devices.push(Device {
        serial: "10.0.0.8:5555".into(),
        model: "Pixel 7".into(),
        friendly: Some("Pixel 7".into()),
    });
    s.running.insert("706fc5a1".into(), true);
    s.running.insert("10.0.0.8:5555".into(), true);
    s.session_started.insert(
        "706fc5a1".into(),
        std::time::Instant::now() - std::time::Duration::from_secs(754),
    );
    s.session_started.insert(
        "10.0.0.8:5555".into(),
        std::time::Instant::now() - std::time::Duration::from_secs(120),
    );
    let mut camera = s.config.clone();
    camera.session_mode = "camera".into();
    camera.camera_ar = Some("16:9".into());
    camera.fps = Some(30);
    s.session_snapshots.insert(
        "10.0.0.8:5555".into(),
        SessionSnapshot {
            mode: SessionKind::Camera,
            config: camera,
        },
    );
    s.logs
        .push(("12:34:56".into(), "[SYSTEM] 2 sessions running".into()));
}

fn setup(ui: &mut Ui, waker: Waker) {
    // `Ui::default` starts on Mirror before the prefs are read; restore the
    // capture tab the user last saved. `set_tab` also writes `session_mode`.
    let tab = session_tab(&ui.config.session_mode);
    ui.set_tab(tab);
    ui.setup(waker);
}

/// The persisted `session_mode` back to its tab. Unknown or missing values keep
/// mirror, matching the old frontend's fallback.
fn session_tab(mode: &str) -> SessionKind {
    match mode.trim().to_ascii_lowercase().as_str() {
        "camera" => SessionKind::Camera,
        "desktop" => SessionKind::Desktop,
        _ => SessionKind::Mirror,
    }
}

fn poll(ui: &mut Ui, _dt: f64, tx: &mut Tx) -> bool {
    let changed = ui.poll();
    // The session panel shows an elapsed timer; wake once a second while a
    // session is live instead of returning true on every frame.
    if !ui.running.is_empty() {
        tx.wake_after(std::time::Duration::from_secs(1));
    }
    // Live toasts animate their countdown bar.
    if !ui.toasts.is_empty() {
        tx.wake_after(std::time::Duration::from_millis(100));
        return true;
    }
    changed
}

/// Escape dismisses the topmost layer (toast, dialog or drawer); other keys
/// keep their normal routing.
fn escape_key(s: &mut Ui, ev: &rune::KeyEvent, _tx: &mut Tx) -> bool {
    if ev.key != rune::Key::Escape {
        return false;
    }
    s.close_top_layer()
}

/// Kill every scrcpy child synchronously so closing the GUI leaves no orphans.
/// `shutdown_all` also blocks an in-flight `start_scrcpy` from inserting a new
/// process afterwards; `start_kill` alone never waited and could not do that.
fn on_quit(ui: &mut Ui, _tx: &mut Tx) {
    ui.save_window_placement();
    commands::shutdown_all();
}

/// Save where the window is before it closes (also the tray's close-to-tray path).
fn on_close(ui: &mut Ui, _tx: &mut Tx) {
    ui.save_window_placement();
}

fn main() {
    // Headless tooling (`--scene`, `--snap`, `--tree`, `--script`, ...) must be
    // able to run while the GUI is open. Only a real launch claims the single
    // instance and creates a tray icon.
    let headless = rune::is_headless();
    if !headless && !rune::single_instance("com.kb.scrcpy-gui") {
        return;
    }

    let spec = AppSpec::<Ui> {
        min_size: Some((1080.0, 760.0)),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(escape_key),
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        scenes: &[
            ("compare-dark", scene_dark),
            ("compare-light", scene_light),
            ("compare-camera", scene_camera),
            ("compare-desktop", scene_desktop),
            ("compare-en", scene_en),
            ("compare-ar", scene_ar),
            ("compare-empty", scene_empty),
            ("compare-running", scene_running),
            ("compare-blocked", scene_blocked),
            ("compare-multi", scene_multi),
            ("compare-adv-mirror", scene_adv_mirror),
            ("compare-adv-camera", scene_adv_camera),
            ("compare-adv-desktop", scene_adv_desktop),
            ("compare-about", scene_about),
            ("compare-default", scene_default),
            ("compare-shortcuts", scene_shortcuts),
            ("compare-drawer", scene_drawer),
            ("compare-narrow", scene_narrow),
        ],
        ..AppSpec::new("ScrcpyGUI", (1200.0, 890.0), Ui::default, ui::view)
    };

    // Hidden until `on_ready`, after the first frame is on the GPU, so the window
    // never flashes an empty surface. A saved physical place is applied by the
    // window host itself; `apply_window_placement` repeats it after a tray reopen.
    let prefs = Prefs::open("com.kb.scrcpy-gui");
    let saved_window: Option<SavedWindow> = prefs.get("window");
    let mut window_options = rune::WindowOptions {
        visible: false,
        ..Default::default()
    };
    // Headless snapshots always use AppSpec's 1200x890 viewport; a resized GUI
    // window must not shrink the deterministic scenes. A saved size below the
    // app's minimum is stale (e.g. from a previous test) and is ignored.
    if !headless {
        if let Some(saved) = saved_window {
            let scale = if saved.scale > 0.0 { saved.scale } else { 1.0 };
            window_options.position = Some((saved.x, saved.y));
            if saved.w as f32 / scale >= 1080.0 && saved.h as f32 / scale >= 760.0 {
                window_options.physical_size = Some((saved.w, saved.h));
            }
        }
    }

    let mut app = rune::App::new(spec)
        .titlebar(rune::Titlebar::new(44.0))
        .window_options(window_options)
        .maximized(saved_window.is_some_and(|w| w.maximized))
        .global_shortcut("ctrl+alt+shift+c", platform::shortcuts::recenter);

    #[cfg(target_os = "windows")]
    {
        app = app.global_shortcut("ctrl+alt+shift+w", platform::shortcuts::toggle_drag);
    }

    let handle = app.handle();
    // Windows stays in the tray when the window closes; other platforms quit as
    // before. Headless runs must not create a real tray icon.
    let tray = if headless {
        None
    } else {
        platform::tray::start(handle.clone())
    };
    if cfg!(target_os = "windows") && tray.is_some() {
        app = app.keep_running();
    }

    app = app
        .on_ready({
            let handle = handle.clone();
            move |window: &rune::WindowHandle| {
                platform::window::set(window);
                window.show();
                handle.update(|s: &mut Ui, _| s.apply_window_state());
            }
        })
        .on_quit(on_quit)
        .on_close(on_close);

    // Rune doesn't load the executable's icon resource by itself: without this
    // the title bar, taskbar and Alt+Tab show Windows' default window icon.
    // Use the same mirroring glyph as the tray (tray-icon.rgba) and README.
    rune::set_app_icon(include_bytes!("../icons/app-icon.png"))
        .expect("failed to set the application icon");

    app.run();
    drop(tray);
    if !headless {
        rune::release_instance();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_session_mode_restores_the_tab() {
        assert_eq!(session_tab("mirror"), SessionKind::Mirror);
        assert_eq!(session_tab("camera"), SessionKind::Camera);
        assert_eq!(session_tab("desktop"), SessionKind::Desktop);
        assert_eq!(session_tab(" Desktop "), SessionKind::Desktop);
        assert_eq!(session_tab("CAMERA"), SessionKind::Camera);
    }

    #[test]
    fn unknown_session_mode_falls_back_to_mirror() {
        assert_eq!(session_tab(""), SessionKind::Mirror);
        assert_eq!(session_tab("made-up"), SessionKind::Mirror);
    }
}
