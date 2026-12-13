//! The Device route: header, action bar, session summary and launch settings.

use std::time::Instant;

use cpui::{IconName, Ui};

use crate::backend::Command;
use crate::i18n::{Locale, Msg, t};
use crate::state::{
    AudioMode, Bitrate, CAMERA_SIZE_PRESETS, CameraFacing, Codec, DeskState, Device, DeviceKey,
    DeviceStatus, DisplaySize, Fps, Health, LaunchMode, MaxSize, Preset, Route, format_hms,
};
use crate::view::pairing;
use crate::view::widgets;

/// Copies the command the core would actually run (scheme §3.4): same mapping
/// and validation as a start, with the recording target resolved. Core
/// warnings surface on the toast instead of being dropped.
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

/// No device selected: either the first-run checklist (nothing connected
/// yet) or a plain invitation to pick one from the rail.
fn empty_state(ui: &mut Ui<'_>, state: &mut DeskState, commands: &mut Vec<Command>, now: Instant) {
    let theme = ui.theme();
    let locale = state.settings.locale;
    let has_devices = !state.devices.is_empty();
    ui.column()
        .w_fill()
        .max_w(640)
        .gap(10)
        .p(16)
        .bg(theme.surface)
        .border(1, theme.border)
        .rounded_md()
        .children(|ui| {
            match has_devices {
                true => {
                    ui.heading(t(locale, Msg::SelectDevice));
                    widgets::note(ui, t(locale, Msg::SelectDeviceHint));
                }
                false => {
                    ui.heading(t(locale, Msg::NoDevices));
                    widgets::note(ui, t(locale, Msg::NoDevicesHint));
                    for (number, step) in [
                        (1, Msg::EmptyStepUsbDebug),
                        (2, Msg::EmptyStepAuthorize),
                        (3, Msg::EmptyStepStart),
                    ] {
                        ui.row().w_fill().gap(8).items_start().children(|ui| {
                            ui.text(format!("{number}."))
                                .text_sm()
                                .font_bold()
                                .muted()
                                .w(20);
                            ui.text(t(locale, step)).text_sm();
                        });
                    }
                }
            }
            ui.row().w_fill().items_center().gap(6).children(|ui| {
                widgets::dot(
                    ui,
                    7.0,
                    match state.tools.ready {
                        true => theme.success,
                        false => theme.danger,
                    },
                );
                let tools = match state.tools.ready {
                    true => Msg::ToolsReady,
                    false => Msg::ToolsMissing,
                };
                ui.text(t(locale, tools)).text_sm().font_medium();
                if state.tools.ready {
                    ui.text(format!(
                        "scrcpy {} · adb {}",
                        state.tools.scrcpy, state.tools.adb
                    ))
                    .mono()
                    .text_sm()
                    .muted()
                    .truncate();
                }
            });
            if !state.tools.ready {
                widgets::note(ui, t(locale, Msg::ToolsMissingHint));
                // A first-run download is progress the user can watch,
                // not a log line behind a closed console.
                if let Some(text) = &state.tools_download {
                    widgets::note(ui, text);
                }
            }
            ui.flow()
                .w_fill()
                .gap_x(8)
                .gap_y(8)
                .items_center()
                .children(|ui| {
                    // Adding a phone is the only action here that brings one
                    // in, so it is the primary one. The list refreshes itself
                    // every two seconds, which makes Refresh a fallback, and
                    // "Restart adb" is pointless while adb was never found.
                    if ui
                        .button(t(locale, Msg::AddDevice))
                        .icon(IconName::Plus)
                        .small()
                        .primary()
                        .clicked()
                    {
                        pairing::open(ui, state);
                    }
                    if ui
                        .button(t(locale, Msg::RefreshDevices))
                        .icon(IconName::Refresh)
                        .small()
                        .outline()
                        .loading(state.refresh_in_flight(now))
                        .clicked()
                        && let Some(command) = state.request_refresh(now)
                    {
                        commands.push(command);
                    }
                    if state.tools.adb_found() {
                        widgets::restart_adb_button(ui, state, commands);
                    }
                    if !state.tools.ready
                        && ui
                            .button(t(locale, Msg::OpenSettings))
                            .small()
                            .ghost()
                            .clicked()
                    {
                        state.route = Route::Settings;
                    }
                });
        });
}

