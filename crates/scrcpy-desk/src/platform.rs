//! System integration: tray, global shortcut and single instance (scheme §4.4).
//!
//! CPUI runs its event loop on the main thread, so the tray icon and the
//! global-hotkey manager are created from `App::update` (the first one) and
//! kept alive by [`Platform`], which `DeskApp` owns. Worker threads only
//! *report* events: each handler posts an [`AppEvent`] into a channel and
//! calls the CPUI [`Waker`], so `update` runs even with no window open.
//!
//! Windows carries the full implementation (`tray-icon`, `global-hotkey`,
//! `interprocess` local socket). Other platforms keep the same API with a
//! logging stub: the app still builds and `close_behavior = "tray"` degrades
//! to quitting when no tray exists.

// The Windows-only helpers below have no caller in the portable stub; keep
// them (and their pure tests) without dead-code noise on Linux/macOS.
#![cfg_attr(not(windows), allow(dead_code))]

use std::sync::mpsc::{self, Receiver, Sender};

use cpui::Waker;

use crate::i18n::Locale;
#[cfg(windows)]
use crate::i18n::{Msg, t};
use crate::state::{AppEvent, CloseBehavior, LogLevel, LogLine, TrayAction};
use crate::win32;

/// Menu id of "Show Scrcpy Desk".
pub const TRAY_SHOW: &str = "show";
/// Menu id of "Refresh devices".
pub const TRAY_REFRESH: &str = "refresh";
/// Menu id of "Stop all sessions".
pub const TRAY_STOP_ALL: &str = "stop-all";
/// Menu id of "Quit".
pub const TRAY_QUIT: &str = "quit";

/// Maps a tray menu id to its action; `None` for unknown ids so a future menu
/// item cannot accidentally trigger a lifecycle action.
pub fn tray_action(id: &str) -> Option<TrayAction> {
    match id {
        TRAY_SHOW => Some(TrayAction::Show),
        TRAY_REFRESH => Some(TrayAction::Refresh),
        TRAY_STOP_ALL => Some(TrayAction::StopAll),
        TRAY_QUIT => Some(TrayAction::Quit),
        _ => None,
    }
}

/// Side of a square RGBA buffer, or `None` when the buffer is not exactly
/// `side × side × 4` bytes. Used to validate the embedded tray bitmap.
pub fn square_side(bytes: usize) -> Option<u32> {
    if bytes == 0 || !bytes.is_multiple_of(4) {
        return None;
    }
    let pixels = bytes / 4;
    let side = (pixels as f64).sqrt().floor() as u32;
    (side > 0 && side <= 512 && (side as usize) * (side as usize) == pixels).then_some(side)
}

/// A local-socket name scoped to the current user, e.g. `scrcpy-desk-alice`.
///
/// Only ASCII letters and digits survive; everything else becomes one dash.
/// A name that would be empty becomes `user`.
pub fn instance_name(username: &str) -> String {
    let mut name = String::from("scrcpy-desk-");
    let mut separator = false;
    for character in username.chars() {
        if character.is_ascii_alphanumeric() {
            if separator && !name.ends_with('-') {
                name.push('-');
            }
            separator = false;
            name.push(character.to_ascii_lowercase());
        } else {
            separator = true;
        }
    }
    if name == "scrcpy-desk-" {
        name.push_str("user");
    }
    // Named pipes cap the name at 256 UTF-16 units; stay well below it.
    name.truncate(120);
    name
}

/// `USERNAME` on Windows, `USER`/`LOGNAME` elsewhere, with a stable fallback.
pub fn current_username() -> String {
    ["USERNAME", "USER", "LOGNAME"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|value| !value.is_empty()))
        .unwrap_or_else(|| String::from("user"))
}

fn log(level: LogLevel, source: &'static str, text: impl Into<String>) -> AppEvent {
    AppEvent::Log(LogLine::new(win32::local_hms(), level, source, text.into()))
}

// ---------------------------------------------------------------------------
// Single instance
// ---------------------------------------------------------------------------

/// The bound local socket, kept by the first process for its whole lifetime.
#[cfg(windows)]
pub struct SingleInstance {
    listener: Option<interprocess::local_socket::Listener>,
}

#[cfg(not(windows))]
pub struct SingleInstance;

