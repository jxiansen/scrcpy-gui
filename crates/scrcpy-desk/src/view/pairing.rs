//! The wireless pairing dialog (scheme §3.4).
//!
//! The sidebar opens it; the form lives in [`crate::state::PairingDraft`] so
//! the reducer owns the state machine (submit -> busy -> `PairFinished` ->
//! result -> auto-connect). This module only renders and pushes the one
//! [`Command::Pair`], exactly like the rest of `view/`.
//!
//! Security: the pairing code is a [`crate::state::PairCode`]. It is typed into
//! a normal text field, handed to the command once and cleared when the attempt
//! finishes; it is never logged, never part of an event and never persisted.

use cpui::{IconName, Ui};
use scrcpy_desk_core::adb::{PairAction, PairStatus, validate_endpoint};

use crate::backend::Command;
use crate::i18n::{Locale, Msg, t};
use crate::state::{DeskState, PairNote, WirelessLink};
use crate::view::chrome::link_color;
use crate::view::widgets;

/// CPUI's dialog key. Opening is `ui.open_dialog(DIALOG)`; the dialog is
/// declared every frame and CPUI keeps it hidden until it is opened.
pub const DIALOG: &str = "pair-device";

/// Opens the dialog with a fresh form, prefilled from the mDNS candidates.
pub fn open(ui: &mut Ui<'_>, state: &mut DeskState) {
    state
        .pairing
        .prepare(&state.pairing_candidates, &state.connect_candidates);
    ui.open_dialog(DIALOG);
}

