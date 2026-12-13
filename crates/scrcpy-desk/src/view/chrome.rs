//! Window chrome: top bar, device rail, console and status bar.

use std::time::Instant;

use cpui::{Appearance, Color, IconName, Scrollbar, Theme, Ui};

use crate::backend::Command;
use crate::i18n::{self, Locale, Msg, t};
use crate::state::{DeskState, DeviceKey, LogFilter, LogLevel, Route, WirelessLink, format_mmss};
use crate::view::pairing;
use crate::view::widgets;

/// Status dot colour for a saved wireless endpoint.
pub(super) fn link_color(link: WirelessLink, theme: &Theme) -> Color {
    match link {
        WirelessLink::Connected => theme.success,
        WirelessLink::Connecting | WirelessLink::Reconnecting { .. } => theme.warning,
        WirelessLink::Disconnected => theme.danger,
        WirelessLink::Unknown => theme.muted_foreground,
    }
}

/// The window's top bar: appearance and language at the right (global,
/// always visible — not buried in Settings), then the one add entry,
/// which opens the pairing dialog and also covers a manual connect to an
/// already-paired phone. No brand text: the OS window title already
/// carries the app name.
pub fn top_bar(ui: &mut Ui<'_>, state: &mut DeskState, compact: bool) {
    let theme = ui.theme();
    let locale = state.settings.locale;
    ui.column().w_fill().children(|ui| {
        ui.row()
            .w_fill()
            .h(40)
            .px(12)
            .gap(8)
            .items_center()
            .bg(theme.surface)
            .children(|ui| {
                ui.spacer();
                if !compact {
                    ui.text(t(locale, Msg::Appearance)).text_sm().muted();
                }
                let appearance_options = [
                    (Appearance::System, t(locale, Msg::AppearanceSystem)),
                    (Appearance::Light, t(locale, Msg::AppearanceLight)),
                    (Appearance::Dark, t(locale, Msg::AppearanceDark)),
                ];
                if ui
                    .select(&mut state.settings.appearance, &appearance_options)
                    .small()
                    .w(104)
                    .changed()
                {
                    ui.set_appearance(state.settings.appearance);
                }
                if !compact {
                    ui.text(t(locale, Msg::Language)).text_sm().muted();
                }
                ui.select(&mut state.settings.locale, &Locale::ALL)
                    .small()
                    .w(128);
                let add = ui
                    .button(t(locale, Msg::AddDevice))
                    .icon(IconName::Plus)
                    .small();
                let add = match compact {
                    true => add.icon_only().tooltip(t(locale, Msg::AddDevice)),
                    false => add,
                };
                if add.primary().clicked() {
                    pairing::open(ui, state);
                }
            });
        widgets::rule(ui, theme.border);
    });
}