impl SingleInstance {
    /// No listener: used by the demo backend and by `--snap`.
    #[cfg(windows)]
    pub fn none() -> SingleInstance {
        SingleInstance { listener: None }
    }

    /// No listener: used by the demo backend and by `--snap`.
    #[cfg(not(windows))]
    pub fn none() -> SingleInstance {
        SingleInstance
    }
}

/// What binding the single-instance name told us.
pub enum InstanceClaim {
    /// We own the name (possibly without a listener on non-Windows).
    Primary(SingleInstance),
    /// Another process owns it and was asked to show itself; exit now.
    Secondary,
    /// The name could be neither bound nor reached; run without the guard
    /// rather than refusing to start.
    Unavailable(String),
}

/// Binds or reaches the per-user local socket (scheme §4.4).
///
/// The protocol is exactly one line: `show\n`. Anything else is ignored.
#[cfg(windows)]
pub fn claim_single_instance() -> InstanceClaim {
    use std::io::Write;

    use interprocess::local_socket::{GenericNamespaced, ListenerOptions, Stream, prelude::*};

    let name = instance_name(&current_username());
    let Ok(socket_name) = name.clone().to_ns_name::<GenericNamespaced>() else {
        return InstanceClaim::Unavailable(format!(
            "the single-instance name {name:?} is not supported on this system"
        ));
    };

    match ListenerOptions::new()
        .name(socket_name.clone())
        .create_sync()
    {
        Ok(listener) => InstanceClaim::Primary(SingleInstance {
            listener: Some(listener),
        }),
        Err(bind_error) => {
            // The usual reason is a running instance. Ask it to show the
            // window, then exit; if it is gone, keep running without the guard.
            match Stream::connect(socket_name).and_then(|mut stream| stream.write_all(b"show\n")) {
                Ok(()) => InstanceClaim::Secondary,
                Err(connect_error) => InstanceClaim::Unavailable(format!(
                    "could not bind {name} ({bind_error}) nor reach another instance ({connect_error})"
                )),
            }
        }
    }
}

/// Stub: single instance is Windows-only in this phase (scheme §4.4).
#[cfg(not(windows))]
pub fn claim_single_instance() -> InstanceClaim {
    InstanceClaim::Primary(SingleInstance::none())
}

// ---------------------------------------------------------------------------
// Tray state (Windows)
// ---------------------------------------------------------------------------

#[cfg(windows)]
struct TrayState {
    _icon: tray_icon::TrayIcon,
    show: tray_icon::menu::MenuItem,
    refresh: tray_icon::menu::MenuItem,
    stop_all: tray_icon::menu::MenuItem,
    quit: tray_icon::menu::MenuItem,
    locale: Locale,
}

#[cfg(windows)]
impl TrayState {
    fn apply_locale(&mut self, locale: Locale) {
        if self.locale == locale {
            return;
        }
        self.locale = locale;
        self.show.set_text(t(locale, Msg::TrayShow));
        self.refresh.set_text(t(locale, Msg::RefreshDevices));
        self.stop_all.set_text(t(locale, Msg::TrayStopAll));
        self.quit.set_text(t(locale, Msg::TrayQuit));
    }
}

/// The tray bitmap: the repository's 32×32 brand glyph, embedded at compile
/// time so an installed executable does not need the source tree (scheme §4.4).
#[cfg(windows)]
fn tray_icon_image() -> Result<tray_icon::Icon, String> {
    const BRAND: &[u8] = include_bytes!("../assets/tray-icon.rgba");
    if let Some(side) = square_side(BRAND.len())
        && let Ok(icon) = tray_icon::Icon::from_rgba(BRAND.to_vec(), side, side)
    {
        return Ok(icon);
    }
    // Fallback: a solid brand-violet 32×32 block, no image crate needed.
    let mut rgba = Vec::with_capacity(32 * 32 * 4);
    for _ in 0..32 * 32 {
        rgba.extend_from_slice(&[139, 92, 246, 255]);
    }
    tray_icon::Icon::from_rgba(rgba, 32, 32).map_err(|error| error.to_string())
}

