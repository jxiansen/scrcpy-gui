//! The Device route: one screen that changes with the phone's state — connect,
//! start, or control the running session. Launch parameters live one level
//! down in [`advanced_page`].

use std::time::Instant;

use cpui::{Color, IconName, Rect, Theme, Ui};

use crate::backend::Command;
use crate::i18n::{Locale, Msg, t};
use crate::state::{
    AudioMode, Bitrate, CAMERA_SIZE_PRESETS, CameraFacing, Codec, DeskState, Device, DeviceKey,
    DeviceStatus, DisplaySize, Fps, Health, LaunchMode, MaxSize, Preset, Route, format_hms,
};
use crate::view::pairing;
use crate::view::widgets;

/// CPUI dialog key for the recording restart confirmation.
pub const RECORD_DIALOG: &str = "record-confirm";

/// Copies the command the core would actually run, with the recording target
/// resolved. Core warnings surface on the toast instead of being dropped.
fn copy_command(ui: &mut Ui<'_>, locale: Locale, serial: &str, draft: &crate::state::Draft) {
    let (line, warnings) = crate::supervisor::command_preview(serial, draft);
    ui.copy_text(line);
    match warnings.first() {
        Some(warning) => {
            ui.toast(t(locale, Msg::ToastCommandCopied))
                .description(warning.clone())
                .warning();
        }
        None => {
            ui.toast(t(locale, Msg::ToastCommandCopied)).success();
        }
    }
}

fn empty_art(ui: &mut Ui<'_>, theme: &Theme) {
    let accent = theme.accent;
    let surface = theme.surface;
    let muted = theme.muted_foreground;
    let green = theme.success;
    ui.canvas(96.0, 96.0).paint(move |p| {
        p.circle((48.0, 48.0), 44.0, 1.0, accent.alpha(0.16));
        p.circle((48.0, 48.0), 33.0, 1.0, accent.alpha(0.26));
        p.rounded(Rect::new(28.0, 14.0, 40.0, 68.0), 10.0, muted.alpha(0.55));
        p.rounded(Rect::new(29.0, 15.0, 38.0, 66.0), 9.0, surface);
        p.rounded(Rect::new(44.0, 20.0, 8.0, 2.0), 1.0, muted.alpha(0.5));
        p.rounded(Rect::new(34.0, 26.0, 28.0, 42.0), 5.0, accent.alpha(0.16));
        let squares = [
            (37.0, 30.0),
            (45.0, 30.0),
            (53.0, 30.0),
            (37.0, 39.0),
            (45.0, 39.0),
            (53.0, 39.0),
            (37.0, 48.0),
            (45.0, 48.0),
            (53.0, 48.0),
        ];
        for (index, (x, y)) in squares.into_iter().enumerate() {
            let color = match index {
                0 => accent.alpha(0.65),
                4 => green.alpha(0.55),
                _ => muted.alpha(0.28),
            };
            p.rounded(Rect::new(x, y, 6.0, 6.0), 1.5, color);
        }
        p.rounded(Rect::new(44.0, 73.0, 8.0, 2.0), 1.0, muted.alpha(0.45));
    });
}

fn device_avatar(ui: &mut Ui<'_>, theme: &Theme, accent_color: Color) {
    let surface = theme.surface;
    let border = theme.border_strong;
    let accent = theme.accent;
    ui.canvas(58.0, 76.0).paint(move |p| {
        p.rounded(Rect::new(0.0, 0.0, 58.0, 76.0), 13.0, border);
        p.rounded(Rect::new(1.0, 1.0, 56.0, 74.0), 12.0, surface);
        p.rounded(Rect::new(7.0, 14.0, 44.0, 46.0), 6.0, accent.alpha(0.16));
        p.rounded(Rect::new(26.0, 7.0, 6.0, 2.0), 1.0, accent_color.alpha(0.5));
        p.rounded(Rect::new(26.0, 66.0, 6.0, 4.0), 2.0, accent.alpha(0.75));
    });
}

