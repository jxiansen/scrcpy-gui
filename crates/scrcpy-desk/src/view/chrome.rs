//! Window chrome: the quiet brand bar, the device sidebar, the console
//! card and the window-close confirmation.

use std::time::Instant;

use cpui::accesskit::Role;
use cpui::{Color, CursorIcon, IconName, Key, Rect, Scrollbar, Shortcut, Theme, Ui};

use crate::backend::Command;
use crate::i18n::{Locale, Msg, t};
use crate::state::{DeskState, DeviceKey, LogFilter, LogLevel, Route, WirelessLink, format_mmss};
use crate::view::{pairing, palette, widgets};

/// Width of the device sidebar in logical pixels.
pub const SIDEBAR_WIDTH: f32 = 196.0;

/// Status dot colour for a saved wireless endpoint.
pub(super) fn link_color(link: WirelessLink, theme: &Theme) -> Color {
    match link {
        WirelessLink::Connected => theme.success,
        WirelessLink::Connecting | WirelessLink::Reconnecting { .. } => theme.warning,
        WirelessLink::Disconnected => theme.danger,
        WirelessLink::Unknown => theme.muted_foreground,
    }
}

/// The window's quiet top bar: the app mark and name on the left, then the
/// command-palette and window buttons on the right. Appearance, language and
/// adding devices live where their actions belong, not here.
pub fn top_bar(ui: &mut Ui<'_>, state: &mut DeskState) {
    let theme = ui.theme();
    let locale = state.settings.locale;
    let native_title_bar = state.settings.native_title_bar;
    let accent = theme.accent;
    let bar = ui
        .row()
        .w_fill()
        .h(40)
        .px(12)
        .gap(8)
        .items_center()
        .bg(theme.surface);
    let bar = if native_title_bar {
        bar
    } else {
        bar.drag_window()
    };
    bar.children(|ui| {
        ui.canvas(18.0, 18.0).paint(move |p| {
            p.rounded(Rect::new(0.0, 0.0, 18.0, 18.0), 5.0, accent);
            p.icon(
                IconName::Smartphone,
                Rect::new(3.5, 4.0, 11.0, 11.0),
                Color::hex(0xffffff),
            );
        });
        ui.text("Scrcpy Desk").font_semibold();
        ui.spacer();
        let palette_hint = format!(
            "{} ({})",
            t(locale, Msg::CommandPalette),
            Shortcut::command('k')
        );
        if ui
            .button(t(locale, Msg::CommandPalette))
            .icon(IconName::Search)
            .icon_only()
            .small()
            .ghost()
            .tooltip(palette_hint)
            .clicked()
        {
            palette::open(ui, state);
        }
        if !native_title_bar {
            window_controls(ui, locale);
        }
    });
    widgets::rule(ui, theme.border);
}

/// The window buttons of the app's own title bar.
fn window_controls(ui: &mut Ui<'_>, locale: Locale) {
    if widgets::icon_button(ui, IconName::Minus, t(locale, Msg::WindowMinimize)) {
        ui.minimize_window();
    }
    let maximized = ui.window_maximized();
    let (icon, label) = match maximized {
        true => (IconName::WindowRestore, t(locale, Msg::WindowRestore)),
        false => (IconName::WindowMaximize, t(locale, Msg::WindowMaximize)),
    };
    let maximize = ui
        .button(label)
        .icon(icon)
        .icon_only()
        .ghost()
        .tooltip(label)
        .maximize_button();
    if maximize.clicked() {
        ui.set_window_maximized(!maximized);
    }
    if close_button(ui, t(locale, Msg::WindowClose)) {
        ui.request_close();
    }
}

/// The close button of the app's title bar: destructive red on hover.
fn close_button(ui: &mut Ui<'_>, label: &'static str) -> bool {
    let theme = ui.theme();
    let size = theme.control_height;
    let response = ui
        .canvas(size, size)
        .keys(&[Key::Enter, Key::Space])
        .aria_role(Role::Button)
        .aria_label(label)
        .rounded(theme.radius)
        .paint(|p| {
            let state = p.response();
            let (radius, danger, danger_active, danger_foreground, foreground) = {
                let theme = p.theme();
                (
                    theme.radius,
                    theme.danger,
                    theme.danger_active,
                    theme.danger_foreground,
                    theme.foreground,
                )
            };
            let (w, h) = p.size();
            let hot = state.hovered() || state.pressed();
            if hot {
                let background = if state.pressed() {
                    danger_active
                } else {
                    danger
                };
                p.rounded(Rect::new(0.0, 0.0, w, h), radius, background);
            }
            let color = if hot { danger_foreground } else { foreground };
            let icon = 16.0;
            p.icon(
                IconName::Close,
                Rect::new((w - icon) / 2.0, (h - icon) / 2.0, icon, icon),
                color,
            );
        });
    ui.tooltip(&response, label);
    if response.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    response.clicked()
        || ui.key_pressed_on(&response, Key::Enter)
        || ui.key_pressed_on(&response, Key::Space)
}