/// Declares the dialog for this frame. Does nothing while it is closed.
pub fn dialog(ui: &mut Ui<'_>, state: &mut DeskState, commands: &mut Vec<Command>) {
    let locale = state.settings.locale;
    let theme = ui.theme();
    let shown = ui
        .dialog(DIALOG)
        .title(t(locale, Msg::PairDialogTitle))
        .children(|ui| {
            state.pairing_dialog_open = true;
            widgets::note(ui, t(locale, Msg::PairHint));

            ui.field(t(locale, Msg::PairEndpoint)).children(|ui| {
                ui.text_input(&mut state.pairing.endpoint)
                    .mono()
                    .small()
                    .w_fill()
                    .placeholder(format!("示例：{}", "192.168.1.42:37123"))
                    .disabled(state.pairing.busy);
            });
            if !state.pairing_candidates.is_empty() {
                ui.row().w_fill().items_center().gap(6).children(|ui| {
                    ui.text(t(locale, Msg::PairPrefill)).text_sm().muted();
                    // Only a couple fit; the field stays editable for the rest.
                    for candidate in state.pairing_candidates.iter().take(2).cloned() {
                        if ui
                            .button(candidate.as_str())
                            .small()
                            .outline()
                            .disabled(state.pairing.busy)
                            .clicked()
                        {
                            state.pairing.endpoint = candidate;
                        }
                    }
                });
            }

            ui.field(t(locale, Msg::PairCode)).children(|ui| {
                ui.text_input(state.pairing.code.input_mut())
                    .mono()
                    .small()
                    .w(140)
                    .max_length(6)
                    .placeholder("示例：123456")
                    .disabled(state.pairing.busy);
                // Beside the input this line was cut off, and the part that
                // was lost is the one worth reading: the code is never saved.
                widgets::note(ui, t(locale, Msg::PairCodeHint));
            });

            ui.separator();
            widgets::section(ui, t(locale, Msg::ManualConnect));
            if validate_endpoint(&state.pairing.connect_endpoint).is_err() {
                widgets::note(ui, t(locale, Msg::ConnectNeedsAddress));
            } else {
                widgets::note(ui, t(locale, Msg::ManualConnectHint));
            }
            ui.field(t(locale, Msg::ConnectAddress)).children(|ui| {
                ui.text_input(&mut state.pairing.connect_endpoint)
                    .mono()
                    .small()
                    .w_fill()
                    .placeholder("示例：192.168.1.42:39555")
                    .disabled(state.pairing.busy);
                // The button that acts on this field sits with it, not in the
                // dialog's button row next to "Pair", which acts on the two
                // fields above.
                ui.row().w_fill().children(|ui| {
                    ui.spacer();
                    if ui
                        .button(t(locale, Msg::Connect))
                        .icon(IconName::Wifi)
                        .small()
                        .outline()
                        .disabled(
                            state.pairing.busy
                                || validate_endpoint(&state.pairing.connect_endpoint).is_err(),
                        )
                        .clicked()
                    {
                        let endpoint = state.pairing.connect_endpoint.clone();
                        if let Some(command) = state.request_manual_connect(&endpoint) {
                            commands.push(command);
                            ui.toast(t(locale, Msg::ToastConnecting))
                                .description(endpoint)
                                .success();
                            state.pairing.code.clear();
                            ui.close_dialog(DIALOG);
                        }
                    }
                });
            });
            if !state.connect_candidates.is_empty() {
                ui.row().w_fill().items_center().gap(6).children(|ui| {
                    ui.text(t(locale, Msg::PairPrefill)).text_sm().muted();
                    for candidate in state.connect_candidates.iter().take(2).cloned() {
                        if ui
                            .button(candidate.as_str())
                            .small()
                            .outline()
                            .disabled(state.pairing.busy)
                            .clicked()
                        {
                            state.pairing.connect_endpoint = candidate;
                        }
                    }
                });
            }

            if !state.pairing.busy && state.pairing.result.is_none() && !state.pairing.is_valid() {
                widgets::note(ui, t(locale, Msg::PairNeedsFields));
            }
            if state.pairing.busy {
                ui.text(t(locale, Msg::PairBusy))
                    .text_sm()
                    .text_color(theme.warning);
                // Escape/scrim still close the dialog (CPUI has no veto);
                // say so now, and the finish lands as a toast instead.
                widgets::note(ui, t(locale, Msg::PairBusyCloseHint));
            } else if let Some(note) = state.pairing.result.clone() {
                result(ui, state, &note, locale, commands);
            }

            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.spacer();
                let cancel = match state.pairing.result.is_some() {
                    true => Msg::PairClose,
                    false => Msg::PairCancel,
                };
                if ui
                    .button(t(locale, cancel))
                    .small()
                    .outline()
                    // While pairing, both buttons are disabled; Escape or the
                    // scrim still closes the dialog without cancelling adb.
                    .disabled(state.pairing.busy)
                    .clicked()
                {
                    // Closing the form drops the unused code from memory.
                    state.pairing.code.clear();
                    ui.close_dialog(DIALOG);
                }
                if ui
                    .button(t(locale, Msg::Pair))
                    .small()
                    .primary()
                    .disabled(state.pairing.busy || !state.pairing.is_valid())
                    .clicked()
                    && let Some(command) = state.pairing.submit()
                {
                    commands.push(command);
                }
            });
        });
    if shown.is_none() {
        state.pairing_dialog_open = false;
    }
}