/// No device yet: one explanation, one primary action, no empty panels.
fn empty_state(ui: &mut Ui<'_>, state: &mut DeskState, commands: &mut Vec<Command>, now: Instant) {
    let theme = ui.theme();
    let locale = state.settings.locale;
    ui.column()
        .w_fill()
        .h_fill()
        .items_center()
        .justify_center()
        .gap(10)
        .p(28)
        .children(|ui| {
            empty_art(ui, &theme);
            ui.heading(t(locale, Msg::ConnectTitle));
            ui.text(t(locale, Msg::NoDevicesHint))
                .muted()
                .text_sm()
                .w(420);
            ui.row().gap(8).items_center().children(|ui| {
                if ui
                    .button(t(locale, Msg::PairDevice))
                    .icon(IconName::Wifi)
                    .primary()
                    .clicked()
                {
                    pairing::open(ui, state);
                }
                if ui
                    .button(t(locale, Msg::RefreshDevices))
                    .icon(IconName::Refresh)
                    .outline()
                    .loading(state.refresh_in_flight(now))
                    .clicked()
                    && let Some(command) = state.request_refresh(now)
                {
                    commands.push(command);
                }
            });
            if !state.tools.ready {
                ui.column()
                    .w_fill()
                    .max_w(460)
                    .gap(8)
                    .p(12)
                    .bg(theme.surface)
                    .border(1, theme.border)
                    .rounded_md()
                    .items_center()
                    .children(|ui| {
                        widgets::note(ui, t(locale, Msg::ToolsMissingHint));
                        if let Some(text) = &state.tools_download {
                            widgets::note(ui, text);
                        }
                        ui.row().gap(8).items_center().children(|ui| {
                            if ui
                                .button(t(locale, Msg::OpenSettings))
                                .small()
                                .outline()
                                .clicked()
                            {
                                state.route = Route::Settings;
                            }
                            if state.tools.adb_found() {
                                widgets::restart_adb_button(ui, state, commands);
                            }
                        });
                    });
            } else {
                ui.row().gap(6).items_center().children(|ui| {
                    widgets::dot(ui, 6.0, theme.success);
                    ui.text(format!(
                        "{} · scrcpy {} · adb {}",
                        t(locale, Msg::ToolsReady),
                        state.tools.scrcpy,
                        state.tools.adb
                    ))
                    .text_sm()
                    .muted();
                });
            }
        });
}

fn select_device(ui: &mut Ui<'_>, state: &DeskState) {
    let locale = state.settings.locale;
    ui.column()
        .w_fill()
        .h_fill()
        .items_center()
        .justify_center()
        .gap(8)
        .p(28)
        .children(|ui| {
            ui.heading(t(locale, Msg::SelectDevice));
            widgets::note(ui, t(locale, Msg::SelectDeviceHint));
        });
}

pub fn page(ui: &mut Ui<'_>, state: &mut DeskState, commands: &mut Vec<Command>, now: Instant) {
    let theme = ui.theme();
    let locale = state.settings.locale;

    if state.devices.is_empty() {
        empty_state(ui, state, commands, now);
        return;
    }
    let Some(key) = state.selected.clone() else {
        select_device(ui, state);
        return;
    };
    let Some(device) = state.device(&key).cloned() else {
        select_device(ui, state);
        return;
    };
    let status = device.status();
    let (status_color, status_msg) = widgets::status_look(status, &theme);
    match status {
        DeviceStatus::Starting | DeviceStatus::Running | DeviceStatus::Stopping => live_page(
            ui,
            state,
            commands,
            now,
            &key,
            &device,
            status_color,
            status_msg,
            locale,
            &theme,
        ),
        _ => ready_page(
            ui,
            state,
            commands,
            now,
            &key,
            &device,
            status,
            status_color,
            status_msg,
            locale,
            &theme,
        ),
    }
}