#[cfg(windows)]
fn build_tray(
    locale: Locale,
    sender: Sender<AppEvent>,
    waker: &Waker,
) -> Result<TrayState, String> {
    use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let menu = Menu::new();
    let show = MenuItem::with_id(TRAY_SHOW, t(locale, Msg::TrayShow), true, None);
    let refresh = MenuItem::with_id(TRAY_REFRESH, t(locale, Msg::RefreshDevices), true, None);
    let stop_all = MenuItem::with_id(TRAY_STOP_ALL, t(locale, Msg::TrayStopAll), false, None);
    let quit = MenuItem::with_id(TRAY_QUIT, t(locale, Msg::TrayQuit), true, None);
    menu.append(&show).map_err(|error| error.to_string())?;
    menu.append(&refresh).map_err(|error| error.to_string())?;
    menu.append(&stop_all).map_err(|error| error.to_string())?;
    menu.append(&PredefinedMenuItem::separator())
        .map_err(|error| error.to_string())?;
    menu.append(&quit).map_err(|error| error.to_string())?;

    let icon = tray_icon_image()?;
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Scrcpy Desk")
        .with_icon(icon)
        // Left click shows the window; the context menu stays on right click.
        .with_menu_on_left_click(false)
        .build()
        .map_err(|error| error.to_string())?;

    // Handlers run on the tray's message thread; they only report.
    let menu_sender = sender.clone();
    let menu_waker = waker.clone();
    tray_icon::menu::MenuEvent::set_event_handler(Some(std::sync::Arc::new(
        move |event: tray_icon::menu::MenuEvent| {
            if let Some(action) = tray_action(event.id().as_ref()) {
                let _ = menu_sender.send(AppEvent::Tray(action));
                menu_waker.wake();
            }
        },
    )));
    let click_sender = sender;
    let click_waker = waker.clone();
    TrayIconEvent::set_event_handler(Some(move |event: tray_icon::TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = click_sender.send(AppEvent::Tray(TrayAction::Show));
            click_waker.wake();
        }
    }));

    Ok(TrayState {
        _icon: tray,
        show,
        refresh,
        stop_all,
        quit,
        locale,
    })
}

// ---------------------------------------------------------------------------
// Platform
// ---------------------------------------------------------------------------

/// Owns the integration handles for the lifetime of the app.
pub struct Platform {
    sender: Sender<AppEvent>,
    receiver: Receiver<AppEvent>,
    integrations: bool,
    initialized: bool,
    #[cfg(windows)]
    instance: Option<SingleInstance>,
    #[cfg(windows)]
    tray: Option<TrayState>,
    #[cfg(windows)]
    hotkey_manager: Option<global_hotkey::GlobalHotKeyManager>,
    #[cfg(windows)]
    hotkey: Option<global_hotkey::hotkey::HotKey>,
    #[cfg(windows)]
    hotkey_pump: bool,
    #[cfg(windows)]
    hotkey_wanted: Option<bool>,
}

impl Platform {
    /// `integrations = false` is the demo/`--snap` path: no tray, no hotkey,
    /// no single-instance listener, and no logs about any of them.
    pub fn new(instance: SingleInstance, integrations: bool) -> Platform {
        let (sender, receiver) = mpsc::channel();
        #[cfg(windows)]
        let platform = Platform {
            sender,
            receiver,
            integrations,
            initialized: false,
            instance: integrations.then_some(instance),
            tray: None,
            hotkey_manager: None,
            hotkey: None,
            hotkey_pump: false,
            hotkey_wanted: None,
        };
        #[cfg(not(windows))]
        let platform = {
            let _ = instance;
            Platform {
                sender,
                receiver,
                integrations,
                initialized: false,
            }
        };
        platform
    }

    /// A platform with no integration at all (the fake backend and tests).
    pub fn disabled() -> Platform {
        Platform::new(SingleInstance::none(), false)
    }