/// The device sidebar: the small list of things the user has, the "+" entry
/// that brings another one in, saved wireless endpoints (only when there are
/// some) and one way into Settings at the bottom.
pub fn sidebar(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    now: Instant,
    picks: &mut Vec<DeviceKey>,
) {
    let theme = ui.theme();
    let locale = state.settings.locale;
    let mut connect: Option<String> = None;
    let mut disconnect: Option<String> = None;
    let mut refresh = false;
    let mut opening = false;
    let refreshing = state.refresh_in_flight(now);
    let mut forget: Option<String> = None;
    let mut toggle: Option<String> = None;
    {
        let DeskState {
            devices,
            selected,
            wireless,
            wireless_links,
            forget_confirm,
            route,
            ..
        } = state;
        ui.column()
            .w(SIDEBAR_WIDTH)
            .h_fill()
            .bg(theme.surface)
            .p(8)
            .gap(4)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .items_center()
                    .px(4)
                    .py(4)
                    .gap(4)
                    .children(|ui| {
                        ui.text(t(locale, Msg::Devices))
                            .text_sm()
                            .font_semibold()
                            .muted();
                        ui.spacer();
                        if ui
                            .button(t(locale, Msg::RefreshDevices))
                            .icon(IconName::Refresh)
                            .icon_only()
                            .small()
                            .ghost()
                            .loading(refreshing)
                            .tooltip(t(locale, Msg::RefreshDevices))
                            .clicked()
                        {
                            refresh = true;
                        }
                        if ui
                            .button(t(locale, Msg::AddDevice))
                            .icon(IconName::Plus)
                            .icon_only()
                            .small()
                            .ghost()
                            .tooltip(t(locale, Msg::AddDevice))
                            .clicked()
                        {
                            opening = true;
                        }
                    });
                let clear = Color::hex(0x000000).alpha(0.0);
                for device in devices.iter() {
                    let is_selected = selected.as_ref() == Some(&device.key);
                    let status = device.status();
                    let (status_color, status_msg) = widgets::status_look(status, &theme);
                    let clicked = ui.key(device.key.clone(), |ui| {
                        let (_, response) = ui
                            .column()
                            .w_fill()
                            .gap(2)
                            .px(8)
                            .py(7)
                            .rounded(theme.radius)
                            .bg(if is_selected { theme.muted } else { clear })
                            .hover(|style| style.bg(theme.muted))
                            .children_with_response(|ui| {
                                ui.row().w_fill().gap(7).items_center().children(|ui| {
                                    widgets::dot(ui, 7.0, status_color);
                                    ui.text(&device.name).font_medium().truncate();
                                    ui.spacer();
                                    if let Some(elapsed) = device.elapsed(now) {
                                        ui.text(format_mmss(elapsed))
                                            .mono()
                                            .text_sm()
                                            .muted()
                                            .tabular_nums(true);
                                    }
                                });
                                ui.row().w_fill().gap(6).items_center().children(|ui| {
                                    ui.text(t(locale, status_msg))
                                        .text_sm()
                                        .text_color(status_color)
                                        .truncate();
                                    if device.is_recording() {
                                        ui.text("REC").text_sm().text_color(theme.danger);
                                    }
                                });
                            });
                        if response.hovered() {
                            ui.set_cursor(CursorIcon::Pointer);
                        }
                        response.clicked()
                    });
                    if clicked {
                        picks.push(device.key.clone());
                    }
                }

                if !wireless.is_empty() {
                    widgets::rule(ui, theme.border);
                    ui.text(t(locale, Msg::Wireless))
                        .text_sm()
                        .font_semibold()
                        .muted();
                    ui.scroll().w_fill().max_h(170.0).gap(4).children(|ui| {
                        for endpoint in wireless.iter() {
                            let link = wireless_links
                                .get(&endpoint.endpoint)
                                .copied()
                                .unwrap_or_default();
                            let color = link_color(link, &theme);
                            let connected = link == WirelessLink::Connected;
                            let busy_link = matches!(
                                link,
                                WirelessLink::Connecting | WirelessLink::Reconnecting { .. }
                            );
                            let pending_forget =
                                forget_confirm.as_deref() == Some(endpoint.endpoint.as_str());
                            let mut auto = endpoint.auto_reconnect;
                            ui.column()
                                .w_fill()
                                .gap(3)
                                .px(6)
                                .py(5)
                                .rounded(theme.radius)
                                .bg(if pending_forget { theme.muted } else { clear })
                                .children(|ui| {
                                    ui.row().w_fill().items_center().gap(5).children(|ui| {
                                        widgets::dot(ui, 6.0, color);
                                        ui.text(endpoint.shown_endpoint())
                                            .mono()
                                            .text_size(11.0)
                                            .truncate();
                                    });
                                    ui.row().w_fill().items_center().gap(4).children(|ui| {
                                        ui.text(link.label(locale))
                                            .text_size(10.0)
                                            .text_color(color)
                                            .truncate();
                                        if connected {
                                            if ui
                                                .button(t(locale, Msg::Disconnect))
                                                .small()
                                                .ghost()
                                                .clicked()
                                            {
                                                disconnect = Some(endpoint.endpoint.clone());
                                            }
                                        } else if ui
                                            .button(t(locale, Msg::Connect))
                                            .small()
                                            .ghost()
                                            .disabled(busy_link)
                                            .clicked()
                                        {
                                            connect = Some(endpoint.endpoint.clone());
                                        }
                                        ui.spacer();
                                        let auto_switch = ui
                                            .switch(&mut auto, "")
                                            .tooltip(t(locale, Msg::AutoReconnect))
                                            .aria_label(t(locale, Msg::AutoReconnect));
                                        if auto_switch.changed() {
                                            toggle = Some(endpoint.endpoint.clone());
                                        }
                                        if !pending_forget
                                            && ui
                                                .button(t(locale, Msg::WirelessForget))
                                                .icon(IconName::Trash)
                                                .icon_only()
                                                .small()
                                                .ghost()
                                                .tooltip(t(locale, Msg::WirelessForget))
                                                .clicked()
                                        {
                                            *forget_confirm = Some(endpoint.endpoint.clone());
                                        }
                                    });
                                    if pending_forget {
                                        ui.text(t(locale, Msg::ForgetConfirm))
                                            .text_sm()
                                            .font_bold()
                                            .text_color(theme.danger);
                                        ui.row().w_fill().gap(6).items_center().children(|ui| {
                                            if ui
                                                .button(t(locale, Msg::WirelessForget))
                                                .small()
                                                .danger()
                                                .clicked()
                                            {
                                                forget = Some(endpoint.endpoint.clone());
                                            }
                                            if ui
                                                .button(t(locale, Msg::PairCancel))
                                                .small()
                                                .ghost()
                                                .clicked()
                                            {
                                                *forget_confirm = None;
                                            }
                                        });
                                    }
                                });
                        }
                    });
                }

                ui.spacer();
                widgets::rule(ui, theme.border);
                ui.sidebar_item(&mut *route, Route::Settings, t(locale, Msg::Settings))
                    .icon(IconName::Gear);
            });
    }

    if opening {
        pairing::open(ui, state);
    }
    if refresh && let Some(command) = state.request_refresh(now) {
        commands.push(command);
    }
    if let Some(endpoint) = disconnect
        && let Some(command) = state.request_wireless_disconnect(&endpoint)
    {
        commands.push(command);
    }
    if let Some(endpoint) = toggle {
        state.toggle_wireless_reconnect(&endpoint);
    }
    if let Some(endpoint) = forget {
        commands.push(Command::WirelessDisconnect {
            endpoint: endpoint.clone(),
        });
        state.forget_wireless(&endpoint);
    }
    if let Some(endpoint) = connect
        && let Some(command) = state.request_wireless_connect(&endpoint)
    {
        commands.push(command);
    }
}

