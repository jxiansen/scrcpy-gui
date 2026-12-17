//! Declarative views. Every function here only renders and pushes
//! [`Command`]s; it never spawns, reads files or blocks.

mod chrome;
mod device;
mod diagnostics;
mod pairing;
mod palette;
mod settings;
mod toast;
mod widgets;

use std::time::Instant;

use cpui::{Scrollbar, Ui};

use crate::backend::Command;
use crate::state::{DeskState, DeviceKey, Route};

/// Draws the whole window for this frame.
pub fn render(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    now: Instant,
    backend: &'static str,
) {
    let theme = ui.theme();
    let mut picks: Vec<DeviceKey> = Vec::new();
    let width = ui.available_width();
    let show_sidebar = !state.devices.is_empty() && width >= 720.0;
    palette::shortcuts(ui, state, commands, now);

    ui.column().fill().bg(theme.background).children(|ui| {
        chrome::top_bar(ui, state);
        if show_sidebar {
            ui.row().w_fill().h_fill().children(|ui| {
                chrome::sidebar(ui, state, commands, now, &mut picks);
                ui.column().w(1).h_fill().bg(theme.border);
                ui.column().w_fill().h_fill().children(|ui| {
                    page(ui, state, commands, now, backend);
                });
            });
        } else {
            page(ui, state, commands, now, backend);
        }
    });

    pairing::dialog(ui, state, commands);
    chrome::quit_confirm(ui, state);
    palette::render(ui, state, commands, now, backend);
    toast::render(ui, state, commands);

    for key in picks {
        crate::state::apply(state, crate::state::AppEvent::Select(key));
    }
}

fn scroll_page<'a>(ui: &mut Ui<'a>, f: impl FnOnce(&mut Ui<'a>)) {
    ui.scroll()
        .fill()
        .scrollbar(Scrollbar::Auto)
        .children(|ui| {
            ui.column()
                .w_fill()
                .items_center()
                .px(20)
                .py(18)
                .children(|ui| f(ui));
        });
}

