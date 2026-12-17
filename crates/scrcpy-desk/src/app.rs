//! Application entry: the CPUI `App` implementation and window lifecycle.
//!
//! Scheme §4.3/§4.4: `run_in_background` starts without a window, the first
//! `update` creates the tray/hotkey handles and opens the main window. Closing
//! the window quits, or leaves the process in the tray when the persisted
//! `close_behavior` says so. `update` is also where settings are sampled and
//! written back, debounced by 400 ms (scheme §4.5).

use std::path::PathBuf;
use std::time::Instant;

use cpui::{App, AppControl, Appearance, Options, Ui, Waker, Window};

use crate::backend::{Backend, Command};
use crate::i18n::{Msg, t};
use crate::persist::{self, Config, Debounce, Loaded, WindowConfig};
use crate::platform::{self, Platform, SingleInstance};
use crate::state::{
    AppEvent, CloseBehavior, DeskState, DeviceKey, LogLevel, LogLine, Notice, TrayAction,
    WirelessEndpoint, apply, push_notice,
};
use crate::theme;
use crate::view;
use crate::win32;

/// Main window size, logical pixels (scheme §3.2).
pub const MAIN_WIDTH: u32 = 1200;
/// Main window height, logical pixels.
pub const MAIN_HEIGHT: u32 = 810;
/// Minimum width so the sidebar and main page still fit.
pub const MAIN_MIN_WIDTH: u32 = 960;
/// Minimum height so the main page fits vertically.
pub const MAIN_MIN_HEIGHT: u32 = 640;

/// Options for the event loop. The window itself opens from `update` so the
/// app can decide its lifecycle (tray mode, single instance).
pub fn root_options(appearance: Appearance, theme: &theme::ThemeChoice) -> Options {
    let (light, dark) = theme.pair();
    Options::new("Scrcpy Desk")
        .appearance(appearance)
        .themes(light, dark)
}

/// Brand glyph (256×256 PNG, same artwork as the .ico/tray icon) used as
/// the window/taskbar icon so the running app never falls back to a
/// generic window icon.
static APP_ICON_PNG: &[u8] = include_bytes!("../icons/app-icon.png");

/// Options for the main window, opened on the first `update` or by the tray.
pub fn window_options(
    appearance: Appearance,
    theme: &theme::ThemeChoice,
    window: Option<&WindowConfig>,
    native_title_bar: bool,
) -> Options {
    let (width, height) = window
        .and_then(WindowConfig::size)
        .unwrap_or((MAIN_WIDTH as f32, MAIN_HEIGHT as f32));
    let (light, dark) = theme.pair();
    let mut options = Options::new("Scrcpy Desk")
        .size(width, height)
        .min_size(MAIN_MIN_WIDTH, MAIN_MIN_HEIGHT)
        .appearance(appearance)
        // The top bar draws the window's own controls, as Winc does: the
        // system title bar is the black strip above the themed header.
        .decorations(native_title_bar)
        .themes(light, dark);
    if let Ok(icon) = cpui::Bitmap::from_png(APP_ICON_PNG) {
        options = options.icon(icon);
    }
    options
}

/// The persisted file plus the debounce state (scheme §4.5).
struct SaveState {
    path: Option<PathBuf>,
    saved: Config,
    pending: Option<Config>,
    debounce: Debounce,
}

impl SaveState {
    fn new(path: Option<PathBuf>, saved: Config) -> SaveState {
        SaveState {
            path,
            saved,
            pending: None,
            debounce: Debounce::default(),
        }
    }

    /// Notes a changed snapshot and writes it once the user has been idle for
    /// 400 ms. Save failures are reported once and retried on the next edit.
    fn observe(&mut self, current: Config, now: Instant, report: &mut dyn FnMut(String)) {
        if current == self.saved {
            self.pending = None;
            self.debounce.clear();
            return;
        }
        if self.pending.as_ref() != Some(&current) {
            self.pending = Some(current);
            self.debounce.note(now);
        }
        if self.debounce.due(now) {
            let Some(config) = self.pending.take() else {
                self.debounce.clear();
                return;
            };
            match &self.path {
                Some(path) => match config.save_to(path) {
                    Ok(()) => self.saved = config,
                    Err(error) => {
                        report(format!("settings could not be saved: {error}"));
                        // Treat this snapshot as seen so a broken disk does not
                        // produce one log line per frame; the next edit retries.
                        self.saved = config;
                    }
                },
                None => self.saved = config,
            }
            self.debounce.clear();
        }
    }