/// The console card inside Diagnostics: level filter, search, follow, copy,
/// clear and the log lines. No longer occupies the main device screen.
pub fn console_section(ui: &mut Ui<'_>, state: &mut DeskState, commands: &mut Vec<Command>) {
    let theme = ui.theme();
    let locale = state.settings.locale;
    ui.column()
        .w_fill()
        .gap(8)
        .p(12)
        .bg(theme.surface)
        .border(1, theme.border)
        .rounded_md()
        .children(|ui| {
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.text(t(locale, Msg::Console)).font_semibold();
                let filters = [
                    (LogFilter::All, t(locale, Msg::AllLevels)),
                    (LogFilter::Debug, "DEBUG"),
                    (LogFilter::Info, "INFO"),
                    (LogFilter::Warn, "WARN"),
                    (LogFilter::Error, "ERROR"),
                ];
                ui.select(&mut state.console_filter, &filters).small().w(94);
                let show_search = ui.available_width() >= 460.0;
                if show_search {
                    ui.text_input(&mut state.console_query)
                        .small()
                        .placeholder(t(locale, Msg::SearchLogs))
                        .icon(IconName::Search)
                        .w(170);
                }
                ui.checkbox(&mut state.console_follow, t(locale, Msg::Follow));
                ui.spacer();
                if !state.logs.is_empty() {
                    if state.clear_logs_confirm {
                        if ui
                            .button(t(locale, Msg::ClearLogs))
                            .small()
                            .danger()
                            .clicked()
                        {
                            state.clear_logs();
                        }
                        if ui
                            .button(t(locale, Msg::PairCancel))
                            .small()
                            .ghost()
                            .clicked()
                        {
                            state.clear_logs_confirm = false;
                        }
                    } else if ui
                        .button(t(locale, Msg::ClearLogs))
                        .icon(IconName::Trash)
                        .icon_only()
                        .small()
                        .ghost()
                        .tooltip(t(locale, Msg::ClearLogs))
                        .clicked()
                    {
                        state.clear_logs_confirm = true;
                    }
                }
                if ui
                    .button(t(locale, Msg::Copy))
                    .icon(IconName::Copy)
                    .icon_only()
                    .small()
                    .ghost()
                    .tooltip(t(locale, Msg::Copy))
                    .clicked()
                {
                    ui.copy_text(state.console_text());
                    ui.toast(t(locale, Msg::ToastLogCopied)).success();
                }
                if ui
                    .button(t(locale, Msg::OpenLogDirectory))
                    .icon(IconName::FolderOpen)
                    .icon_only()
                    .small()
                    .ghost()
                    .tooltip(t(locale, Msg::OpenLogDirectory))
                    .clicked()
                {
                    commands.push(Command::OpenLogDirectory);
                }
            });
            widgets::rule(ui, theme.border);
            let indices = state.visible_logs();
            if indices.is_empty() {
                let empty = match state.logs.is_empty() {
                    true => Msg::ConsoleNoLogs,
                    false => Msg::ConsoleEmpty,
                };
                widgets::note(ui, t(locale, empty));
                return;
            }
            ui.scroll()
                .w_fill()
                .h(220.0)
                .scrollbar(Scrollbar::Auto)
                .gap(2)
                .children(|ui| {
                    for index in indices {
                        let line = &state.logs[index];
                        let level_color = match line.level {
                            LogLevel::Debug | LogLevel::Info => theme.muted_foreground,
                            LogLevel::Warn => theme.warning,
                            LogLevel::Error => theme.danger,
                        };
                        ui.row()
                            .w_fill()
                            .px(4)
                            .gap(8)
                            .items_center()
                            .children(|ui| {
                                ui.text(&line.at).mono().text_sm().muted().w(58);
                                ui.text(line.level.label())
                                    .mono()
                                    .text_sm()
                                    .text_color(level_color)
                                    .w(42);
                                ui.text(line.source).mono().text_sm().muted().w(50);
                                ui.text(line.text.as_ref()).mono().text_sm().truncate();
                            });
                    }
                });
        });
}

