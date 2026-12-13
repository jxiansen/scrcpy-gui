//! Declarative views. Every function here only renders and pushes
//! [`Command`]s; it never spawns, reads files or blocks.

mod chrome;
mod device;
mod diagnostics;
mod pairing;
mod settings;
mod toast;
mod widgets;

use std::time::Instant;

use cpui::{Scrollbar, Ui};

use crate::backend::Command;
use crate::state::{
    CONSOLE_MAX_HEIGHT, CONSOLE_MIN_HEIGHT, DeskState, DeviceKey, MAIN_MIN_HEIGHT, Route,
};

/// Draws the whole window for this frame.
pub fn render(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    now: Instant,
    backend: &'static str,
) {
    let theme = ui.theme();
    // Row clicks are collected and applied after the widget tree is built, so
    // no closure holds a mutable borrow while it iterates the device list.
    let mut picks: Vec<DeviceKey> = Vec::new();
    // The root has no parent, so this is the window's logical width; the rail
    // collapses below 1000 px so the three 140 px selects keep their room and
    // the right-aligned clock, buttons and badge stay inside the window
    // (scheme §3.2).
    let compact = ui.available_width() < widgets::RAIL_COMPACT_BELOW;

    ui.column().fill().bg(theme.background).children(|ui| {
        // One add entry for the whole window (scheme §3.2): the rail no
        // longer carries a second pairing button.
        chrome::top_bar(ui, state, compact);
        // The console is a pane under the main column with a draggable
        // divider: whichever side the user drags, the other keeps its
        // minimum, so neither the form nor the log is ever starved.
        if state.console_open {
            let mut height = state.console_height;
            ui.resizable(&mut height)
                .vertical()
                .size_second()
                .min(CONSOLE_MIN_HEIGHT)
                .max(CONSOLE_MAX_HEIGHT)
                .min_rest(MAIN_MIN_HEIGHT)
                .first(|ui| shell(ui, state, commands, now, &mut picks, compact, backend))
                .second(|ui| chrome::console(ui, state, commands));
            state.console_height = height;
        } else {
            shell(ui, state, commands, now, &mut picks, compact, backend);
            chrome::console_collapsed(ui, state, commands);
        }
        chrome::status_bar(ui, state, backend);
    });

    // The pairing dialog is a window-level modal; declare it after the shell
    // so it covers the whole window (scheme §3.4).
    pairing::dialog(ui, state, commands);
    // So is the window-close confirmation, which `DeskApp::close_requested`
    // can only ask for through the state.
    chrome::quit_confirm(ui, state);
    // Toasts are window-level too: the reducer's queued feedback, plus the
    // buttons a toast offers.
    toast::render(ui, state, commands);

    for key in picks {
        crate::state::apply(state, crate::state::AppEvent::Select(key));
    }
}

/// The rail and the routed main column: everything above the console.
fn shell(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    now: Instant,
    picks: &mut Vec<DeviceKey>,
    compact: bool,
    backend: &'static str,
) {
    let theme = ui.theme();
    ui.row().fill().children(|ui| {
        chrome::device_rail(ui, state, commands, now, picks, compact);
        ui.column().w(1).h_fill().bg(theme.border);
        // The scrollbar shows whenever the form is taller than the pane, so a
        // clipped card reads as "scroll", not as "cut off".
        ui.scroll()
            .fill()
            .scrollbar(Scrollbar::Auto)
            .children(|ui| {
                ui.column()
                    .w_fill()
                    .max_w(1080)
                    .px(if compact { 14 } else { 20 })
                    .py(20)
                    .gap(14)
                    .children(|ui| match state.route {
                        Route::Device => device::page(ui, state, commands, now),
                        Route::Settings => settings::page(ui, state, commands),
                        Route::Diagnostics => diagnostics::page(ui, state, commands, now, backend),
                    });
            });
    });
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use cpui::{App, Context, Offscreen, Ui};

    use super::*;
    use crate::state::{DeskState, Route};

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
        let mut ctx = Context::new(match dark {
            true => crate::theme::dark(),
            false => crate::theme::light(),
        });
        ctx.frame(&mut target, &mut harness).drawn
    }

    /// Every route lays out and draws in both themes.
    #[test]
    fn every_route_draws_offscreen() {
        for route in [Route::Device, Route::Settings, Route::Diagnostics] {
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
}