/// Connected but not running: one clear primary action and a quiet link to
/// the advanced launch settings for the next start.
#[allow(clippy::too_many_arguments)]
fn ready_page(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    now: Instant,
    key: &DeviceKey,
    device: &Device,
    status: DeviceStatus,
    status_color: Color,
    status_msg: Msg,
    locale: Locale,
    theme: &Theme,
) {
    let android = match device.android.starts_with("Android") {
        true => device.android.clone(),
        false => format!("Android {}", device.android),
    };
    ui.column()
        .w_fill()
        .h_fill()
        .items_center()
        .justify_center()
        .gap(8)
        .p(24)
        .children(|ui| {
            ui.row().gap(6).items_center().children(|ui| {
                widgets::dot(ui, 7.0, status_color);
                ui.text(format!(
                    "{} · {}",
                    t(locale, status_msg),
                    device.connection.label()
                ))
                .text_sm()
                .font_medium()
                .text_color(status_color);
            });
            device_avatar(ui, theme, status_color);
            ui.heading(&device.name);
            ui.text(format!("{} · {}", device.manufacturer, android))
                .muted()
                .text_sm();
            ui.text(&device.serial).mono().text_sm().muted();

            if let Some(message) = device.failure() {
                ui.column()
                    .w_fill()
                    .max_w(520)
                    .gap(8)
                    .p(12)
                    .bg(theme.surface)
                    .border(1, theme.danger)
                    .rounded_md()
                    .children(|ui| {
                        ui.text(t(locale, Msg::StatusFailed))
                            .font_semibold()
                            .text_color(theme.danger);
                        ui.text(message).text_sm();
                        ui.row().gap(8).items_center().children(|ui| {
                            if ui
                                .button(t(locale, Msg::ViewLogs))
                                .icon(IconName::Info)
                                .small()
                                .outline()
                                .clicked()
                            {
                                state.route = Route::Diagnostics;
                            }
                            widgets::restart_adb_button(ui, state, commands);
                            if ui.button(t(locale, Msg::Dismiss)).small().ghost().clicked() {
                                state.dismiss_failure(key);
                            }
                        });
                    });
            }

            ui.column()
                .w_fill()
                .max_w(520)
                .items_center()
                .gap(7)
                .children(|ui| {
                    if device.can_start() {
                        if state.tools.ready {
                            if ui
                                .button(state.draft.mode.start_label(locale))
                                .icon(IconName::Play)
                                .primary()
                                .large()
                                .clicked()
                                && let Some(command) = state.request_start(key, now)
                            {
                                commands.push(command);
                            }
                        } else {
                            ui.button(state.draft.mode.start_label(locale))
                                .icon(IconName::Play)
                                .primary()
                                .large()
                                .disabled(true);
                            ui.text(t(locale, Msg::ToolsMissingHint)).text_sm().muted();
                            if ui
                                .button(t(locale, Msg::OpenSettings))
                                .small()
                                .outline()
                                .clicked()
                            {
                                state.route = Route::Settings;
                            }
                        }
                    } else {
                        match status {
                            DeviceStatus::Unauthorized => {
                                ui.text(t(locale, Msg::StatusActionAuthorize))
                                    .text_sm()
                                    .muted();
                                ui.row().gap(8).items_center().children(|ui| {
                                    if ui
                                        .button(t(locale, Msg::Retry))
                                        .icon(IconName::Refresh)
                                        .small()
                                        .outline()
                                        .disabled(state.refresh_in_flight(now))
                                        .clicked()
                                        && let Some(command) = state.request_refresh(now)
                                    {
                                        commands.push(command);
                                    }
                                    widgets::restart_adb_button(ui, state, commands);
                                });
                            }
                            DeviceStatus::Offline => {
                                ui.text(t(locale, Msg::StatusActionReconnect))
                                    .text_sm()
                                    .muted();
                                if ui
                                    .button(t(locale, Msg::Retry))
                                    .icon(IconName::Refresh)
                                    .small()
                                    .outline()
                                    .disabled(state.refresh_in_flight(now))
                                    .clicked()
                                    && let Some(command) = state.request_refresh(now)
                                {
                                    commands.push(command);
                                }
                            }
                            _ => {
                                widgets::note(ui, t(locale, status_msg));
                            }
                        }
                    }
                    ui.flow()
                        .w_fill()
                        .gap_x(8)
                        .gap_y(4)
                        .items_center()
                        .justify_center()
                        .children(|ui| {
                            ui.text(format!(
                                "{}: {}",
                                t(locale, Msg::Preset),
                                state.draft.config_line(locale)
                            ))
                            .text_sm()
                            .muted();
                            if ui
                                .button(t(locale, Msg::AdvancedSettings))
                                .small()
                                .ghost()
                                .clicked()
                            {
                                state.route = Route::Advanced;
                            }
                        });
                });
        });
}

fn mirror_art(ui: &mut Ui<'_>, theme: &Theme) {
    let bg = theme.background;
    let surface = theme.surface;
    let border = theme.border_strong;
    let accent = theme.accent;
    let green = theme.success;
    let warning = theme.warning;
    let danger = theme.danger;
    let muted = theme.muted_foreground;
    ui.canvas(230.0, 180.0).paint(move |p| {
        p.rounded(Rect::new(0.0, 0.0, 230.0, 180.0), 9.0, border);
        p.rounded(Rect::new(1.0, 1.0, 228.0, 178.0), 8.0, bg);
        p.rounded(Rect::new(1.0, 1.0, 228.0, 24.0), 8.0, surface);
        p.rect(Rect::new(1.0, 24.0, 228.0, 1.0), border);
        for i in 0..3 {
            p.rounded(
                Rect::new(9.0 + i as f32 * 7.0, 10.0, 4.0, 4.0),
                2.0,
                muted.alpha(0.6),
            );
        }
        p.rounded(Rect::new(88.0, 10.0, 54.0, 3.0), 1.5, muted.alpha(0.45));
        p.rounded(Rect::new(72.0, 34.0, 86.0, 134.0), 11.0, border);
        p.rounded(Rect::new(73.0, 35.0, 84.0, 132.0), 10.0, accent.alpha(0.18));
        p.rounded(Rect::new(80.0, 42.0, 26.0, 3.0), 1.5, muted.alpha(0.6));
        p.rounded(Rect::new(140.0, 42.0, 10.0, 3.0), 1.5, muted.alpha(0.6));
        p.rounded(Rect::new(88.0, 52.0, 54.0, 3.0), 1.5, surface.alpha(0.75));
        let colors = [accent, green, warning, danger, accent, muted];
        for row in 0..2 {
            for col in 0..3 {
                let index = row * 3 + col;
                p.rounded(
                    Rect::new(
                        86.0 + col as f32 * 14.0,
                        66.0 + row as f32 * 20.0,
                        10.0,
                        10.0,
                    ),
                    3.0,
                    colors[index].alpha(0.75),
                );
            }
        }
        p.rounded(Rect::new(82.0, 140.0, 66.0, 16.0), 8.0, surface.alpha(0.65));
        for col in 0..4 {
            p.rounded(
                Rect::new(87.0 + col as f32 * 14.0, 145.0, 8.0, 6.0),
                2.0,
                muted.alpha(0.45),
            );
        }
    });
}