    /// Writes the newest snapshot synchronously (window close, tray quit).
    fn flush(&mut self, current: Config, mut report: impl FnMut(String)) {
        self.pending = None;
        self.debounce.clear();
        if current == self.saved {
            return;
        }
        match &self.path {
            Some(path) => match current.save_to(path) {
                Ok(()) => self.saved = current,
                Err(error) => report(format!("settings could not be saved: {error}")),
            },
            None => self.saved = current,
        }
    }
}

pub struct DeskApp {
    state: DeskState,
    backend: Box<dyn Backend>,
    opened_once: bool,
    /// Kept so a real backend can hand it to its supervisor; the fake one
    /// ignores it.
    waker: Option<Waker>,
    platform: Platform,
    save: SaveState,
    /// Last geometry CPUI reported, in logical pixels.
    window: Option<WindowConfig>,
    /// Geometry to apply on the next `ui` frame (loaded from disk or the last
    /// sample before the window closed).
    restore_from: Option<WindowConfig>,
    /// Apply the saved position/size on the next `ui` frame (one-frame
    /// correction, scheme §4.5).
    restore_geometry: bool,
    appearance_applied: bool,
    /// The `cpui::i18n` language last applied to the framework (its own
    /// dialog/menu strings), kept in step with the persisted locale.
    framework_locale: Option<String>,
    /// Set when an integration asked for the window back in this update; the
    /// no-window quit check must not undo `open_window` before it is applied.
    reopening: bool,
    quitting: bool,
    /// The wireless endpoints last handed to the supervisor. `None` until the
    /// first update, so even an empty list is pushed once (scheme §3.4).
    pushed_wireless: Option<Vec<WirelessEndpoint>>,
}

impl DeskApp {
    /// The demo fixture with any backend (the fake one keeps it populated).
    pub fn new(backend: Box<dyn Backend>) -> DeskApp {
        DeskApp::with_state(DeskState::demo(Instant::now()), backend)
    }

    /// A specific starting state without persistence or tray/hotkey. Used by
    /// the demo backend and by the supervisor-failure fallback.
    pub fn with_state(state: DeskState, backend: Box<dyn Backend>) -> DeskApp {
        let saved = Config::from_state(&state, None);
        DeskApp {
            state,
            backend,
            opened_once: false,
            waker: None,
            platform: Platform::disabled(),
            save: SaveState::new(None, saved),
            window: None,
            restore_from: None,
            restore_geometry: false,
            appearance_applied: false,
            framework_locale: None,
            reopening: false,
            quitting: false,
            pushed_wireless: None,
        }
    }

    /// The real path: persisted settings, tray, global shortcut and the
    /// single-instance listener.
    pub fn with_persist(
        state: DeskState,
        backend: Box<dyn Backend>,
        loaded: Loaded,
        instance: SingleInstance,
    ) -> DeskApp {
        DeskApp::persisted(state, backend, loaded, Platform::new(instance, true))
    }

    /// Persisted settings without the Windows integrations: the demo backend
    /// keeps using its fixture, but settings and window geometry still load and
    /// save (the task skips only the tray and single instance for the fake).
    pub fn with_config(state: DeskState, backend: Box<dyn Backend>, loaded: Loaded) -> DeskApp {
        DeskApp::persisted(state, backend, loaded, Platform::disabled())
    }

    fn persisted(
        state: DeskState,
        backend: Box<dyn Backend>,
        loaded: Loaded,
        platform: Platform,
    ) -> DeskApp {
        let window = loaded.config.window;
        DeskApp {
            state,
            backend,
            opened_once: false,
            waker: None,
            platform,
            save: SaveState::new(loaded.path, loaded.config),
            window,
            restore_from: window,
            restore_geometry: window.is_some(),
            appearance_applied: false,
            framework_locale: None,
            reopening: false,
            quitting: false,
            pushed_wireless: None,
        }
    }

    /// Stops every child process and flushes the config. Called from `Drop`;
    /// the real supervisor's shutdown guard runs again after
    /// `run_in_background` returns.
    pub fn shutdown(&mut self) {
        // Persist first: killing scrcpy trees may spend the whole budget.
        self.flush_config();
        self.backend.shutdown();
    }

    fn current_config(&self) -> Config {
        Config::from_state(&self.state, self.window)
    }