    /// Creates the tray and hotkey manager; must run on CPUI's main thread,
    /// which is where `App::update` runs (scheme §4.4). Idempotent.
    pub fn init(&mut self, waker: &Waker, locale: Locale, hotkey_enabled: bool) -> Vec<AppEvent> {
        if self.initialized {
            return Vec::new();
        }
        self.initialized = true;
        if !self.integrations {
            return Vec::new();
        }

        #[cfg(not(windows))]
        {
            let _ = (waker, locale, hotkey_enabled);
            return vec![log(
                LogLevel::Info,
                "platform",
                "tray, global shortcut and single instance are Windows-only in this phase",
            )];
        }

        #[cfg(windows)]
        {
            let mut events = Vec::new();
            if let Some(instance) = self.instance.take()
                && let Some(listener) = instance.listener
            {
                let sender = self.sender.clone();
                let listener_waker = waker.clone();
                let spawned = std::thread::Builder::new()
                    .name(String::from("scrcpy-desk-instance"))
                    .spawn(move || {
                        use interprocess::local_socket::traits::Listener as _;
                        use std::io::Read;

                        let mut buffer = String::with_capacity(64);
                        while let Ok(connection) = listener.accept() {
                            buffer.clear();
                            let mut reader = connection.take(64);
                            if reader.read_to_string(&mut buffer).is_ok() && buffer.trim() == "show"
                            {
                                let _ = sender.send(AppEvent::SecondInstance);
                                listener_waker.wake();
                            }
                        }
                    });
                if let Err(error) = spawned {
                    events.push(log(
                        LogLevel::Warn,
                        "platform",
                        format!("single-instance listener could not start: {error}"),
                    ));
                }
            }

            match build_tray(locale, self.sender.clone(), waker) {
                Ok(tray) => self.tray = Some(tray),
                Err(error) => {
                    events.push(log(
                        LogLevel::Warn,
                        "platform",
                        format!("tray unavailable ({error}); close behavior falls back to quit"),
                    ));
                }
            }

            events.extend(self.set_hotkey(hotkey_enabled, waker));
            events
        }
    }

    /// Brings the tray menu and the shortcut registration in line with state.
    /// Called every `update`; cheap when nothing changed.
    pub fn sync(
        &mut self,
        waker: &Waker,
        locale: Locale,
        running: usize,
        hotkey_enabled: bool,
    ) -> Vec<AppEvent> {
        #[cfg(not(windows))]
        {
            let _ = (waker, locale, running, hotkey_enabled);
            Vec::new()
        }
        #[cfg(windows)]
        {
            if let Some(tray) = &mut self.tray {
                tray.apply_locale(locale);
                let enabled = running > 0;
                if tray.stop_all.is_enabled() != enabled {
                    tray.stop_all.set_enabled(enabled);
                }
            }
            if self.hotkey_wanted != Some(hotkey_enabled) {
                return self.set_hotkey(hotkey_enabled, waker);
            }
            Vec::new()
        }
    }