/// A session is in flight: header, the two actions that matter, where the
/// real picture lives, and one small tool-status line.
#[allow(clippy::too_many_arguments)]
fn live_page(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    now: Instant,
    key: &DeviceKey,
    device: &Device,
    status_color: Color,
    status_msg: Msg,
    locale: Locale,
    theme: &Theme,
) {
    let mut open_record_confirm = false;
    let android = match device.android.starts_with("Android") {
        true => device.android.clone(),
        false => format!("Android {}", device.android),
    };
    ui.column()
        .w_fill()
        .h_fill()
        .items_center()
        .p(20)
        .children(|ui| {
            ui.column()
                .w_fill()
                .max_w(820)
                .h_fill()
                .gap(12)
                .children(|ui| {
                    ui.row().w_fill().items_start().gap(12).children(|ui| {
                        ui.column().w_fill().gap(3).children(|ui| {
                            ui.row().gap(6).items_center().children(|ui| {
                                widgets::dot(ui, 7.0, status_color);
                                ui.text(t(locale, status_msg))
                                    .text_sm()
                                    .font_medium()
                                    .text_color(status_color);
                                if let Some(elapsed) = device.elapsed(now) {
                                    ui.text(format_hms(elapsed))
                                        .mono()
                                        .text_sm()
                                        .muted()
                                        .tabular_nums(true);
                                }
                            });
                            ui.heading(&device.name);
                            ui.text(format!(
                                "{} · {} · {}",
                                device.manufacturer,
                                android,
                                device.connection.label()
                            ))
                            .text_sm()
                            .muted()
                            .truncate();
                        });
                        if device.can_stop()
                            && ui
                                .button(t(locale, Msg::Stop))
                                .icon(IconName::Stop)
                                .outline()
                                .clicked()
                            && let Some(command) = state.request_stop(key, now)
                        {
                            commands.push(command);
                        }
                    });

                    if let Some(message) = device.failure() {
                        ui.alert(message)
                            .title(t(locale, Msg::StatusFailed))
                            .icon(IconName::Error)
                            .danger();
                    }

                    let recording = device.is_recording();
                    let recording_pending = state.recording_pending(key, now);
                    let screenshot_pending = state.screenshot_pending(key, now);
                    let record = match recording_pending {
                        true => Msg::RecordingRestarting,
                        false => match recording {
                            true => Msg::StopRecording,
                            false => Msg::Record,
                        },
                    };
                    let record_hint = match recording_pending {
                        true => Msg::RecordingRestarting,
                        false if state.draft.mode == LaunchMode::Otg => Msg::RecordOtgNone,
                        false if !device.is_running() => Msg::RecordNeedsSession,
                        false => Msg::RecordRestartsHint,
                    };
                    let record_disabled = recording_pending
                        || !device.is_running()
                        || state.draft.mode == LaunchMode::Otg;
                    let screenshot_hint = match screenshot_pending {
                        true => Msg::Screenshot,
                        false if !state.tools.adb_found() => Msg::ScreenshotNeedsTools,
                        false if device.health != Health::Ready => Msg::ScreenshotNeedsReady,
                        false => Msg::Screenshot,
                    };
                    let screenshot_disabled = screenshot_pending
                        || !state.tools.adb_found()
                        || device.health != Health::Ready;

                    ui.flow()
                        .w_fill()
                        .gap_x(8)
                        .gap_y(6)
                        .items_center()
                        .children(|ui| {
                            if ui
                                .button(t(locale, Msg::Screenshot))
                                .icon(IconName::Camera)
                                .outline()
                                .loading(screenshot_pending)
                                .disabled(screenshot_disabled)
                                .tooltip(t(locale, screenshot_hint))
                                .clicked()
                                && let Some(command) = state.request_screenshot(key, now)
                            {
                                commands.push(command);
                            }
                            if ui
                                .button(t(locale, record))
                                .icon(IconName::Circle)
                                .outline()
                                .loading(recording_pending)
                                .disabled(record_disabled)
                                .tooltip(t(locale, record_hint))
                                .clicked()
                            {
                                open_record_confirm = true;
                            }
                            if recording {
                                ui.text(format!(
                                    "REC · {}",
                                    state.draft.record_target_note(locale, &key.0)
                                ))
                                .text_sm()
                                .text_color(theme.danger)
                                .truncate();
                            } else {
                                ui.text(t(locale, record_hint)).text_sm().muted().truncate();
                            }
                        });

                    ui.row()
                        .w_fill()
                        .h(300.0)
                        .p(20)
                        .gap(18)
                        .items_center()
                        .bg(theme.surface)
                        .border(1, theme.border)
                        .rounded_md()
                        .children(|ui| {
                            ui.column().w_fill().gap(7).children(|ui| {
                                ui.text(t(locale, Msg::ExternalWindowTitle))
                                    .text_size(16.0)
                                    .font_semibold();
                                ui.text(t(locale, Msg::ExternalWindowHint))
                                    .text_sm()
                                    .muted();
                                ui.text(t(locale, Msg::RecenterHint)).text_sm().muted();
                                ui.row().gap(8).items_center().children(|ui| {
                                    if ui
                                        .button(t(locale, Msg::RecenterWindow))
                                        .icon(IconName::Locate)
                                        .outline()
                                        .clicked()
                                    {
                                        commands.push(Command::Recenter { key: key.clone() });
                                    }
                                });
                            });
                            mirror_art(ui, theme);
                        });
                    ui.spacer();

                    ui.row().w_fill().items_center().gap(7).children(|ui| {
                        let (dot_color, tool_msg) = match state.tools.ready {
                            true => (theme.success, Msg::ToolsReady),
                            false => (theme.danger, Msg::ToolsMissing),
                        };
                        widgets::dot(ui, 6.0, dot_color);
                        if let Some(text) = &state.tools_download {
                            ui.text(format!("{}: {}", t(locale, Msg::DownloadingTools), text))
                                .text_sm()
                                .muted()
                                .truncate();
                        } else if state.tools.ready {
                            ui.text(format!(
                                "{} · scrcpy {} · adb {}",
                                t(locale, tool_msg),
                                state.tools.scrcpy,
                                state.tools.adb
                            ))
                            .text_sm()
                            .muted()
                            .truncate();
                        } else {
                            ui.text(t(locale, tool_msg)).text_sm().muted().truncate();
                        }
                        ui.spacer();
                        let snapshot = device.session_draft.as_ref().unwrap_or(&state.draft);
                        ui.text(format!(
                            "{} · {}",
                            snapshot.mode.label(locale),
                            snapshot.preset.label(locale)
                        ))
                        .text_sm()
                        .muted();
                    });
                });
        });

    if open_record_confirm {
        ui.open_dialog(RECORD_DIALOG);
    }
    let recording_pending = state.recording_pending(key, now);
    if ui.is_dialog_open(RECORD_DIALOG) && !device.is_running() {
        ui.close_dialog(RECORD_DIALOG);
    }
    ui.dialog(RECORD_DIALOG)
        .title(t(locale, Msg::RecordConfirmTitle))
        .children(|ui| {
            widgets::note(ui, t(locale, Msg::RecordConfirmBody));
            widgets::note(ui, &state.draft.record_target_note(locale, &key.0));
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.spacer();
                if ui
                    .button(t(locale, Msg::PairCancel))
                    .small()
                    .outline()
                    .clicked()
                {
                    ui.close_dialog(RECORD_DIALOG);
                }
                if ui
                    .button(t(locale, Msg::RecordConfirmAction))
                    .small()
                    .primary()
                    .loading(recording_pending)
                    .clicked()
                {
                    ui.close_dialog(RECORD_DIALOG);
                    if let Some(command) = state.request_recording(key, now) {
                        commands.push(command);
                    }
                }
            });
        });
}