pub fn page(ui: &mut Ui<'_>, state: &mut DeskState, commands: &mut Vec<Command>, now: Instant) {
    let theme = ui.theme();
    let locale = state.settings.locale;

    let Some(key) = state.selected.clone() else {
        empty_state(ui, state, commands, now);
        return;
    };
    // A small clone per frame keeps the header readable while the draft below
    // is borrowed mutably; names and serials are short.
    let Some(device) = state.device(&key).cloned() else {
        empty_state(ui, state, commands, now);
        return;
    };
    let status = device.status();
    let (status_color, status_msg) = widgets::status_look(status, &theme);

    // --- Header: name, identity line, status, live clock -------------------
    //
    // The left block takes the free width so the clock keeps its place at the
    // right edge; both text lines truncate instead of pushing the clock out.
    ui.row().w_fill().items_start().gap(16).children(|ui| {
        ui.column().w_fill().gap(3).children(|ui| {
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                ui.heading(&device.name).truncate();
                // Ready is the rail row's job; repeating it here only crowded
                // the name. Every other state keeps its badge.
                if status != DeviceStatus::Ready {
                    ui.badge(t(locale, status_msg))
                        .tone(widgets::status_tone(status));
                }
            });
            let android = match device.android.starts_with("Android") {
                true => device.android.clone(),
                false => format!("Android {}", device.android),
            };
            ui.row().w_fill().gap(6).items_center().children(|ui| {
                ui.text(format!(
                    "{} · {} · {}",
                    device.manufacturer,
                    android,
                    device.connection.label()
                ))
                .text_sm()
                .muted()
                .selectable()
                .truncate();
                ui.text(t(locale, Msg::Serial)).text_sm().muted();
                ui.text(&device.serial)
                    .mono()
                    .text_sm()
                    .muted()
                    .selectable()
                    .truncate();
            });
        });
        // The elapsed clock only exists while a session runs; a
        // `--:--:--` placeholder when idle is noise.
        if let Some(elapsed) = device.elapsed(now) {
            ui.column().items_end().gap(1).children(|ui| {
                ui.text(format_hms(elapsed))
                    .mono()
                    .text_size(19)
                    .text_color(status_color)
                    .tabular_nums(true);
                ui.text(t(locale, Msg::Session)).text_sm().muted();
            });
        }
    });

    if let Some(message) = device.failure() {
        ui.alert(message)
            .title(t(locale, Msg::StatusFailed))
            .icon(IconName::Error)
            .danger();
        ui.row().w_fill().gap(8).items_center().children(|ui| {
            if ui
                .button(t(locale, Msg::ViewLogs))
                .icon(IconName::Info)
                .small()
                .outline()
                .clicked()
            {
                state.console_open = true;
            }
            widgets::restart_adb_button(ui, state, commands);
            // Nothing is left to stop or retry: the row reads as ready again
            // instead of staying red until the next start.
            if ui.button(t(locale, Msg::Dismiss)).small().ghost().clicked() {
                state.dismiss_failure(&key);
            }
        });
    }

    // --- Action bar: stop/start, record, screenshot, more ------------------
    ui.row()
        .w_fill()
        .gap(8)
        .p(8)
        .items_center()
        .bg(theme.surface)
        .border(1, theme.border)
        .rounded_md()
        .children(|ui| {
            if device.can_stop() {
                if ui
                    .button(t(locale, Msg::Stop))
                    .icon(IconName::Stop)
                    .danger()
                    .outline()
                    .clicked()
                    && let Some(command) = state.request_stop(&key, now)
                {
                    commands.push(command);
                }
            } else if device.can_start() && state.tools.ready {
                // The label says what this mode launches, not what the first
                // mode happened to be called (scheme §6 Phase 3).
                if ui
                    .button(state.draft.mode.start_label(locale))
                    .icon(IconName::Play)
                    .primary()
                    .clicked()
                    && let Some(command) = state.request_start(&key, now)
                {
                    commands.push(command);
                }
            } else if device.can_start() {
                // The device is fine, the tools are not: say so beside the
                // button instead of failing after the click.
                ui.button(state.draft.mode.start_label(locale))
                    .icon(IconName::Play)
                    .primary()
                    .disabled(true);
                ui.text(t(locale, Msg::ToolsMissingHint))
                    .text_sm()
                    .muted()
                    .truncate();
                if ui
                    .button(t(locale, Msg::OpenSettings))
                    .small()
                    .outline()
                    .clicked()
                {
                    state.route = Route::Settings;
                }
            } else {
                // Not startable: say why and offer the next step. Only a
                // session in flight may call itself starting or stopping.
                match status {
                    DeviceStatus::Starting => {
                        ui.spinner();
                        ui.text(t(locale, Msg::StatusStarting)).text_sm().muted();
                    }
                    DeviceStatus::Stopping => {
                        ui.spinner();
                        ui.text(t(locale, Msg::StatusStopping)).text_sm().muted();
                    }
                    DeviceStatus::Unauthorized => {
                        ui.text(t(locale, Msg::StatusActionAuthorize))
                            .text_sm()
                            .muted()
                            .truncate();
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
                    }
                    DeviceStatus::Offline => {
                        ui.text(t(locale, Msg::StatusActionReconnect))
                            .text_sm()
                            .muted()
                            .truncate();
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
                        ui.text(t(locale, status_msg)).text_sm().muted();
                    }
                }
            }

            let recording = device.is_recording();
            let recording_pending = state.recording_pending(&key, now);
            let screenshot_pending = state.screenshot_pending(&key, now);
            let record = match recording_pending {
                true => Msg::RecordingRestarting,
                false => match recording {
                    true => Msg::StopRecording,
                    false => Msg::Record,
                },
            };
            // A disabled control owes the reason; an enabled one says what it
            // will do, because a recording toggle restarts the session.
            let record_hint = match recording_pending {
                true => Msg::RecordingRestarting,
                false if state.draft.mode == LaunchMode::Otg => Msg::RecordOtgNone,
                false if !device.is_running() => Msg::RecordNeedsSession,
                false => Msg::RecordRestartsHint,
            };
            let record_disabled =
                recording_pending || !device.is_running() || state.draft.mode == LaunchMode::Otg;
            if ui
                .button(t(locale, record))
                .icon(IconName::Circle)
                .outline()
                .loading(recording_pending)
                .disabled(record_disabled)
                .tooltip(t(locale, record_hint))
                .clicked()
                && let Some(command) = state.request_recording(&key, now)
            {
                commands.push(command);
            }

            let screenshot_hint = match screenshot_pending {
                true => Msg::Screenshot,
                false if !state.tools.adb_found() => Msg::ScreenshotNeedsTools,
                false if device.health != Health::Ready => Msg::ScreenshotNeedsReady,
                false => Msg::Screenshot,
            };
            let screenshot_disabled =
                screenshot_pending || !state.tools.adb_found() || device.health != Health::Ready;
            if ui
                .button(t(locale, Msg::Screenshot))
                .icon(IconName::Camera)
                .outline()
                .loading(screenshot_pending)
                .disabled(screenshot_disabled)
                .tooltip(t(locale, screenshot_hint))
                .clicked()
                && let Some(command) = state.request_screenshot(&key, now)
            {
                commands.push(command);
            }

            ui.spacer();
            let more = ui
                .button(t(locale, Msg::More))
                .icon(IconName::More)
                .ghost()
                .response();
            ui.dropdown_menu(&more).children(|ui| {
                // The draft's command, in every state: a running session has
                // its own copy on the session card.
                if ui.menu_item(t(locale, Msg::CopyCommand)).clicked() {
                    copy_command(ui, locale, &device.serial, &state.draft);
                    commands.push(Command::CopyArgs { key: key.clone() });
                }
                // Hidden rather than greyed out while nothing runs: a menu
                // item that can never be chosen is a dead end.
                if device.is_running() && ui.menu_item(t(locale, Msg::RestartApply)).clicked() {
                    ui.toast(t(locale, Msg::ToastRestarting));
                    commands.push(Command::RestartApply {
                        key: key.clone(),
                        generation: device.generation,
                        draft: state.draft.clone(),
                    });
                }
            });
        });

    // --- Session and launch --------------------------------------------------
    //
    // Wide windows get a side column (what the start will do, tool state and
    // the next step) beside the form; narrow ones stack, as before.
    let wide = ui.window_size().0 >= 1080.0;
    if wide {
        ui.row().w_fill().items_start().gap(14).children(|ui| {
            ui.column().w_fill().gap(14).children(|ui| {
                session_summary(ui, state, commands, locale, &device, &key);
                launch_settings(
                    ui,
                    state,
                    commands,
                    locale,
                    &key,
                    device.health,
                    device.is_live(),
                );
            });
            side_panel(ui, state, locale, &device, &key, true);
        });
    } else {
        session_summary(ui, state, commands, locale, &device, &key);
        launch_settings(
            ui,
            state,
            commands,
            locale,
            &key,
            device.health,
            device.is_live(),
        );
        side_panel(ui, state, locale, &device, &key, false);
    }
}