    #[cfg(windows)]
    fn set_hotkey(&mut self, enabled: bool, waker: &Waker) -> Vec<AppEvent> {
        use global_hotkey::hotkey::{Code, HotKey, Modifiers};
        use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

        if self.hotkey_wanted == Some(enabled) {
            return Vec::new();
        }
        self.hotkey_wanted = Some(enabled);

        if !enabled {
            if let Some(hotkey) = self.hotkey.take()
                && let Some(manager) = &self.hotkey_manager
            {
                let _ = manager.unregister(hotkey);
                return vec![log(
                    LogLevel::Info,
                    "hotkey",
                    "global shortcut disabled in Settings",
                )];
            }
            return Vec::new();
        }

        if self.hotkey_manager.is_none() {
            match GlobalHotKeyManager::new() {
                Ok(manager) => self.hotkey_manager = Some(manager),
                Err(error) => {
                    return vec![log(
                        LogLevel::Error,
                        "hotkey",
                        format!("global shortcut manager unavailable: {error}"),
                    )];
                }
            }
        }

        if !self.hotkey_pump {
            let sender = self.sender.clone();
            let pump_waker = waker.clone();
            let spawned = std::thread::Builder::new()
                .name(String::from("scrcpy-desk-hotkey"))
                .spawn(move || {
                    let receiver = GlobalHotKeyEvent::receiver();
                    while let Ok(event) = receiver.recv() {
                        if event.state == HotKeyState::Pressed {
                            let _ = sender.send(AppEvent::HotkeyRecenter);
                            pump_waker.wake();
                        }
                    }
                });
            self.hotkey_pump = spawned.is_ok();
            if spawned.is_err() {
                return vec![log(
                    LogLevel::Error,
                    "hotkey",
                    "the global shortcut event thread could not start",
                )];
            }
        }

        let manager = match &self.hotkey_manager {
            Some(manager) => manager,
            None => return Vec::new(),
        };
        let primary = HotKey::new(
            Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT),
            Code::KeyC,
        );
        match manager.register(primary) {
            Ok(()) => {
                self.hotkey = Some(primary);
                vec![log(
                    LogLevel::Info,
                    "hotkey",
                    "registered Ctrl+Alt+Shift+C to recenter the mirror window",
                )]
            }
            Err(error) => {
                // The old ScrcpyGUI on this desktop owns Ctrl+Alt+Shift+C.
                // RegisterHotKey is system-wide exclusive, so degrade to K.
                let fallback = HotKey::new(
                    Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT),
                    Code::KeyK,
                );
                match manager.register(fallback) {
                    Ok(()) => {
                        self.hotkey = Some(fallback);
                        vec![log(
                            LogLevel::Warn,
                            "hotkey",
                            format!("Ctrl+Alt+Shift+C is taken ({error}); using Ctrl+Alt+Shift+K"),
                        )]
                    }
                    Err(fallback_error) => vec![log(
                        LogLevel::Error,
                        "hotkey",
                        format!(
                            "global shortcut unavailable: Ctrl+Alt+Shift+C failed ({error}) and Ctrl+Alt+Shift+K failed ({fallback_error})"
                        ),
                    )],
                }
            }
        }
    }

    /// Events posted by the tray, hotkey and instance threads.
    pub fn poll(&self) -> Vec<AppEvent> {
        self.receiver.try_iter().collect()
    }

    /// Whether a tray icon is actually installed. When false, the app must
    /// treat `close_behavior = Tray` as `quit` (scheme §4.4).
    pub fn tray_available(&self) -> bool {
        #[cfg(windows)]
        {
            self.tray.is_some()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
}

#[cfg(windows)]
impl Drop for Platform {
    fn drop(&mut self) {
        if let Some(hotkey) = self.hotkey.take()
            && let Some(manager) = &self.hotkey_manager
        {
            let _ = manager.unregister(hotkey);
        }
        self.hotkey_manager = None;
        self.tray = None;
        // The listener and event-pump threads are detached; the process is
        // exiting right after this drop.
    }
}

#[cfg(not(windows))]
impl Drop for Platform {
    fn drop(&mut self) {
        // The field is otherwise Windows-only state; touching it keeps the
        // struct layout honest without a second cfg on the field itself.
        let _ = &self.sender;
    }
}

/// Forces the persisted behavior to a value the platform can honor.
pub fn effective_close_behavior(requested: CloseBehavior, tray_available: bool) -> CloseBehavior {
    match (requested, tray_available) {
        (CloseBehavior::Tray, false) => CloseBehavior::Quit,
        (behavior, _) => behavior,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_ids_map_to_the_four_menu_actions() {
        assert_eq!(tray_action("show"), Some(TrayAction::Show));
        assert_eq!(tray_action("refresh"), Some(TrayAction::Refresh));
        assert_eq!(tray_action("stop-all"), Some(TrayAction::StopAll));
        assert_eq!(tray_action("quit"), Some(TrayAction::Quit));
        assert_eq!(tray_action("stop"), None);
        assert_eq!(tray_action(""), None);
    }

    #[test]
    fn instance_names_are_user_scoped_and_pipe_safe() {
        assert_eq!(instance_name("alice"), "scrcpy-desk-alice");
        assert_eq!(instance_name("Alice"), "scrcpy-desk-alice");
        assert_eq!(
            instance_name(r"CORP\Alice Smith"),
            "scrcpy-desk-corp-alice-smith"
        );
        assert_eq!(instance_name("---"), "scrcpy-desk-user");
        assert_eq!(instance_name(""), "scrcpy-desk-user");
        assert!(!instance_name("张三").contains('张'));
        assert!(instance_name("张三").starts_with("scrcpy-desk"));
    }

    #[test]
    fn the_embedded_tray_bitmap_is_32_square() {
        assert_eq!(square_side(32 * 32 * 4), Some(32));
        assert_eq!(square_side(4096), Some(32));
        assert_eq!(square_side(0), None);
        assert_eq!(square_side(4097), None);
        assert_eq!(square_side(4), Some(1));
    }

    #[test]
    fn a_missing_tray_degrades_tray_close_behavior_to_quit() {
        assert_eq!(
            effective_close_behavior(CloseBehavior::Tray, false),
            CloseBehavior::Quit
        );
        assert_eq!(
            effective_close_behavior(CloseBehavior::Tray, true),
            CloseBehavior::Tray
        );
        assert_eq!(
            effective_close_behavior(CloseBehavior::Quit, true),
            CloseBehavior::Quit
        );
    }
}