/// Everything that affects the next start, one level below the main screen.
pub fn advanced_page(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    now: Instant,
) {
    let locale = state.settings.locale;
    let Some(key) = state.selected.clone() else {
        state.route = Route::Device;
        return;
    };
    let Some(device) = state.device(&key).cloned() else {
        state.route = Route::Device;
        return;
    };
    let _ = now;
    ui.column().w_fill().max_w(700).gap(12).children(|ui| {
        ui.row().w_fill().items_start().gap(12).children(|ui| {
            ui.column().w_fill().gap(3).children(|ui| {
                if ui
                    .button(format!("← {}", t(locale, Msg::Back)))
                    .small()
                    .ghost()
                    .clicked()
                {
                    state.route = Route::Device;
                }
                ui.heading(t(locale, Msg::LaunchSettings));
                widgets::note(ui, t(locale, Msg::LaunchSettingsHint));
            });
            ui.row().gap(8).items_center().children(|ui| {
                if ui
                    .button(t(locale, Msg::CopyCommand))
                    .icon(IconName::Copy)
                    .small()
                    .ghost()
                    .clicked()
                {
                    copy_command(ui, locale, &device.serial, &state.draft);
                    commands.push(Command::CopyArgs { key: key.clone() });
                }
                if ui.button(t(locale, Msg::Done)).small().outline().clicked() {
                    state.route = Route::Device;
                }
            });
        });
        launch_settings(ui, state, commands, locale, &key, device.health);
    });
}