    fn log(&mut self, level: LogLevel, source: &'static str, text: impl Into<String>) {
        apply(
            &mut self.state,
            AppEvent::Log(LogLine::new(win32::local_hms(), level, source, text.into())),
        );
    }

    /// Drains backend events. Platform events are handled in `update`, where
    /// `AppControl` is available; `ui` never consumes them.
    fn drain(&mut self) {
        for event in self.backend.drain() {
            apply(&mut self.state, event);
        }
    }

    fn dispatch(&mut self, command: Command) {
        for event in self.backend.execute(command) {
            apply(&mut self.state, event);
        }
    }

    /// Hands the saved wireless endpoints to the supervisor whenever they
    /// change — on the first update, after a pairing, after a "forget" and
    /// after the per-endpoint auto-reconnect switch (scheme §3.4).
    ///
    /// The vector compares whole entries, so an `auto_reconnect` flip alone is
    /// enough to push the new list; the same snapshot is what `persist.rs`
    /// writes, which keeps the toggle in one place.
    ///
    /// This is the smallest extension of the existing `Backend` shape: the
    /// supervisor's reconnect loop is fed by a snapshot command instead of a
    /// new trait method, so swapping backends stays one line in `main.rs`.
    fn sync_wireless(&mut self) {
        if self.pushed_wireless.as_ref() == Some(&self.state.wireless) {
            return;
        }
        let endpoints = self.state.wireless.clone();
        self.pushed_wireless = Some(endpoints.clone());
        self.dispatch(Command::SetWirelessEndpoints { endpoints });
    }

    fn apply_events(&mut self, events: Vec<AppEvent>) {
        for event in events {
            apply(&mut self.state, event);
        }
    }

    fn schedule_save(&mut self, now: Instant) {
        let current = self.current_config();
        let mut message = None;
        self.save
            .observe(current, now, &mut |text| message = Some(text));
        if let Some(text) = message {
            self.log(LogLevel::Warn, "config", text.clone());
            // A failed save is invisible otherwise while Diagnostics is not open.
            let locale = self.state.settings.locale;
            push_notice(
                &mut self.state,
                Notice::Message {
                    title: t(locale, Msg::ToastSaveFailed).to_string(),
                    description: text,
                    danger: true,
                },
            );
        }
    }

    fn flush_config(&mut self) {
        let current = self.current_config();
        let mut message = None;
        let mut report = |text: String| message = Some(text);
        self.save.flush(current, &mut report);
        if let Some(text) = message {
            // The window may already be closing; standard error always works.
            eprintln!("scrcpy-desk: {text}");
        }
    }

    /// Samples CPUI's window geometry every frame; cheap and always current
    /// when `close_requested` asks for the final flush.
    fn sample_window(&mut self, ui: &Ui<'_>) {
        let (width, height) = ui.window_size();
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let maximized = ui.window_maximized();
        let position = ui
            .window_position()
            .or_else(|| self.window.map(|window| (window.x, window.y)));
        let Some((x, y)) = position else {
            // Wayland does not report a position; keep size updates off.
            return;
        };
        // While maximized, CPUI reports the maximized (work-area) size. Keep
        // the restore size and position so unmaximizing next launch returns to
        // the window the user actually had.
        let geometry = persist::sample_geometry(self.window, x, y, width, height, maximized);
        if self.window != Some(geometry) {
            self.window = Some(geometry);
        }
    }