/// Left rail: search, device rows, wireless endpoints, pairing and routes.
///
/// Row activations are pushed into `picks`; `render` applies them after the
/// tree is built (see the borrow note there). Below
/// [`widgets::RAIL_COMPACT_BELOW`] the rail keeps only status dots, icons and
/// tooltips, so the main column keeps a usable width.
pub fn device_rail(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    now: Instant,
    picks: &mut Vec<DeviceKey>,
    compact: bool,
) {
    if compact {
        compact_rail(ui, state, commands, now, picks);
        return;
    }
    let theme = ui.theme();
    let locale = state.settings.locale;
    let mut connect: Option<String> = None;
    let mut disconnect: Option<String> = None;
    let mut refresh = false;
    let refreshing = state.refresh_in_flight(now);
    let mut forget: Option<String> = None;
    let mut toggle: Option<String> = None;
    {
        let DeskState {
            devices,
            device_query,
            selected,
            wireless,
            wireless_links,
            forget_confirm,
            route,
            ..
        } = state;

        ui.column()
            .w(widgets::RAIL_WIDTH)
            .h_fill()
            .bg(theme.surface)
            .p(8)
            .gap(6)
            .children(|ui| {
                ui.row().w_fill().items_center().gap(6).children(|ui| {
                    ui.text(t(locale, Msg::Devices))
                        .text_sm()
                        .font_bold()
                        .muted();
                    ui.spacer();
                    if widgets::icon_button_disabled(
                        ui,
                        IconName::Refresh,
                        t(locale, Msg::RefreshDevices),
                        refreshing,
                    ) {
                        refresh = true;
                    }
                });

                ui.text_input(device_query)
                    .small()
                    .placeholder(t(locale, Msg::SearchDevices))
                    .icon(IconName::Search)
                    .w_fill();

                // The list takes the height its rows need (capped), not the
                // rest of the rail: wireless stays under the devices instead
                // of being pushed to the bottom of a tall window.
                let needle = device_query.trim().to_lowercase();
                let visible = devices
                    .iter()
                    .filter(|device| {
                        needle.is_empty()
                            || device.name.to_lowercase().contains(&needle)
                            || device.serial.to_lowercase().contains(&needle)
                    })
                    .count();
                let list_height = ((visible as f32 * 46.0) + 8.0).clamp(72.0, 340.0);
                let clear = Color::hex(0x000000).alpha(0.0);

                ui.scroll()
                    .w_fill()
                    .h(list_height)
                    .scrollbar(Scrollbar::Auto)
                    .gap(2)
                    .children(|ui| {
                        for device in devices.iter().filter(|device| {
                            needle.is_empty()
                                || device.name.to_lowercase().contains(&needle)
                                || device.serial.to_lowercase().contains(&needle)
                        }) {
                            let is_selected = selected.as_ref() == Some(&device.key);
                            let status = device.status();
                            let (status_color, status_msg) = widgets::status_look(status, &theme);
                            // Keyed by serial so filtering and reordering keep each
                            // row's widget state with the device (scheme §4.1).
                            let clicked = ui.key(device.key.clone(), |ui| {
                                let (_, response) = ui
                                    .row()
                                    .w_fill()
                                    .rounded(theme.radius)
                                    .bg(if is_selected { theme.muted } else { clear })
                                    // A row that lights up under the pointer
                                    // reads as clickable before the first click.
                                    .hover(|style| style.bg(theme.muted))
                                    .children_with_response(|ui| {
                                        // The accent bar carries the selection; the
                                        // tint alone is invisible on a white rail.
                                        ui.column().w(3).h_fill().bg(if is_selected {
                                            theme.accent
                                        } else {
                                            clear
                                        });
                                        ui.column().w_fill().px(8).py(5).gap(2).children(|ui| {
                                            ui.row().w_fill().gap(7).items_center().children(
                                                |ui| {
                                                    widgets::dot(ui, 8.0, status_color);
                                                    ui.text(&device.name).font_medium().truncate();
                                                    ui.spacer();
                                                    if let Some(elapsed) = device.elapsed(now) {
                                                        ui.text(format_mmss(elapsed))
                                                            .mono()
                                                            .text_sm()
                                                            .muted()
                                                            .tabular_nums(true);
                                                    }
                                                },
                                            );
                                            ui.row().w_fill().gap(6).items_center().children(
                                                |ui| {
                                                    ui.text(t(locale, status_msg))
                                                        .text_sm()
                                                        .text_color(status_color)
                                                        .truncate();
                                                    if device.is_recording() {
                                                        ui.text("REC")
                                                            .text_sm()
                                                            .text_color(theme.danger);
                                                    }
                                                },
                                            );
                                        });
                                    });
                                if response.hovered() {
                                    ui.set_cursor(cpui::CursorIcon::Pointer);
                                }
                                response.clicked()
                            });
                            if clicked {
                                picks.push(device.key.clone());
                            }
                        }
                        if visible == 0 {
                            // "Filtered to nothing" is not "no phone found":
                            // the hint differs, or the search lies (the
                            // screenshot bug this wording came from).
                            ui.column().w_fill().p(8).gap(4).children(|ui| {
                                match devices.is_empty() {
                                    true => {
                                        // The main area carries the hint and
                                        // the first-run checklist; the rail
                                        // only says that the list is empty.
                                        ui.text(t(locale, Msg::NoDevices)).text_sm().font_bold();
                                    }
                                    false => {
                                        ui.text(t(locale, Msg::NoMatchingDevices))
                                            .text_sm()
                                            .font_bold();
                                    }
                                }
                            });
                        }
                    });

                widgets::rule(ui, theme.border);
                ui.text(t(locale, Msg::Wireless))
                    .text_sm()
                    .font_bold()
                    .muted();
                if wireless.is_empty() {
                    ui.text(t(locale, Msg::WirelessEmpty)).text_sm().muted();
                }
                ui.scroll().w_fill().max_h(176).gap(4).children(|ui| {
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
                            .gap(4)
                            .px(6)
                            .py(5)
                            .rounded(theme.radius)
                            .bg(if pending_forget {
                                theme.muted
                            } else {
                                Color::hex(0x000000).alpha(0.0)
                            })
                            .children(|ui| {
                                ui.row().w_fill().items_center().gap(6).children(|ui| {
                                    widgets::dot(ui, 7.0, color);
                                    ui.text(endpoint.shown_endpoint())
                                        .mono()
                                        .text_sm()
                                        .truncate();
                                    ui.spacer();
                                    // Named actions, not a bare icon: the row used
                                    // to connect on any click, invisibly.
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
                                });
                                ui.row().w_fill().items_center().gap(6).children(|ui| {
                                    ui.text(link.label(locale))
                                        .text_sm()
                                        .text_color(color)
                                        .truncate();
                                    ui.spacer();
                                    // The label rides on the switch itself,
                                    // so the whole row-end control — text
                                    // included — is the click target.
                                    let auto_switch = ui
                                        .switch(&mut auto, t(locale, Msg::AutoReconnect))
                                        .tooltip(t(locale, Msg::AutoReconnect))
                                        .aria_label(t(locale, Msg::AutoReconnect));
                                    if auto_switch.changed() {
                                        toggle = Some(endpoint.endpoint.clone());
                                    }
                                    if !pending_forget
                                        && widgets::icon_button(
                                            ui,
                                            IconName::Trash,
                                            t(locale, Msg::WirelessForget),
                                        )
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

                ui.spacer();
                widgets::rule(ui, theme.border);
                ui.sidebar_item(&mut *route, Route::Settings, t(locale, Msg::Settings))
                    .icon(IconName::Gear);
                ui.sidebar_item(&mut *route, Route::Diagnostics, t(locale, Msg::Diagnostics))
                    .icon(IconName::Bug);
            });
    }

    // Endpoint actions need the whole state again; the rail's field borrows
    // above end with the block.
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
        // Forget is a disconnect too: `adb disconnect` reaches the supervisor
        // before the next saved-endpoint snapshot drops the row, so the
        // reconnect loop cannot immediately add it back (scheme §3.4).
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

/// The rail at its narrowest: one status dot and one icon button per device,
/// icon-only routes, and a tooltip carrying the name and state that no longer
/// fit beside them.
fn compact_rail(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    now: Instant,
    picks: &mut Vec<DeviceKey>,
) {
    let theme = ui.theme();
    let locale = state.settings.locale;
    let mut refresh = false;
    let mut open_pairing = false;
    let mut connect: Option<String> = None;
    let mut disconnect: Option<String> = None;
    let mut forget: Option<String> = None;
    let refreshing = state.refresh_in_flight(now);
    {
        let DeskState {
            devices,
            selected,
            wireless,
            wireless_links,
            route,
            ..
        } = state;
        let clear = Color::hex(0x000000).alpha(0.0);

        ui.column()
            .w(widgets::RAIL_COMPACT_WIDTH)
            .h_fill()
            .bg(theme.surface)
            .p(6)
            .gap(6)
            .children(|ui| {
                ui.row().w_fill().justify_center().children(|ui| {
                    if widgets::icon_button_disabled(
                        ui,
                        IconName::Refresh,
                        t(locale, Msg::RefreshDevices),
                        refreshing,
                    ) {
                        refresh = true;
                    }
                });

                let list_height = ((devices.len() as f32 * 38.0) + 8.0).clamp(64.0, 300.0);
                ui.scroll()
                    .w_fill()
                    .h(list_height)
                    .scrollbar(Scrollbar::Auto)
                    .gap(2)
                    .children(|ui| {
                        for device in devices.iter() {
                            let is_selected = selected.as_ref() == Some(&device.key);
                            let status = device.status();
                            let (status_color, status_msg) = widgets::status_look(status, &theme);
                            let name = device.name.clone();
                            let recording = device.is_recording();
                            let elapsed = device.elapsed(now).map(format_mmss);
                            let tooltip = match elapsed {
                                Some(elapsed) => {
                                    format!(
                                        "{} · {} · {elapsed}",
                                        device.name,
                                        t(locale, status_msg)
                                    )
                                }
                                None => format!("{} · {}", device.name, t(locale, status_msg)),
                            };
                            // Same key as the wide rail: filtering and reordering keep
                            // each row's widget state with the device (scheme §4.1).
                            let clicked = ui.key(device.key.clone(), |ui| {
                                let (_, response) = ui
                                    .row()
                                    .w_fill()
                                    .justify_center()
                                    .gap(3)
                                    .py(4)
                                    .rounded(theme.radius)
                                    .bg(if is_selected { theme.muted } else { clear })
                                    .hover(|style| style.bg(theme.muted))
                                    .children_with_response(|ui| {
                                        widgets::dot(ui, 7.0, status_color);
                                        let button = ui
                                            .button(name.clone())
                                            .icon(IconName::Smartphone)
                                            .icon_only()
                                            .tooltip(tooltip.as_str());
                                        let button = match is_selected {
                                            true => button.primary(),
                                            false => button.ghost(),
                                        };
                                        let clicked = button.clicked();
                                        if recording {
                                            widgets::dot(ui, 6.0, theme.danger);
                                        }
                                        clicked
                                    });
                                if response.hovered() {
                                    ui.set_cursor(cpui::CursorIcon::Pointer);
                                }
                                response.clicked()
                            });
                            if clicked {
                                picks.push(device.key.clone());
                            }
                        }
                        if devices.is_empty() {
                            ui.row().w_fill().justify_center().py(6).children(|ui| {
                                ui.text(t(locale, Msg::NoDevices))
                                    .text_sm()
                                    .muted()
                                    .truncate();
                            });
                        }
                    });

                widgets::rule(ui, theme.border);
                if !wireless.is_empty() {
                    // The wide rail's endpoint rows do not fit here, so the
                    // saved endpoints move into a menu: connect, disconnect
                    // and forget stay reachable at this width. The
                    // auto-reconnect switch stays in the wide rail.
                    ui.row().w_fill().justify_center().children(|ui| {
                        let anchor = ui
                            .button(t(locale, Msg::Wireless))
                            .icon(IconName::Wifi)
                            .icon_only()
                            .ghost()
                            .tooltip(t(locale, Msg::Wireless))
                            .response();
                        ui.dropdown_menu(&anchor).children(|ui| {
                            for endpoint in wireless.iter() {
                                let link = wireless_links
                                    .get(&endpoint.endpoint)
                                    .copied()
                                    .unwrap_or_default();
                                let connected = link == WirelessLink::Connected;
                                let busy = matches!(
                                    link,
                                    WirelessLink::Connecting | WirelessLink::Reconnecting { .. }
                                );
                                let action = match connected {
                                    true => Msg::Disconnect,
                                    false => Msg::Connect,
                                };
                                let shown = endpoint.shown_endpoint();
                                if ui
                                    .menu_item(format!("{shown} · {}", t(locale, action)))
                                    .disabled(busy)
                                    .clicked()
                                {
                                    match connected {
                                        true => disconnect = Some(endpoint.endpoint.clone()),
                                        false => connect = Some(endpoint.endpoint.clone()),
                                    }
                                }
                                if ui
                                    .menu_item(format!(
                                        "{shown} · {}",
                                        t(locale, Msg::WirelessForget)
                                    ))
                                    .danger()
                                    .clicked()
                                {
                                    forget = Some(endpoint.endpoint.clone());
                                }
                            }
                            ui.menu_separator();
                            if ui.menu_item(t(locale, Msg::AddDevice)).clicked() {
                                open_pairing = true;
                            }
                        });
                    });
                }
                ui.spacer();
                widgets::rule(ui, theme.border);
                ui.row().w_fill().justify_center().children(|ui| {
                    if widgets::rail_button(
                        ui,
                        IconName::Gear,
                        t(locale, Msg::Settings),
                        *route == Route::Settings,
                    ) {
                        *route = Route::Settings;
                    }
                });
                ui.row().w_fill().justify_center().children(|ui| {
                    if widgets::rail_button(
                        ui,
                        IconName::Bug,
                        t(locale, Msg::Diagnostics),
                        *route == Route::Diagnostics,
                    ) {
                        *route = Route::Diagnostics;
                    }
                });
            });
    }
    if refresh && let Some(command) = state.request_refresh(now) {
        commands.push(command);
    }
    if let Some(endpoint) = disconnect
        && let Some(command) = state.request_wireless_disconnect(&endpoint)
    {
        commands.push(command);
    }
    if let Some(endpoint) = connect
        && let Some(command) = state.request_wireless_connect(&endpoint)
    {
        commands.push(command);
    }
    if let Some(endpoint) = forget {
        // Same as the wide rail: disconnect first, then drop the row. The
        // toast's Undo is the way back at this width, where there is no room
        // for an in-place confirmation.
        commands.push(Command::WirelessDisconnect {
            endpoint: endpoint.clone(),
        });
        state.forget_wireless(&endpoint);
    }
    if open_pairing {
        pairing::open(ui, state);
    }
}

/// The console while it is open: a header and a log list that fill the pane
/// the split gives them (scheme §3.2). The split owns the divider above, so
/// the pane's height is whatever the user dragged it to.
pub fn console(ui: &mut Ui<'_>, state: &mut DeskState, commands: &mut Vec<Command>) {
    let theme = ui.theme();
    let locale = state.settings.locale;
    ui.column().w_fill().h_fill().children(|ui| {
        console_header(ui, state, commands);
        widgets::rule(ui, theme.border);
        let indices = state.visible_logs();
        ui.column()
            .w_fill()
            .h_fill()
            .bg(theme.background)
            .pb(6)
            .children(|ui| {
                if indices.is_empty() {
                    ui.column().w_fill().p(12).children(|ui| {
                        let empty = match state.logs.is_empty() {
                            true => Msg::ConsoleNoLogs,
                            false => Msg::ConsoleEmpty,
                        };
                        widgets::note(ui, t(locale, empty));
                    });
                    return;
                }
                let list = ui.list(indices.len()).row_height(20).h_fill();
                let list = match state.console_follow {
                    true => list.stick_to_end(),
                    false => list,
                };
                list.show(|ui, row| {
                    let line = &state.logs[indices[row]];
                    let level_color = match line.level {
                        LogLevel::Debug | LogLevel::Info => theme.muted_foreground,
                        LogLevel::Warn => theme.warning,
                        LogLevel::Error => theme.danger,
                    };
                    ui.row()
                        .w_fill()
                        .px(12)
                        .gap(8)
                        .items_center()
                        .children(|ui| {
                            ui.text(&line.at).mono().text_sm().muted().w(62);
                            ui.text(line.level.label())
                                .mono()
                                .text_sm()
                                .text_color(level_color)
                                .w(46);
                            ui.text(line.source).mono().text_sm().muted().w(54);
                            ui.text(line.text.as_ref()).mono().text_sm().truncate();
                        });
                });
            });
    });
}

/// The console while it is collapsed: the header row only, with the rule that
/// separates it from the main column.
pub fn console_collapsed(ui: &mut Ui<'_>, state: &mut DeskState, commands: &mut Vec<Command>) {
    let theme = ui.theme();
    ui.column().w_fill().children(|ui| {
        widgets::rule(ui, theme.border);
        console_header(ui, state, commands);
    });
}

/// The console's 36 px header: the collapse toggle, the title and — while it
/// is open — the level filter, the log search and the follow switch, with copy
/// and folder at the right edge.
fn console_header(ui: &mut Ui<'_>, state: &mut DeskState, commands: &mut Vec<Command>) {
    let theme = ui.theme();
    let locale = state.settings.locale;
    let open = state.console_open;
    // The log search is the first thing to go when the row would otherwise
    // overflow; the level filter and the two icon actions stay.
    let show_search = ui.available_width() >= 620.0;

    ui.row()
        .w_fill()
        .h(36)
        .px(12)
        .gap(8)
        .items_center()
        .bg(theme.surface)
        .children(|ui| {
            let chevron = match open {
                true => IconName::ChevronDown,
                false => IconName::ChevronUp,
            };
            if widgets::icon_button(ui, chevron, t(locale, Msg::Console)) {
                state.console_open = !open;
            }
            ui.text(t(locale, Msg::Console)).text_sm().font_bold();

            if open {
                let filters = [
                    (LogFilter::All, t(locale, Msg::AllLevels)),
                    (LogFilter::Info, "INFO"),
                    (LogFilter::Warn, "WARN"),
                    (LogFilter::Error, "ERROR"),
                ];
                ui.select(&mut state.console_filter, &filters).small().w(92);
                if show_search {
                    ui.text_input(&mut state.console_query)
                        .small()
                        .placeholder(t(locale, Msg::SearchLogs))
                        .icon(IconName::Search)
                        .w(170);
                }
                ui.checkbox(&mut state.console_follow, t(locale, Msg::Follow));
            }
            ui.spacer();
            // Only while the log is in view: a solid red button on every
            // page, folded console included, was the loudest thing on screen.
            if open && !state.logs.is_empty() {
                // Clearing is two clicks: the trash turns into its own
                // danger confirmation (with a cancel), never a bare
                // one-click wipe next to Copy.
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
                } else if widgets::icon_button_danger(
                    ui,
                    IconName::Trash,
                    t(locale, Msg::ClearLogs),
                ) {
                    state.clear_logs_confirm = true;
                }
            }
            if widgets::icon_button(ui, IconName::Copy, t(locale, Msg::Copy)) {
                ui.copy_text(state.console_text());
                ui.toast(t(locale, Msg::ToastLogCopied)).success();
            }
            if widgets::icon_button(ui, IconName::FolderOpen, t(locale, Msg::OpenLogDirectory)) {
                commands.push(Command::OpenLogDirectory);
            }
        });
}

/// The 26 px status bar: the single home of tool status/versions and
/// device/session counts. App version and backend name live in
/// Diagnostics; repeating them here crowded out the counts.
pub fn status_bar(ui: &mut Ui<'_>, state: &DeskState, _backend: &'static str) {
    let theme = ui.theme();
    let locale = state.settings.locale;
    let (tool_color, tool_msg) = match state.tools.ready {
        true => (theme.success, Msg::ToolsReady),
        false => (theme.danger, Msg::ToolsMissing),
    };
    // Tool versions hide on narrow widths so the counts stay on screen.
    let show_details = ui.available_width() >= 760.0;

    ui.column().w_fill().children(|ui| {
        widgets::rule(ui, theme.border);
        ui.row()
            .w_fill()
            .h(26)
            .px(12)
            .gap(8)
            .items_center()
            .bg(theme.surface)
            .children(|ui| {
                match &state.tools_download {
                    // A first-run download is the longest wait in the app;
                    // the status bar is always visible, so the progress
                    // lives here instead of only in the console log.
                    Some(text) => {
                        ui.spinner();
                        ui.text(format!("{}: {}", t(locale, Msg::DownloadingTools), text))
                            .text_sm()
                            .truncate();
                    }
                    None => {
                        widgets::dot(ui, 7.0, tool_color);
                        ui.text(t(locale, tool_msg)).text_sm().truncate();
                    }
                }
                if show_details && state.tools.ready {
                    ui.text(format!(
                        "scrcpy {} · adb {}",
                        state.tools.scrcpy, state.tools.adb
                    ))
                    .text_sm()
                    .muted()
                    .truncate();
                }
                ui.spacer();
                ui.text(format!(
                    "{} · {}",
                    i18n::devices_count(locale, state.devices.len()),
                    i18n::sessions_count(locale, state.running_count())
                ))
                .text_sm()
                .muted()
                .truncate();
                // Backend name, app version and background-task counts live
                // in Diagnostics / the console log instead of repeating here.
            });
    });
}

/// CPUI's key for the window-close confirmation.
pub const QUIT_DIALOG: &str = "quit-confirm";

/// The window-close confirmation (scheme §4.4).
///
/// `DeskApp::close_requested` has no `Ui`, so it only raises
/// `quit_confirm_open`; this shows the dialog and reports the choice through
/// `quit_confirmed`, which lets the next close request through. A modal beats
/// a toast here: an accidental double click on the title bar must not stop
/// every running mirror.
pub fn quit_confirm(ui: &mut Ui<'_>, state: &mut DeskState) {
    let locale = state.settings.locale;
    if state.quit_confirm_open && !ui.is_dialog_open(QUIT_DIALOG) {
        ui.open_dialog(QUIT_DIALOG);
    }
    // The last session ended while it was open: nothing left to confirm.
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
                    // The same path as the title bar's close button, now that
                    // the user said yes.
                    ui.request_close();
                }
            });
        });
    if shown.is_none() && !ui.is_dialog_open(QUIT_DIALOG) {
        // Escape, the scrim or a button closed it. A frame that is merely
        // fading in still counts as open, so this only fires on a real close.
        state.quit_confirm_open = false;
    }
}