/// The draft form, grouped as picture / audio / behaviour / recording. The
/// real argument mapping lives in `scrcpy-desk-core` (see
/// `crate::supervisor::command_preview`).
fn launch_settings(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    locale: Locale,
    key: &DeviceKey,
    health: Health,
) {
    if let Some(paths) = ui.file_dialog_result("record-path")
        && let Some(path) = paths.first()
    {
        state.draft.record_path = path.to_string_lossy().into_owned();
    }
    let theme = ui.theme();
    ui.column()
        .w_fill()
        .gap(12)
        .p(14)
        .bg(theme.surface)
        .border(1, theme.border)
        .rounded_md()
        .children(|ui| {
            // The session mode decides which rows below apply. Switching it
            // only edits the draft: the running session is untouched.
            ui.column().w_fill().gap(4).children(|ui| {
                ui.text(t(locale, Msg::SessionMode)).text_sm().muted();
                ui.segmented(&mut state.draft.mode)
                    .small()
                    .children(|group| {
                        for mode in LaunchMode::ALL {
                            group.item(mode, mode.label(locale));
                        }
                    });
                if let Some(hint) = state.draft.mode.hint(locale) {
                    widgets::note(ui, hint);
                }
            });

            widgets::group_heading(ui, t(locale, Msg::Picture));

            // Read after the picker, so the rows below already match the mode
            // the user just chose.
            let mode = state.draft.mode;
            match mode {
                LaunchMode::Mirror => {}
                LaunchMode::Camera => {
                    camera_controls(ui, state, commands, locale, key, health);
                }
                LaunchMode::VirtualDisplay => virtual_display_controls(ui, state, locale),
                LaunchMode::Otg => {
                    ui.alert(t(locale, Msg::OtgWarning))
                        .title(t(locale, Msg::ModeOtg))
                        .icon(IconName::Warning)
                        .warning();
                }
            }

            // OTG is keyboard/mouse injection only: scrcpy returns before
            // any video, audio, behaviour or recording argument.
            if mode == LaunchMode::Otg {
                return;
            }

            // The columns wrap to two or one when the main column narrows, so
            // a 140 px select never pushes the panel past the window edge.
            ui.flow().w_fill().gap_x(20).gap_y(10).children(|ui| {
                widgets::labeled(ui, t(locale, Msg::Preset), |ui| {
                    let options = Preset::ALL.map(|value| (value, value.label(locale)));
                    if ui
                        .select(&mut state.draft.preset, &options)
                        .w(140)
                        .changed()
                    {
                        state.draft.apply_preset();
                    }
                });
                // The core ignores `max_size` in camera mode (it uses the
                // camera size), so the control would lie.
                if mode != LaunchMode::Camera {
                    widgets::labeled(ui, t(locale, Msg::MaxSize), |ui| {
                        let options = MaxSize::ALL.map(|value| (value, value.label(locale)));
                        if ui
                            .select(&mut state.draft.max_size, &options)
                            .w(140)
                            .changed()
                            && state.draft.preset != Preset::Custom
                        {
                            state.draft.preset = Preset::Custom;
                        }
                    });
                }
                widgets::labeled(ui, t(locale, Msg::FrameRate), |ui| {
                    let options = Fps::ALL.map(|value| (value, value.label()));
                    if ui.select(&mut state.draft.fps, &options).w(140).changed()
                        && state.draft.preset != Preset::Custom
                    {
                        state.draft.preset = Preset::Custom;
                    }
                });
            });

            ui.flow().w_fill().gap_x(20).gap_y(10).children(|ui| {
                widgets::labeled(ui, t(locale, Msg::BitRate), |ui| {
                    let options = Bitrate::ALL.map(|value| (value, value.label()));
                    if ui
                        .select(&mut state.draft.bitrate, &options)
                        .w(140)
                        .changed()
                        && state.draft.preset != Preset::Custom
                    {
                        state.draft.preset = Preset::Custom;
                    }
                });
                widgets::labeled(ui, t(locale, Msg::Codec), |ui| {
                    let options = Codec::ALL.map(|value| (value, value.label()));
                    if ui.select(&mut state.draft.codec, &options).w(140).changed()
                        && state.draft.preset != Preset::Custom
                    {
                        state.draft.preset = Preset::Custom;
                    }
                });
            });

            // Audio is its own group: a switch for on/off, then the quality
            // it keeps while it is on. Neither touches the picture preset.
            widgets::group_heading(ui, t(locale, Msg::Audio));
            ui.flow()
                .w_fill()
                .gap_x(12)
                .gap_y(8)
                .items_center()
                .children(|ui| {
                    let mut enabled = state.draft.audio_enabled();
                    let state_label = match enabled {
                        true => Msg::AudioOn,
                        false => Msg::AudioOff,
                    };
                    // The on/off word rides on the switch itself, so it
                    // is part of the clickable control, not scenery.
                    if ui
                        .switch(&mut enabled, t(locale, state_label))
                        .tooltip(t(locale, Msg::Audio))
                        .aria_label(t(locale, Msg::Audio))
                        .changed()
                    {
                        state.draft.set_audio_enabled(enabled);
                    }
                    widgets::labeled(ui, t(locale, Msg::AudioQuality), |ui| {
                        let mut quality = match state.draft.audio {
                            AudioMode::Off => state.draft.audio_quality,
                            quality => quality,
                        };
                        let options = [
                            (AudioMode::Opus128, AudioMode::Opus128.label()),
                            (AudioMode::Opus64, AudioMode::Opus64.label()),
                        ];
                        if ui
                            .select(&mut quality, &options)
                            .w(168)
                            .disabled(!enabled)
                            .changed()
                        {
                            state.draft.set_audio_quality(quality);
                        }
                    });
                });

            // Every behaviour option carries one line saying what it will do.
            widgets::group_heading(ui, t(locale, Msg::SessionBehavior));
            ui.flow().w_fill().gap_x(20).gap_y(8).children(|ui| {
                for (value, label, hint) in [
                    (
                        &mut state.draft.keep_awake,
                        Msg::KeepAwake,
                        Msg::KeepAwakeHint,
                    ),
                    (
                        &mut state.draft.turn_screen_off,
                        Msg::TurnScreenOff,
                        Msg::TurnScreenOffHint,
                    ),
                    (&mut state.draft.read_only, Msg::ReadOnly, Msg::ReadOnlyHint),
                    (
                        &mut state.draft.always_on_top,
                        Msg::AlwaysOnTop,
                        Msg::AlwaysOnTopHint,
                    ),
                    (
                        &mut state.draft.fullscreen,
                        Msg::Fullscreen,
                        Msg::FullscreenHint,
                    ),
                ] {
                    ui.column().w(200).gap(2).children(|ui| {
                        ui.checkbox(value, t(locale, label));
                        ui.text(t(locale, hint)).text_sm().muted();
                    });
                }
            });

            let mut recording_open = state.recording_open;
            ui.collapsible(t(locale, Msg::Recording))
                .open(&mut recording_open)
                .children(|ui| {
                    ui.flow()
                        .w_fill()
                        .gap_x(8)
                        .gap_y(8)
                        .items_center()
                        .children(|ui| {
                            ui.checkbox(&mut state.draft.record, t(locale, Msg::RecordTo));
                            ui.text_input(&mut state.draft.record_path)
                                .mono()
                                .small()
                                .w(320)
                                .disabled(!state.draft.record);
                            if ui
                                .button(t(locale, Msg::ChoosePath))
                                .small()
                                .outline()
                                .disabled(!state.draft.record)
                                .clicked()
                            {
                                // A folder: the supervisor names the file, so the user
                                // never has to invent one.
                                ui.show_file_dialog("record-path", cpui::FileDialog::open_folder());
                            }
                        });
                    if state.draft.record {
                        // The file the supervisor will write, so the target
                        // is never a guess.
                        widgets::note(ui, &state.draft.record_target_note(locale, &key.0));
                    }
                });
            state.recording_open = recording_open;

            // Two clicks, like the other destructive controls: a tuned draft
            // cannot be brought back.
            ui.row().w_fill().items_center().children(|ui| {
                ui.spacer();
                let label = match state.reset_confirm {
                    true => Msg::ConfirmResetDefaults,
                    false => Msg::ResetDefaults,
                };
                let button = ui.button(t(locale, label)).small().ghost();
                let button = match state.reset_confirm {
                    true => button.danger(),
                    false => button,
                };
                if button.clicked() {
                    match state.reset_confirm {
                        true => state.reset_draft(),
                        false => state.reset_confirm = true,
                    }
                }
            });
        });
}