    /// Restores saved geometry once, after checking that the work area still
    /// exists (a monitor may have been unplugged, scheme §4.5).
    fn restore_window(&mut self, ui: &mut Ui<'_>) {
        self.restore_geometry = false;
        let saved = self.restore_from.take();
        let monitors: Vec<(f32, f32, f32, f32)> = ui
            .monitors()
            .iter()
            .map(|monitor| {
                let area = monitor.work_area;
                (area.x, area.y, area.w, area.h)
            })
            .collect();
        // The work area that should contain the window: the monitor holding
        // the saved position, else the largest one. Sizes clamp into it so a
        // geometry saved at a different scale/DPI cannot open off-screen.
        let pick_area = |position: Option<(f32, f32)>| -> Option<(f32, f32, f32, f32)> {
            let inside = |m: &(f32, f32, f32, f32)| {
                position
                    .is_some_and(|(x, y)| x >= m.0 && x < m.0 + m.2 && y >= m.1 && y < m.1 + m.3)
            };
            monitors
                .iter()
                .find(|m| inside(m))
                .or_else(|| {
                    monitors.iter().max_by(|a, b| {
                        (a.2 * a.3)
                            .partial_cmp(&(b.2 * b.3))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                })
                .copied()
        };
        let clamp_size = |width: f32, height: f32, area: (f32, f32, f32, f32)| {
            let clamp = |v: f32, min: f32, max: f32| v.clamp(min.min(max), max);
            (
                clamp(width, MAIN_MIN_WIDTH as f32, area.2),
                clamp(height, MAIN_MIN_HEIGHT as f32, area.3),
            )
        };
        let Some(window) = saved else {
            // First launch: still clamp the default size into the work area
            // (810 logical px tall overflows small/high-DPI screens).
            if let Some(area) = pick_area(None) {
                let (width, height) = ui.window_size();
                if width > 0.0 && height > 0.0 {
                    let (width, height) = clamp_size(width, height, area);
                    ui.set_window_size(width, height);
                }
            }
            return;
        };
        if !monitors.is_empty()
            && persist::visible_on_monitors(&window, &monitors)
            && let Some((x, y)) = window.position()
        {
            ui.set_window_position(x, y);
        }
        // Keep the restored geometry as the sampling baseline: while maximized
        // CPUI reports the work-area size, and the next samples must preserve
        // the position/size the user comes back to when unmaximizing.
        let mut applied = window;
        if let Some((width, height)) = window.size() {
            let (width, height) = pick_area(window.position())
                .map(|area| clamp_size(width, height, area))
                .unwrap_or((width, height));
            ui.set_window_size(width, height);
            applied.w = width;
            applied.h = height;
        }
        if window.maximized {
            ui.set_window_maximized(true);
        }
        if !monitors.is_empty() {
            let position_applied = persist::visible_on_monitors(&window, &monitors);
            if !position_applied && let Some(current) = self.window {
                applied.x = current.x;
                applied.y = current.y;
            }
        }
        self.window = Some(applied);
    }

    /// Keeps CPUI's own strings (dialog buttons, edit menu) in the language
    /// the user picked in Settings, instead of the process-preferred one.
    fn sync_framework_locale(&mut self, ui: &mut Ui<'_>) {
        let tag = self.state.settings.locale.tag();
        if self.framework_locale.as_deref() != Some(tag)
            && cpui::i18n::language().as_deref() != Some(tag)
        {
            ui.set_language(tag);
        }
        self.framework_locale = Some(tag.to_owned());
    }

    fn apply_appearance(&mut self, ui: &mut Ui<'_>) {
        if self.appearance_applied {
            return;
        }
        self.appearance_applied = true;
        ui.set_appearance(self.state.settings.appearance);
    }

    fn show_main(&mut self, app: &mut AppControl<'_>) {
        if app.windows().contains(&Window::MAIN) {
            app.show_window(Window::MAIN);
            app.focus_window(Window::MAIN);
            return;
        }
        self.restore_geometry = self.window.is_some();
        self.restore_from = self.window;
        self.reopening = true;
        app.open_window(
            Window::MAIN,
            window_options(
                self.state.settings.appearance,
                &self.state.settings.theme,
                self.window.as_ref(),
                self.state.settings.native_title_bar,
            ),
        );
    }

    fn stop_all(&mut self) {
        let now = Instant::now();
        let keys: Vec<_> = self
            .state
            .devices
            .iter()
            .filter(|device| device.can_stop())
            .map(|device| device.key.clone())
            .collect();
        if keys.is_empty() {
            self.log(LogLevel::Info, "tray", "Stop all: no sessions are running");
            let locale = self.state.settings.locale;
            push_notice(
                &mut self.state,
                Notice::Message {
                    title: t(locale, Msg::NoSessionsRunning).to_string(),
                    description: String::new(),
                    danger: false,
                },
            );
            return;
        }
        for key in keys {
            if let Some(command) = self.state.request_stop(&key, now) {
                self.dispatch(command);
            }
        }
    }

    /// The global accelerator target: the selected device. Kept as the
    /// hotkey entry point; it resolves the selection and then shares
    /// [`DeskApp::recenter_for`] with the live page's button.
    fn recenter(&mut self) {
        let locale = self.state.settings.locale;
        let Some(key) = self.state.selected.clone() else {
            self.log(
                LogLevel::Warn,
                "hotkey",
                "Recenter ignored: no device is selected",
            );
            push_notice(
                &mut self.state,
                Notice::Message {
                    title: t(locale, Msg::RecenterFailed).to_string(),
                    description: String::new(),
                    danger: true,
                },
            );
            return;
        };
        self.recenter_for(&key, "hotkey");
    }

    /// Brings the mirror window of `key` to the front. The device must be
    /// running; the supervisor's pid table (serial → pid+generation) backs
    /// `Backend::recenter`, and a decline means no visible mirror window was
    /// found for that pid. `source` is the log source ("hotkey" for the
    /// accelerator, "desk" for the button).
    fn recenter_for(&mut self, key: &DeviceKey, source: &'static str) {
        // A request that does nothing must still say so somewhere visible:
        // the log line stays for the record, the toast is for the person who
        // pressed the keys (or the button) while Diagnostics is not open.
        let locale = self.state.settings.locale;
        let decline = |state: &mut DeskState, description: String| {
            push_notice(
                state,
                Notice::Message {
                    title: t(locale, Msg::RecenterFailed).to_string(),
                    description,
                    danger: true,
                },
            );
        };
        if !self
            .state
            .device(key)
            .is_some_and(|device| device.is_running())
        {
            self.log(
                LogLevel::Warn,
                source,
                format!("Recenter ignored: {} has no running session", key.0),
            );
            decline(&mut self.state, key.0.clone());
            return;
        }
        if self.backend.recenter(key) {
            self.log(
                LogLevel::Info,
                source,
                format!("Recentered the mirror window of {}", key.0),
            );
            // The window moved on another screen: say so here too, the hotkey
            // is often pressed with this window in the background.
            push_notice(
                &mut self.state,
                Notice::Message {
                    title: t(locale, Msg::ToastRecentered).to_string(),
                    description: key.0.clone(),
                    danger: false,
                },
            );
        } else {
            self.log(
                LogLevel::Warn,
                source,
                format!(
                    "Recenter requested, but no visible mirror window was found for {}",
                    key.0
                ),
            );
            decline(&mut self.state, key.0.clone());
        }
    }

    fn handle_tray(&mut self, action: TrayAction, app: &mut AppControl<'_>) {
        match action {
            TrayAction::Show => {
                if app.windows().is_empty() {
                    self.log(LogLevel::Info, "tray", "Reopening the main window");
                }
                self.show_main(app);
            }
            TrayAction::Refresh => self.dispatch(Command::Refresh),
            TrayAction::StopAll => self.stop_all(),
            TrayAction::Quit => {
                self.quitting = true;
                self.flush_config();
                // Kill the scrcpy trees synchronously before the loop exits.
                self.backend.shutdown();
                app.quit();
            }
        }
    }

    fn handle_platform_event(&mut self, event: AppEvent, app: &mut AppControl<'_>) {
        match event {
            AppEvent::Tray(action) => self.handle_tray(action, app),
            AppEvent::HotkeyRecenter => self.recenter(),
            AppEvent::SecondInstance => {
                self.log(
                    LogLevel::Info,
                    "platform",
                    "another instance asked to show the window",
                );
                self.show_main(app);
            }
            other => apply(&mut self.state, other),
        }
    }
}

impl Drop for DeskApp {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl App for DeskApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let now = Instant::now();
        self.sample_window(ui);
        if self.restore_geometry {
            self.restore_window(ui);
        }
        self.apply_appearance(ui);
        self.sync_framework_locale(ui);

        // Events posted by a worker thread since the last frame.
        self.drain();

        let mut commands = Vec::new();
        let backend = self.backend.name();
        view::render(ui, &mut self.state, &mut commands, now, backend);

        // Widgets never touch processes: they only hand commands to the backend
        // after the tree is declared. The fake backend answers immediately; the
        // real one returns an empty vector and posts events later.
        //
        // `Recenter` is the one exception: it must answer synchronously (the
        // pid table plus the Win32 move live on this thread, and the log line
        // and toast need the outcome now), so it goes to `recenter_for` —
        // the same path as the global hotkey — instead of `Backend::execute`.
        for command in commands {
            match command {
                Command::Recenter { key } => self.recenter_for(&key, "desk"),
                other => self.dispatch(other),
            }
        }
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        let now = Instant::now();
        if self.waker.is_none() {
            let waker = app.waker();
            self.backend.set_waker(waker.clone());
            self.waker = Some(waker);
        }
        // Also drain here: `update` runs while the window is minimized or
        // closed, where `ui` does not run.
        self.drain();
        if self.state.running_count() == 0 {
            self.state.quit_confirm_open = false;
        }
        // Startup and every endpoint change (pairing, forget) reach the
        // supervisor before the next frame (scheme §3.4).
        self.sync_wireless();

        if let Some(waker) = self.waker.clone() {
            let locale = self.state.settings.locale;
            let hotkey = self.state.settings.hotkey_enabled;
            let stoppable = self
                .state
                .devices
                .iter()
                .filter(|device| device.can_stop())
                .count();
            let events = self.platform.init(&waker, locale, hotkey);
            self.apply_events(events);
            let events = self.platform.sync(&waker, locale, stoppable, hotkey);
            self.apply_events(events);
        }
        for event in self.platform.poll() {
            if self.quitting {
                break;
            }
            self.handle_platform_event(event, app);
        }

        // A tray that could not be created must not strand the process with no
        // window and no way back (scheme §4.4).
        let effective = platform::effective_close_behavior(
            self.state.settings.close_behavior,
            self.platform.tray_available(),
        );
        if effective != self.state.settings.close_behavior {
            self.state.settings.close_behavior = effective;
            self.log(
                LogLevel::Warn,
                "platform",
                "no tray is available; close behavior was reset to quit",
            );
        }

        if !self.opened_once {
            self.opened_once = true;
            app.open_window(
                Window::MAIN,
                window_options(
                    self.state.settings.appearance,
                    &self.state.settings.theme,
                    self.window.as_ref(),
                    self.state.settings.native_title_bar,
                ),
            );
            return;
        }

        if app.windows().is_empty()
            && !self.quitting
            && !self.reopening
            && (self.state.settings.close_behavior == CloseBehavior::Quit
                || !self.platform.tray_available())
        {
            self.flush_config();
            app.quit();
            return;
        }

        self.reopening = false;
        self.schedule_save(now);
    }

    fn close_requested(&mut self, _window: Window) -> bool {
        // Closing the window quits and stops every running mirror. With
        // sessions up, the close opens a confirmation dialog instead: a
        // double click on the title bar must not kill them.
        if self.state.settings.close_behavior == CloseBehavior::Quit
            && self.state.running_count() > 0
            && !self.state.quit_confirmed
        {
            self.state.quit_confirm_open = true;
            self.log(
                LogLevel::Warn,
                "desk",
                "window close deferred: sessions are still running",
            );
            return false;
        }
        // CPUI has no `Ui` here, so the geometry from the last painted frame
        // (sampled every frame) is the final one. Flush before the window
        // disappears so a quit never loses the latest settings.
        self.flush_config();
        true
    }
}

impl SaveState {
    /// Test seam: the set of fields currently scheduled for a write.
    #[cfg(test)]
    fn pending(&self) -> Option<&Config> {
        self.pending.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::i18n::{Locale, Msg, t};

    fn app() -> DeskApp {
        DeskApp::with_state(
            DeskState::demo(Instant::now()),
            Box::new(crate::backend::FakeBackend::new()),
        )
    }

    #[test]
    fn window_options_use_the_saved_size_and_clamp_to_the_minimum() {
        let saved = WindowConfig::new(10.0, 20.0, 1000.0, 700.0, false);
        let options = window_options(
            Appearance::Dark,
            &theme::ThemeChoice::default(),
            Some(&saved),
            false,
        );
        assert_eq!(options.size, (1000.0, 700.0));
        assert_eq!(options.min_size, Some((960.0, 640.0)));
        assert_eq!(options.appearance, Appearance::Dark);
        assert!(!options.decorations, "the app draws its own title bar");
        let native = window_options(
            Appearance::Dark,
            &theme::ThemeChoice::default(),
            Some(&saved),
            true,
        );
        assert!(
            native.decorations,
            "the system title bar is used when asked"
        );
    }

    #[test]
    fn the_save_state_debounces_and_writes_once() {
        let directory = std::env::temp_dir().join(format!(
            "scrcpy-desk-app-save-{}-{}",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        ));
        let path = directory.join("config.toml");
        let start = Instant::now();
        let config = Config::default();
        let mut save = SaveState::new(Some(path.clone()), config.clone());
        let mut errors = Vec::new();

        let mut changed = config.clone();
        changed.app.hotkey = false;
        save.observe(changed.clone(), start, &mut |error| errors.push(error));
        assert!(save.pending().is_some());
        assert!(!path.exists());

        save.observe(
            changed.clone(),
            start + Duration::from_millis(399),
            &mut |error| errors.push(error),
        );
        assert!(!path.exists());

        save.observe(changed, start + Duration::from_millis(400), &mut |error| {
            errors.push(error)
        });
        assert!(path.is_file());
        assert!(save.pending().is_none());
        assert!(errors.is_empty());
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn an_unchanged_snapshot_never_marks_the_debounce() {
        let mut save = SaveState::new(None, Config::default());
        let mut errors = Vec::new();
        save.observe(Config::default(), Instant::now(), &mut |error| {
            errors.push(error);
        });
        assert!(save.pending().is_none());
        assert!(errors.is_empty());
    }

    #[test]
    fn the_app_keeps_settings_after_a_state_snapshot() {
        let mut app = app();
        app.state.settings.close_behavior = CloseBehavior::Tray;
        app.state.settings.hotkey_enabled = false;
        app.state.settings.native_title_bar = true;
        let config = app.current_config();
        let mut state = DeskState::blank();
        config.apply(&mut state);
        assert_eq!(state.settings, app.state.settings);
        assert!(state.settings.native_title_bar);
    }

    /// Closing with sessions running asks first: the first close request is
    /// refused and raises the confirmation, and only a confirmed one quits.
    #[test]
    fn closing_with_sessions_asks_first() {
        let mut app = app();
        assert_eq!(app.state.running_count(), 1);

        assert!(!app.close_requested(Window::MAIN));
        assert!(app.state.quit_confirm_open);
        assert!(!app.state.quit_confirmed);

        app.state.quit_confirmed = true;
        assert!(app.close_requested(Window::MAIN));
    }

    #[test]
    fn close_behavior_labels_are_translated() {
        assert!(!t(Locale::En, Msg::TrayQuit).is_empty());
        assert_eq!(t(Locale::En, Msg::TrayQuit), "Quit");
        assert_eq!(t(Locale::ZhCn, Msg::TrayQuit), "退出");
    }

    /// The live page's button and the hotkey share `recenter_for`: with the
    /// demo backend (which declines — it has no window) a running device gets
    /// the honest decline toast plus a log line under the caller's source.
    #[test]
    fn recenter_for_declines_honestly_when_the_backend_moves_nothing() {
        let mut app = app();
        let key = DeviceKey("PIXEL8PRO".into());
        assert!(app.state.device(&key).unwrap().is_running());

        app.recenter_for(&key, "desk");

        assert!(app.state.logs.iter().any(|line| {
            line.source == "desk"
                && line.level == LogLevel::Warn
                && line.text.contains("no visible mirror window")
        }));
        let failed = t(app.state.settings.locale, Msg::RecenterFailed);
        assert!(matches!(
            app.state.notices.last(),
            Some(Notice::Message { title, danger: true, .. }) if title == failed
        ));
    }

    #[test]
    fn recenter_for_a_device_without_a_session_declines_without_touching_the_backend() {
        let mut app = app();
        let key = DeviceKey("PX7DEMO01".into());
        assert!(!app.state.device(&key).unwrap().is_running());

        app.recenter_for(&key, "desk");

        assert!(
            app.state.logs.iter().any(|line| {
                line.source == "desk" && line.text.contains("has no running session")
            })
        );
        let failed = t(app.state.settings.locale, Msg::RecenterFailed);
        assert!(matches!(
            app.state.notices.last(),
            Some(Notice::Message { title, danger: true, .. }) if title == failed
        ));
    }

    /// The hotkey keeps its old log source and its no-selection decline.
    #[test]
    fn the_hotkey_still_logs_as_hotkey_and_declines_without_a_selection() {
        let mut app = app();
        app.recenter();
        assert!(app.state.logs.iter().any(|line| {
            line.source == "hotkey" && line.text.contains("no visible mirror window")
        }));

        let mut unselected = DeskApp::with_state(
            DeskState::blank(),
            Box::new(crate::backend::FakeBackend::new()),
        );
        unselected.recenter();
        assert!(unselected.state.logs.iter().any(|line| {
            line.source == "hotkey" && line.text.contains("no device is selected")
        }));
        let failed = t(unselected.state.settings.locale, Msg::RecenterFailed);
        assert!(matches!(
            unselected.state.notices.last(),
            Some(Notice::Message { title, danger: true, .. }) if title == failed
        ));
    }
}