/// The result line: classification text, adb's sanitised answer, the next
/// step on failure, or the auto-connect outcome on success.
fn result(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    note: &PairNote,
    locale: Locale,
    commands: &mut Vec<Command>,
) {
    let theme = ui.theme();
    let success = note.status.is_success();
    let color = match success {
        true => theme.success,
        false => theme.warning,
    };
    ui.text(status_text(locale, note.status))
        .text_sm()
        .font_bold()
        .text_color(color);
    if !note.message.is_empty() {
        // adb's own line, already scrubbed of the code by the supervisor.
        ui.text(format!("adb: {}", note.message))
            .mono()
            .text_sm()
            .muted()
            .truncate();
    }
    if success {
        match state.pairing.target.clone() {
            Some(target) => {
                let link = state.wireless_link(&target);
                let color = link_color(link, &theme);
                ui.row().w_fill().items_center().gap(6).children(|ui| {
                    widgets::dot(ui, 7.0, color);
                    ui.text(&target).mono().text_sm();
                    ui.text(link.label(locale)).text_sm().muted();
                    ui.spacer();
                    let needs_click = !matches!(
                        link,
                        WirelessLink::Connected
                            | WirelessLink::Connecting
                            | WirelessLink::Reconnecting { .. }
                    );
                    if needs_click
                        && ui
                            .button(t(locale, Msg::Connect))
                            .small()
                            .outline()
                            .clicked()
                        && let Some(command) = state.request_wireless_connect(&target)
                    {
                        commands.push(command);
                        ui.toast(t(locale, Msg::ToastConnecting))
                            .description(target)
                            .success();
                    }
                });
            }
            None if state.pairing.target_checked => {
                widgets::note(ui, t(locale, Msg::PairNoPort));
            }
            None => {
                ui.text(t(locale, Msg::PairFindingPort)).text_sm().muted();
            }
        }
    } else if let Some(action) = action_text(note.status.action()) {
        ui.text(t(locale, action)).text_sm().muted();
    }
}

pub(crate) fn status_text(locale: Locale, status: PairStatus) -> &'static str {
    let msg = match status {
        PairStatus::Paired => Msg::PairResultPaired,
        PairStatus::WrongCode => Msg::PairResultWrongCode,
        PairStatus::Unreachable => Msg::PairResultUnreachable,
        PairStatus::TimedOut => Msg::PairResultTimedOut,
        PairStatus::AwaitingCode => Msg::PairResultAwaitingCode,
        PairStatus::AdbUnavailable => Msg::PairResultAdbUnavailable,
        PairStatus::Failed => Msg::PairResultFailed,
        PairStatus::Unknown => Msg::PairResultUnknown,
    };
    t(locale, msg)
}

/// The core's next action, mapped onto the local copy table.
fn action_text(action: PairAction) -> Option<Msg> {
    match action {
        PairAction::None => None,
        PairAction::EnterCodeAgain => Some(Msg::PairActionEnterCodeAgain),
        PairAction::CheckNetwork => Some(Msg::PairActionCheckNetwork),
        PairAction::RestartAdb => Some(Msg::PairActionRestartAdb),
        PairAction::Retry => Some(Msg::PairActionRetry),
        PairAction::OpenLogs => Some(Msg::PairActionOpenLogs),
    }
}

/// Every pairing status has a localised line; failures also carry the core's
/// next step.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::WirelessLink;

    #[test]
    fn every_pair_status_has_a_localised_line_and_failures_have_a_step() {
        for status in [
            PairStatus::Paired,
            PairStatus::WrongCode,
            PairStatus::Unreachable,
            PairStatus::TimedOut,
            PairStatus::AwaitingCode,
            PairStatus::AdbUnavailable,
            PairStatus::Failed,
            PairStatus::Unknown,
        ] {
            for locale in [Locale::En, Locale::ZhCn] {
                assert!(!status_text(locale, status).is_empty(), "{status:?}");
            }
            if !status.is_success() {
                assert!(action_text(status.action()).is_some(), "{status:?}");
            }
        }
        assert!(action_text(PairAction::None).is_none());
    }

    #[test]
    fn wireless_labels_cover_every_link_state() {
        assert_eq!(
            WirelessLink::Reconnecting { attempt: 3 }.label(Locale::En),
            "Reconnecting (3/5)"
        );
        assert_eq!(
            WirelessLink::Reconnecting { attempt: 3 }.label(Locale::ZhCn),
            "重连中 (3/5)"
        );
        assert_eq!(
            WirelessLink::Connected.label(Locale::ZhCn),
            t(Locale::ZhCn, Msg::WirelessConnected)
        );
        assert_eq!(WirelessLink::Unknown.label(Locale::En), "Not connected");
    }
}