/// Camera mode: facing, size, explicit id and the high-speed switch.
///
/// The listing is requested once per device selection, and only from a device
/// adb reports as ready; a device that cannot answer leaves the static presets
/// in place and is not asked again on every frame.
fn camera_controls(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    locale: Locale,
    key: &DeviceKey,
    health: Health,
) {
    if health == Health::Ready && state.cameras.needs_listing(key) {
        state.cameras.mark_requested(key);
        commands.push(Command::ListCameras { key: key.clone() });
    }
    // The static presets below always render; say why the listing is not
    // there yet instead of letting it look like the phone has no cameras.
    match health {
        Health::Ready => {}
        Health::Unauthorized => widgets::note(ui, t(locale, Msg::StatusActionAuthorize)),
        Health::Offline => widgets::note(ui, t(locale, Msg::StatusActionReconnect)),
    }
    let sizes = camera_size_options(state, locale);
    let facings = camera_facing_options(state, locale);
    ui.flow().w_fill().gap_x(20).gap_y(10).children(|ui| {
        widgets::labeled(ui, t(locale, Msg::CameraFacing), |ui| {
            ui.select(&mut state.draft.camera_facing, &facings).w(140);
        });
        widgets::labeled(ui, t(locale, Msg::CameraSize), |ui| {
            ui.select(&mut state.draft.camera_size, &sizes).w(150);
        });
    });
    // The explicit ID, zoom and the two capture switches are what most people
    // never touch, so they sit one level down: the first screen keeps the two
    // choices that pick a camera.
    let mut advanced_open = state.camera_advanced_open;
    ui.collapsible(t(locale, Msg::CameraAdvanced))
        .open(&mut advanced_open)
        .children(|ui| {
            ui.flow().w_fill().gap_x(20).gap_y(10).children(|ui| {
                widgets::labeled(ui, t(locale, Msg::CameraId), |ui| {
                    ui.text_input(&mut state.draft.camera_id)
                        .placeholder(t(locale, Msg::CameraIdHint))
                        .mono()
                        .small()
                        .w(120);
                });
                widgets::labeled(ui, t(locale, Msg::CameraZoom), |ui| {
                    ui.select(&mut state.draft.camera_zoom, &camera_zoom_options(locale))
                        .w(120);
                });
                ui.checkbox(
                    &mut state.draft.camera_high_speed,
                    t(locale, Msg::CameraHighSpeed),
                );
                ui.checkbox(&mut state.draft.camera_torch, t(locale, Msg::CameraTorch));
            });
        });
    state.camera_advanced_open = advanced_open;

    if state.cameras.listed {
        if state.cameras.cameras.is_empty() {
            widgets::note(ui, t(locale, Msg::CameraNone));
        } else {
            let detail = state
                .cameras
                .cameras
                .iter()
                .map(|camera| format!("#{} {} {}", camera.id, camera.facing, camera.size))
                .collect::<Vec<_>>()
                .join("   ");
            widgets::note(
                ui,
                &format!("{} {}", t(locale, Msg::CameraDetected), detail),
            );
        }
    }
}