/// The card of the session the draft froze at start, if one exists.
fn session_summary(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    locale: Locale,
    device: &Device,
    key: &DeviceKey,
) {
    let theme = ui.theme();
    // --- Session summary ---------------------------------------------------
    // Only while a session exists, and only from the draft frozen at start:
    // when idle the card merely repeated the launch settings below.
    if device.session.is_some() {
        let snapshot = device.session_draft.as_ref().unwrap_or(&state.draft);
        ui.column()
            .w_fill()
            .gap(6)
            .p(12)
            .bg(theme.surface)
            .border(1, theme.border)
            .rounded_md()
            .children(|ui| {
                ui.row().w_fill().items_center().children(|ui| {
                    widgets::section(ui, t(locale, Msg::Session));
                    ui.spacer();
                    // This is the frozen session's command; "Copy command" in
                    // the More menu is the draft's, for the next start.
                    if ui
                        .button(t(locale, Msg::CopySessionCommand))
                        .icon(IconName::Copy)
                        .ghost()
                        .clicked()
                    {
                        copy_command(ui, locale, &device.serial, snapshot);

                        commands.push(Command::CopyArgs { key: key.clone() });
                    }
                    // Hidden while nothing runs (a failed session included):
                    // a greyed-out button here had nothing to act on.
                    if device.is_running()
                        && ui
                            .button(t(locale, Msg::RestartApply))
                            .icon(IconName::Refresh)
                            .ghost()
                            .tooltip(t(locale, Msg::RestartApplyHint))
                            .clicked()
                    {
                        ui.toast(t(locale, Msg::ToastRestarting));
                        commands.push(Command::RestartApply {
                            key: key.clone(),
                            generation: device.generation,
                            draft: state.draft.clone(),
                        });
                    }
                });
                widgets::kv(
                    ui,
                    t(locale, Msg::SessionConfig),
                    &snapshot.config_line(locale),
                );
                widgets::kv(
                    ui,
                    t(locale, Msg::SessionAudio),
                    &snapshot.audio_line(locale),
                );
                widgets::kv(
                    ui,
                    t(locale, Msg::SessionBehavior),
                    &snapshot.behavior_line(locale),
                );
            });
    }
}