fn page(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    now: Instant,
    backend: &'static str,
) {
    match state.route {
        Route::Device => device::page(ui, state, commands, now),
        Route::Advanced => {
            scroll_page(ui, |ui| device::advanced_page(ui, state, commands, now));
        }
        Route::Settings => scroll_page(ui, |ui| settings::page(ui, state, commands)),
        Route::Themes => scroll_page(ui, |ui| settings::themes_page(ui, state)),
        Route::Diagnostics => {
            scroll_page(ui, |ui| {
                diagnostics::page(ui, state, commands, now, backend)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use cpui::{App, Context, Key, Offscreen, Shortcut, Ui};

    use super::*;
    use crate::state::{DeskState, Notice, Route};

    /// Wraps `view::render` so the pure view can run inside CPUI's offscreen
    /// context, without a window (scheme §5.2).
    struct Harness {
        state: DeskState,
        commands: Vec<Command>,
        now: Instant,
    }

    impl App for Harness {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            render(
                ui,
                &mut self.state,
                &mut self.commands,
                self.now,
                "Demo backend",
            );
        }
    }

    fn draw(route: Route, dark: bool) -> bool {
        let now = Instant::now();
        let mut harness = Harness {
            state: DeskState::demo(now),
            commands: Vec::new(),
            now,
        };
        harness.state.route = route;
        let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
        let mut ctx = Context::new(harness.state.settings.theme.theme(dark));
        ctx.frame(&mut target, &mut harness).drawn
    }

    /// Every route lays out and draws in both themes.
    #[test]
    fn every_route_draws_offscreen() {
        for route in [
            Route::Device,
            Route::Advanced,
            Route::Settings,
            Route::Themes,
            Route::Diagnostics,
        ] {
            assert!(draw(route, false), "{route:?} did not draw in light mode");
            assert!(draw(route, true), "{route:?} did not draw in dark mode");
        }
    }

    /// The pairing dialog is opened from the rail and drawn over the shell as
    /// a modal, without a window.
    #[test]
    fn the_pairing_dialog_draws_offscreen() {
        struct Pairing {
            state: DeskState,
            commands: Vec<Command>,
            now: Instant,
        }
        impl App for Pairing {
            fn ui(&mut self, ui: &mut Ui<'_>) {
                pairing::open(ui, &mut self.state);
                render(
                    ui,
                    &mut self.state,
                    &mut self.commands,
                    self.now,
                    "Demo backend",
                );
            }
        }

        let now = Instant::now();
        let mut state = DeskState::demo(now);
        state.pairing_candidates = vec![String::from("192.168.1.42:37123")];
        let mut harness = Pairing {
            state,
            commands: Vec::new(),
            now,
        };
        let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
        let mut ctx = Context::new(crate::theme::light());
        // The first frame starts the fade; the second one is fully shown.
        ctx.frame(&mut target, &mut harness);
        ctx.frame(&mut target, &mut harness);
        let tree = ctx.accessibility();
        assert!(
            tree.nodes
                .iter()
                .any(|(_, node)| node.role() == cpui::accesskit::Role::Dialog),
            "the pairing dialog is not in the accessibility tree"
        );
        // The manual-connect section is part of the dialog: an already-paired
        // phone connects by its debug address, without a pairing code.
        let says = |text: &str| {
            tree.nodes
                .iter()
                .any(|(_, node)| node.label() == Some(text) || node.value() == Some(text))
        };
        assert!(says("手动连接"), "the dialog has no manual-connect section");
        assert!(says("调试地址"), "the manual-connect field is unlabelled");
    }

    /// The custom title bar buttons disappear when the user falls back to the
    /// system title bar; otherwise the top bar would show two sets of controls.
    #[test]
    fn native_title_bar_hides_the_custom_window_controls() {
        let labels_for = |native_title_bar: bool| -> Vec<String> {
            let now = Instant::now();
            let mut state = DeskState::demo(now);
            state.settings.native_title_bar = native_title_bar;
            let mut harness = Harness {
                state,
                commands: Vec::new(),
                now,
            };
            let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
            let mut ctx = Context::new(harness.state.settings.theme.theme(false));
            ctx.frame(&mut target, &mut harness);
            ctx.frame(&mut target, &mut harness);
            ctx.accessibility()
                .nodes
                .iter()
                .filter_map(|(_, node)| node.label().map(str::to_owned))
                .collect()
        };
        let custom = labels_for(false);
        let native = labels_for(true);
        let locale = crate::i18n::Locale::ZhCn;
        for msg in [
            crate::i18n::Msg::WindowMinimize,
            crate::i18n::Msg::WindowMaximize,
            crate::i18n::Msg::WindowClose,
        ] {
            let label = crate::i18n::t(locale, msg);
            assert!(
                custom.iter().any(|text| text == label),
                "the custom title bar lacks {label:?}"
            );
            assert!(
                !native.iter().any(|text| text == label),
                "the native title bar still draws {label:?}"
            );
        }
    }

    /// Every built-in theme is an accessible button in the Settings theme
    /// grid, not only a painted thumbnail.
    #[test]
    fn settings_offers_every_theme_as_a_button() {
        let now = Instant::now();
        let mut harness = Harness {
            state: DeskState::demo(now),
            commands: Vec::new(),
            now,
        };
        harness.state.route = Route::Themes;
        let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
        let mut ctx = Context::new(harness.state.settings.theme.theme(false));
        ctx.frame(&mut target, &mut harness);
        ctx.frame(&mut target, &mut harness);
        let tree = ctx.accessibility();
        let labels: Vec<&str> = tree
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == cpui::accesskit::Role::Button)
            .filter_map(|(_, node)| node.label())
            .collect();
        let locale = crate::i18n::Locale::ZhCn;
        for dark in [false, true] {
            for entry in crate::theme::themes().list(dark) {
                let name = entry.name(locale);
                assert!(
                    labels.contains(&name),
                    "the theme preview {name:?} is not a button"
                );
            }
        }
    }

    #[test]
    fn command_palette_opens_from_shortcut_and_closes_on_escape() {
        let now = Instant::now();
        let mut harness = Harness {
            state: DeskState::demo(now),
            commands: Vec::new(),
            now,
        };
        let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
        let mut ctx = Context::new(harness.state.settings.theme.theme(true));
        ctx.frame(&mut target, &mut harness);
        ctx.input.shortcuts.push(Shortcut::command('k'));
        ctx.frame(&mut target, &mut harness);
        assert!(
            harness.state.palette_open,
            "Ctrl+K did not open the palette"
        );
        ctx.frame(&mut target, &mut harness);
        assert!(
            ctx.accessibility()
                .nodes
                .iter()
                .any(|(_, node)| node.role() == cpui::accesskit::Role::Dialog),
            "the palette is not in the accessibility tree"
        );
        ctx.input.push_key(Key::Escape);
        ctx.frame(&mut target, &mut harness);
        ctx.frame(&mut target, &mut harness);
        assert!(
            !harness.state.palette_open,
            "Escape did not dismiss the palette"
        );
    }

    #[test]
    fn a_console_toast_opens_diagnostics() {
        let now = Instant::now();
        let mut state = DeskState::demo(now);
        let background = state
            .devices
            .iter()
            .find(|device| state.selected.as_ref() != Some(&device.key))
            .expect("the demo has a background device")
            .key
            .clone();
        state.notices.push(Notice::SessionFailed {
            key: background,
            message: String::from("adb failed"),
        });
        let mut harness = Harness {
            state,
            commands: Vec::new(),
            now,
        };
        let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
        let mut ctx = Context::new(harness.state.settings.theme.theme(false));
        ctx.frame(&mut target, &mut harness);
        ctx.frame(&mut target, &mut harness);

        let label = crate::i18n::t(harness.state.settings.locale, crate::i18n::Msg::Console);
        let bounds = ctx
            .accessibility()
            .nodes
            .iter()
            .find_map(|(_, node)| {
                (node.role() == cpui::accesskit::Role::Button && node.label() == Some(label))
                    .then(|| node.bounds())
                    .flatten()
            })
            .unwrap_or_else(|| panic!("the toast has no {label:?} action"));
        let point = (
            ((bounds.x0 + bounds.x1) / 2.0) as f32,
            ((bounds.y0 + bounds.y1) / 2.0) as f32,
        );

        ctx.input.pointer = Some(point);
        ctx.input.pressed = true;
        ctx.input.down = true;
        ctx.frame(&mut target, &mut harness);
        ctx.input.pressed = false;
        ctx.input.released = true;
        ctx.input.down = false;
        ctx.frame(&mut target, &mut harness);
        ctx.input.released = false;
        ctx.frame(&mut target, &mut harness);

        assert_eq!(harness.state.route, Route::Diagnostics);
    }

    #[test]
    fn settings_and_refresh_shortcuts_reach_the_state_and_commands() {
        let now = Instant::now();
        let mut harness = Harness {
            state: DeskState::demo(now),
            commands: Vec::new(),
            now,
        };
        let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
        let mut ctx = Context::new(harness.state.settings.theme.theme(true));
        ctx.frame(&mut target, &mut harness);
        ctx.input.shortcuts.push(Shortcut::command(','));
        ctx.frame(&mut target, &mut harness);
        assert_eq!(harness.state.route, Route::Settings);
        ctx.input.shortcuts.push(Shortcut::new(Key::F5));
        ctx.frame(&mut target, &mut harness);
        assert!(
            harness
                .commands
                .iter()
                .any(|command| matches!(command, Command::Refresh)),
            "F5 did not request a device refresh"
        );
    }
}
