//! One-shot feedback: the reducer queues [`Notice`]s, this module turns them
//! into CPUI toasts and turns a toast's button back into a command.
//!
//! Nothing here needs a clock: a toast is declared once and CPUI owns its
//! lifetime (scheme §3.4).

use cpui::{Edges, ToastPosition, Ui};

use crate::backend::Command;
use crate::i18n::{Msg, t};
use crate::state::{DeskState, Notice};
use crate::view::pairing;

cpui::actions! {
    /// What a toast's button can ask the window to do.
    pub enum ToastAction {
        /// Reveal the folder of the last screenshot.
        OpenScreenshotFolder = "open-screenshot-folder",
        /// Open the app's log folder.
        OpenLogFolder = "open-log-folder",
        /// Expand the console.
        ShowConsole = "show-console",
        /// Bring back the wireless endpoint the last toast forgot.
        UndoForgetWireless = "undo-forget-wireless",
    }
}

/// Shows the queued notices and answers the toast buttons. Call once per
/// frame, after the shell: a toast is a window-level overlay.
pub fn render(ui: &mut Ui<'_>, state: &mut DeskState, commands: &mut Vec<Command>) {
    let locale = state.settings.locale;
    // Keep toasts above the console and the status bar they would cover.
    let console = match state.console_open {
        true => state.console_height,
        false => 36.0,
    };
    ui.set_toast_position(ToastPosition::BottomRight);
    ui.set_toast_insets(Edges {
        bottom: console + 26.0,
        ..Edges::default()
    });

    for notice in std::mem::take(&mut state.notices) {
        match notice {
            Notice::ScreenshotSaved { path } => {
                ui.toast(t(locale, Msg::ToastScreenshotSaved))
                    .description(path)
                    .success()
                    .action(
                        t(locale, Msg::OpenFolder),
                        ToastAction::OpenScreenshotFolder,
                    );
            }
            Notice::ScreenshotFailed { message } => {
                ui.toast(t(locale, Msg::ToastScreenshotFailed))
                    .description(message)
                    .danger()
                    .action(t(locale, Msg::OpenLogDirectory), ToastAction::OpenLogFolder);
            }
            Notice::SessionFailed { key, message } => {
                // The device page already shows the selected device's failure
                // in place; the toast covers the ones in the background.
                if state.selected.as_ref() == Some(&key) {
                    continue;
                }
                ui.toast(t(locale, Msg::StatusFailed))
                    .description(format!("{} · {message}", key.0))
                    .danger()
                    .action(t(locale, Msg::Console), ToastAction::ShowConsole);
            }
            Notice::Message {
                title,
                description,
                danger,
            } => {
                let mut toast = ui.toast(title);
                if danger {
                    toast = toast.danger();
                }
                if !description.is_empty() {
                    toast = toast.description(description);
                }
                drop(toast);
            }
            Notice::WirelessForgotten { endpoint } => {
                ui.toast(t(locale, Msg::WirelessForgotten))
                    .description(endpoint)
                    .action(t(locale, Msg::Undo), ToastAction::UndoForgetWireless);
            }
            Notice::PairingFinished { endpoint, status } => {
                // Only queued when the dialog was already closed; an open
                // dialog shows the same line in place.
                let mut toast = ui.toast(pairing::status_text(locale, status));
                toast = match status.is_success() {
                    true => toast.success(),
                    false => toast.danger(),
                };
                toast = toast.description(endpoint);
                if !status.is_success() {
                    toast = toast.action(t(locale, Msg::Console), ToastAction::ShowConsole);
                }
                drop(toast);
            }
        }
    }

    if ui.action(ToastAction::OpenScreenshotFolder)
        && let Some(path) = state.last_screenshot.clone()
    {
        commands.push(Command::OpenFolder { path });
    }
    if ui.action(ToastAction::OpenLogFolder) {
        commands.push(Command::OpenLogDirectory);
    }
    if ui.action(ToastAction::ShowConsole) {
        state.console_open = true;
    }
    if ui.action(ToastAction::UndoForgetWireless) {
        // The restored endpoint rides the next synced snapshot back to
        // the supervisor, auto-reconnect switch included.
        state.restore_forgotten_wireless();
    }
}