/// The side column: what a recording writes and where.
///
/// It appears only while something recording-related is worth saying. Every
/// other "why can't I start?" answer already sits beside the button it
/// blocks, and repeating it here made the same sentence appear twice.
fn side_panel(
    ui: &mut Ui<'_>,
    state: &DeskState,
    locale: Locale,
    device: &Device,
    key: &DeviceKey,
    wide: bool,
) {
    let recording = device.is_recording();
    let target_note = state.draft.record && state.draft.mode != LaunchMode::Otg;
    if !recording && !target_note {
        return;
    }
    let theme = ui.theme();
    let panel = ui
        .column()
        .gap(10)
        .p(12)
        .bg(theme.surface)
        .border(1, theme.border)
        .rounded_md();
    let panel = match wide {
        true => panel.w(280),
        false => panel.w_fill(),
    };
    panel.children(|ui| {
        ui.row().w_fill().items_center().gap(6).children(|ui| {
            if recording {
                widgets::dot(ui, 7.0, theme.danger);
            }
            widgets::section(ui, t(locale, Msg::Recording));
        });
        if target_note {
            widgets::note(ui, &state.draft.record_target_note(locale, &key.0));
        }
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
    live: bool,
) {
    if let Some(paths) = ui.file_dialog_result("record-path")
        && let Some(path) = paths.first()
    {
        state.draft.record_path = path.to_string_lossy().into_owned();
    }
    let theme = ui.theme();
    ui.column()
        .w_fill()
        .gap(10)
        .p(12)
        .bg(theme.surface)
        .border(1, theme.border)
        .rounded_md()
        .children(|ui| {
            ui.row().w_fill().items_center().children(|ui| {
                widgets::section(ui, t(locale, Msg::LaunchSettings));
                ui.spacer();
                // Two clicks, like the other destructive controls: a tuned
                // draft cannot be brought back.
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
            if live {
                // The running session keeps the draft it started with; say so
                // where the edits are made, not only in the summary above.
                ui.alert(t(locale, Msg::NextStartHint))
                    .title(t(locale, Msg::NextStep))
                    .icon(IconName::Info)
                    .warning();
            }

            // The session mode decides which rows below apply. Switching it
            // only edits the draft: a running session keeps the arguments it
            // started with, and the summary above stays a snapshot of them.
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

            // Behaviour and recording are set-and-forget for most users:
            // collapsed by default so the picture/audio essentials lead
            // the form (progressive disclosure). The open flags ride on
            // locals because the sections borrow the draft too.
            let mut behavior_open = state.behavior_open;
            ui.collapsible(t(locale, Msg::SessionBehavior))
                .open(&mut behavior_open)
                .children(|ui| {
                    ui.flow().w_fill().gap_x(18).gap_y(4).children(|ui| {
                        ui.checkbox(&mut state.draft.keep_awake, t(locale, Msg::KeepAwake));
                        ui.checkbox(
                            &mut state.draft.turn_screen_off,
                            t(locale, Msg::TurnScreenOff),
                        );
                        ui.checkbox(&mut state.draft.read_only, t(locale, Msg::ReadOnly));
                        ui.checkbox(&mut state.draft.always_on_top, t(locale, Msg::AlwaysOnTop));
                        ui.checkbox(&mut state.draft.fullscreen, t(locale, Msg::Fullscreen));
                    });
                });
            state.behavior_open = behavior_open;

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
