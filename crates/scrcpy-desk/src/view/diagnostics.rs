//! Diagnostics and console: versions, adb state, the device table, the
//! report actions, update check and the log card. Kept out of the main flow
//! until something needs troubleshooting.

use std::time::Instant;

use cpui::{IconName, Ui};

use crate::backend::Command;
use crate::i18n::{self, Msg, t};
use crate::state::{DeskState, Phase, Route, UpdateStatus, format_hms};
use crate::view::{chrome, widgets};

pub fn page(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    now: Instant,
    backend: &'static str,
) {
    let theme = ui.theme();
    let locale = state.settings.locale;

    ui.column().w_fill().max_w(720).gap(12).children(|ui| {
        ui.row().w_fill().items_start().children(|ui| {
            ui.column().w_fill().gap(2).children(|ui| {
                if ui
                    .button(format!("← {}", t(locale, Msg::Back)))
                    .small()
                    .ghost()
                    .clicked()
                {
                    state.route = Route::Settings;
                }
                ui.heading(t(locale, Msg::DiagnosticsConsole));
                widgets::note(ui, t(locale, Msg::DiagnosticsHint));
            });
            if ui.button(t(locale, Msg::Done)).small().outline().clicked() {
                state.route = Route::Settings;
            }
        });

        ui.column()
            .w_fill()
            .gap(6)
            .p(14)
            .bg(theme.surface)
            .border(1, theme.border)
            .rounded_md()
            .children(|ui| {
                widgets::kv(
                    ui,
                    t(locale, Msg::Version),
                    &format!(
                        "Scrcpy Desk {} · scrcpy {} · adb {} · cpui 0.2",
                        env!("CARGO_PKG_VERSION"),
                        state.tools.scrcpy,
                        state.tools.adb
                    ),
                );
                ui.row().w_fill().gap(10).items_center().children(|ui| {
                    ui.text(t(locale, Msg::AdbStatus)).text_sm().muted().w(96);
                    widgets::dot(
                        ui,
                        7.0,
                        match state.tools.adb_running {
                            true => theme.success,
                            false => theme.danger,
                        },
                    );
                    let adb = match state.tools.adb_running {
                        true => t(locale, Msg::AdbRunning),
                        false => t(locale, Msg::StatusOffline),
                    };
                    ui.text(format!(
                        "adb {} · {} · {}",
                        state.tools.adb,
                        adb,
                        i18n::devices_count(locale, state.devices.len())
                    ))
                    .text_sm();
                });
                widgets::kv(ui, t(locale, Msg::Backend), backend);
            });

        ui.column()
            .w_fill()
            .p(12)
            .gap(5)
            .bg(theme.surface)
            .border(1, theme.border)
            .rounded_md()
            .children(|ui| {
                widgets::section(ui, t(locale, Msg::Devices));
                if state.devices.is_empty() {
                    widgets::note(ui, t(locale, Msg::NoDevices));
                }
                for device in state.devices.iter() {
                    let status = device.status();
                    let (color, msg) = widgets::status_look(status, &theme);
                    ui.row().w_fill().gap(10).items_center().children(|ui| {
                        widgets::dot(ui, 7.0, color);
                        ui.text(&device.name).w(150).truncate();
                        ui.text(&device.serial).mono().text_sm().muted().w(110);
                        ui.text(device.connection.label()).text_sm().muted().w(64);
                        ui.text(t(locale, msg)).text_sm().text_color(color);
                        ui.spacer();
                        let clock = match device.session.as_ref().map(|s| &s.phase) {
                            Some(Phase::Running { .. }) => {
                                format_hms(device.elapsed(now).unwrap_or_default())
                            }
                            Some(Phase::Starting { .. }) => String::from("…"),
                            Some(Phase::Stopping { .. }) => String::from("…"),
                            Some(Phase::Failed { .. }) | None => String::from("--:--:--"),
                        };
                        ui.text(clock).mono().text_sm().muted().tabular_nums(true);
                    });
                }
            });

        ui.row().w_fill().gap(8).items_center().children(|ui| {
            if ui
                .button(t(locale, Msg::CopyReport))
                .icon(IconName::Copy)
                .small()
                .primary()
                .clicked()
            {
                ui.copy_text(state.report(now, backend));
                ui.toast(t(locale, Msg::ToastReportCopied)).success();
                commands.push(Command::CopyReport);
            }
            widgets::restart_adb_button(ui, state, commands);
            if ui
                .button(t(locale, Msg::OpenLogDirectory))
                .icon(IconName::FolderOpen)
                .small()
                .ghost()
                .clicked()
            {
                commands.push(Command::OpenLogDirectory);
            }
            if ui
                .button(t(locale, Msg::CheckUpdate))
                .icon(IconName::Refresh)
                .small()
                .outline()
                .disabled(state.update_checking)
                .clicked()
                && let Some(command) = state.request_update_check()
            {
                commands.push(command);
            }
        });
        if state.update_checking {
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.spinner();
                ui.text(t(locale, Msg::CheckingUpdate)).text_sm().muted();
            });
        }
        match &state.update_status {
            Some(UpdateStatus::Available { version, url }) => {
                widgets::kv(
                    ui,
                    t(locale, Msg::UpdateAvailable),
                    &format!("{version} · {url}"),
                );
            }
            Some(UpdateStatus::UpToDate { version }) => {
                widgets::kv(ui, t(locale, Msg::UpdateUpToDate), version);
            }
            Some(UpdateStatus::Unavailable { reason }) => {
                let text = match reason.as_str() {
                    "not-configured" => t(locale, Msg::UpdateNotConfigured),
                    "fetch-failed" => t(locale, Msg::UpdateFetchFailed),
                    other => other,
                };
                widgets::kv(ui, t(locale, Msg::UpdateUnavailable), text);
            }
            None => {}
        }

        chrome::console_section(ui, state, commands);
    });
}