/// Zoom choices: auto (1x) plus the usual digital zoom steps. Values are
/// stored as text in [`Draft::camera_zoom`] and parsed in the mapping.
fn camera_zoom_options(locale: Locale) -> Vec<(String, String)> {
    let mut options = vec![(String::new(), t(locale, Msg::SizeAuto).to_owned())];
    for zoom in ["1.5", "2", "3", "4"] {
        options.push((zoom.to_owned(), format!("{zoom}×")));
    }
    options
}

/// The camera size choices: "auto", the static presets, then whatever the
/// device listing reported. The current choice stays selectable so a stale
/// value cannot vanish from the dropdown.
fn camera_size_options(state: &DeskState, locale: Locale) -> Vec<(String, String)> {
    let mut options: Vec<(String, String)> =
        vec![(String::new(), t(locale, Msg::SizeAuto).to_owned())];
    for preset in CAMERA_SIZE_PRESETS {
        options.push((preset.to_owned(), preset.to_owned()));
    }
    for size in state.cameras.sizes() {
        if !options.iter().any(|(value, _)| value == size) {
            options.push((size.to_owned(), size.to_owned()));
        }
    }
    if !options
        .iter()
        .any(|(value, _)| value == &state.draft.camera_size)
    {
        options.push((
            state.draft.camera_size.clone(),
            state.draft.camera_size.clone(),
        ));
    }
    options
}

/// The facing choices: every facing before a listing, then only the facings
/// the phone actually reported. The current choice is always kept, so a value
/// chosen from an earlier device does not disappear without a trace.
fn camera_facing_options(state: &DeskState, locale: Locale) -> Vec<(CameraFacing, &'static str)> {
    let listed: Vec<CameraFacing> = state
        .cameras
        .cameras
        .iter()
        .filter_map(|camera| CameraFacing::from_listing(&camera.facing))
        .collect();
    let mut options: Vec<(CameraFacing, &'static str)> =
        vec![(CameraFacing::Default, CameraFacing::Default.label(locale))];
    for facing in CameraFacing::ALL {
        if facing == CameraFacing::Default {
            continue;
        }
        if listed.is_empty() || listed.contains(&facing) {
            options.push((facing, facing.label(locale)));
        }
    }
    if !options
        .iter()
        .any(|(value, _)| *value == state.draft.camera_facing)
    {
        options.push((
            state.draft.camera_facing,
            state.draft.camera_facing.label(locale),
        ));
    }
    options
}

/// Virtual display mode: size, the app to launch, flexible resizing and the
/// system decorations switch.
fn virtual_display_controls(ui: &mut Ui<'_>, state: &mut DeskState, locale: Locale) {
    ui.flow().w_fill().gap_x(20).gap_y(10).children(|ui| {
        widgets::labeled(ui, t(locale, Msg::DisplaySize), |ui| {
            let options = DisplaySize::ALL.map(|size| (size, size.label(locale)));
            ui.select(&mut state.draft.new_display_size, &options)
                .w(150);
        });
        widgets::labeled(ui, t(locale, Msg::StartApp), |ui| {
            ui.text_input(&mut state.draft.start_app)
                .mono()
                .small()
                .w(220);
        });
    });
    ui.flow().w_fill().gap_x(18).gap_y(4).children(|ui| {
        // scrcpy refuses `--flex-display` with `--no-control`: show the switch
        // as unavailable rather than starting a session that exits at once.
        let read_only = state.draft.read_only;
        let mut flex = state.draft.flex_display_effective();
        if ui
            .checkbox(&mut flex, t(locale, Msg::FlexDisplay))
            .disabled(read_only)
            .changed()
        {
            state.draft.flex_display = flex;
        }
        ui.checkbox(
            &mut state.draft.system_decorations,
            t(locale, Msg::SystemDecorations),
        );
    });
    if state.draft.read_only {
        widgets::note(ui, t(locale, Msg::FlexNeedsControl));
    }
    widgets::note(ui, t(locale, Msg::StartAppHint));
}