/// CPUI's key for the window-close confirmation.
pub const QUIT_DIALOG: &str = "quit-confirm";

/// The window-close confirmation.
pub fn quit_confirm(ui: &mut Ui<'_>, state: &mut DeskState) {
    let locale = state.settings.locale;
    if state.quit_confirm_open && !ui.is_dialog_open(QUIT_DIALOG) {
        ui.open_dialog(QUIT_DIALOG);
    }
    if !state.quit_confirm_open && ui.is_dialog_open(QUIT_DIALOG) {
        ui.close_dialog(QUIT_DIALOG);
    }
    let shown = ui
        .dialog(QUIT_DIALOG)
        .title(t(locale, Msg::QuitConfirmTitle))
        .children(|ui| {
            widgets::note(ui, t(locale, Msg::CloseStopsSessions));
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.spacer();
                if ui
                    .button(t(locale, Msg::PairCancel))
                    .small()
                    .outline()
                    .clicked()
                {
                    ui.close_dialog(QUIT_DIALOG);
                }
                if ui
                    .button(t(locale, Msg::QuitConfirmStop))
                    .small()
                    .danger()
                    .clicked()
                {
                    state.quit_confirmed = true;
                    ui.close_dialog(QUIT_DIALOG);
                    ui.request_close();
                }
            });
        });
    if shown.is_none() && !ui.is_dialog_open(QUIT_DIALOG) {
        state.quit_confirm_open = false;
    }
}
