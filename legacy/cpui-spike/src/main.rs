//! Spike: prove tray-icon + global-hotkey plug into CPUI's
//! `run_in_background` + `App::update` pattern (the pieces CPUI's roadmap
//! has not shipped yet but this migration needs on day one).

use std::sync::mpsc::{channel, Receiver, Sender};

use cpui::{App, AppControl, Options, Ui, Window};
use global_hotkey::{
    hotkey::{Code, HotKey, Modifiers},
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

enum Msg {
    Hotkey,
    TrayLeftClick,
}

#[derive(Default)]
struct Spike {
    inbox: Option<Receiver<Msg>>,
    hits: u32,
    hotkey_label: &'static str,
    _tray: Option<TrayIcon>,
}

fn make_icon() -> Icon {
    // 16x16 solid violet square, no image crate needed.
    let mut rgba = Vec::with_capacity(16 * 16 * 4);
    for _ in 0..16 * 16 {
        rgba.extend_from_slice(&[139, 92, 246, 255]);
    }
    Icon::from_rgba(rgba, 16, 16).expect("valid rgba icon")
}

impl App for Spike {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().p(24).gap(12).children(|ui| {
            ui.heading("CPUI spike");
            ui.text(format_args!("hotkey hits: {}", self.hits));
            ui.text(format_args!("hotkey: {}", self.hotkey_label));
            ui.text(
                "Tray icon is in the notification area; \
                     press the hotkey or click the icon.",
            );
            if ui.button("bump").primary().clicked() {
                self.hits += 1;
            }
        });
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        let inbox = self.inbox.get_or_insert_with(|| {
            let (tx, rx): (Sender<Msg>, Receiver<Msg>) = channel();
            let waker = app.waker();

            // Tray: click events -> inbox.
            let tx_tray = tx.clone();
            let waker_tray = waker.clone();
            std::thread::spawn(move || {
                let receiver = TrayIconEvent::receiver();
                while let Ok(event) = receiver.recv() {
                    // 0.21 delivers every kind of tray event through one enum.
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let _ = tx_tray.send(Msg::TrayLeftClick);
                        waker_tray.wake();
                    }
                }
            });

            // Global hotkey: manager must be created here (main thread at
            // startup on some platforms; Windows is lenient).
            let manager = GlobalHotKeyManager::new().expect("hotkey manager");
            // 0.6 has no builder: HotKey::new(mods, key) is the whole API.
            // Ctrl+Alt+Shift+C may be owned by another app on the desktop, and
            // RegisterHotKey is system-wide exclusive, so degrade instead of
            // dying: keep one working accelerator and show which one it is.
            let primary = HotKey::new(
                Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT),
                Code::KeyC,
            );
            self.hotkey_label = match manager.register(primary) {
                Ok(()) => "Ctrl+Alt+Shift+C",
                Err(err) => {
                    eprintln!("primary hotkey unavailable ({err}), falling back");
                    let fallback = HotKey::new(
                        Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT),
                        Code::KeyK,
                    );
                    manager
                        .register(fallback)
                        .expect("register fallback Ctrl+Alt+Shift+K");
                    "Ctrl+Alt+Shift+K (fallback)"
                }
            };
            eprintln!("registered global hotkey: {}", self.hotkey_label);
            // Keep the manager alive for the process lifetime.
            std::mem::forget(manager);
            let hotkey_rx = GlobalHotKeyEvent::receiver();
            std::thread::spawn(move || {
                while let Ok(event) = hotkey_rx.recv() {
                    if event.state == HotKeyState::Pressed {
                        let _ = tx.send(Msg::Hotkey);
                        waker.wake();
                    }
                }
            });

            // Tray icon itself.
            self._tray = Some(
                TrayIconBuilder::new()
                    .with_tooltip("CPUI spike")
                    .with_icon(make_icon())
                    .build()
                    .expect("tray icon"),
            );

            // Open the main window now that everything is wired.
            app.open_window(
                Window::named("main"),
                Options::new("CPUI Spike").size(360, 220),
            );
            rx
        });

        for msg in inbox.try_iter() {
            match msg {
                Msg::Hotkey => {
                    self.hits += 1;
                    eprintln!("event: global hotkey -> update (#{})", self.hits);
                }
                Msg::TrayLeftClick => {
                    eprintln!("event: tray left click -> update");
                    app.focus_window(Window::named("main"));
                }
            }
        }
    }
}

fn main() -> Result<(), cpui::Error> {
    cpui::run_in_background(Options::new("CPUI Spike"), Spike::default())
}
