//! Small shared pieces: status dots, key/value rows, labeled controls.

use cpui::{Color, IconName, Rect, Theme, Tone, Ui};

use crate::backend::Command;
use crate::i18n::{Msg, t};
use crate::state::{DeskState, DeviceStatus};

/// The left rail width, in logical pixels.
pub const RAIL_WIDTH: f32 = 252.0;

/// The icon-only rail used when the window is too narrow for the full rail.
pub const RAIL_COMPACT_WIDTH: f32 = 64.0;

/// Below this window width the rail collapses, so the form keeps its room.
///
/// 252 + 40 padding + a usable main column does not fit next to the three
/// 140 px selects below roughly 1000 logical pixels (scheme §3.2).
pub const RAIL_COMPACT_BELOW: f32 = 1000.0;

/// A 1 px horizontal rule.
pub fn rule(ui: &mut Ui<'_>, color: Color) {
    ui.column().w_fill().h(1).bg(color);
}

/// A filled status dot, the shape side of "color + text + shape".
pub fn dot(ui: &mut Ui<'_>, size: f32, color: Color) {
    ui.canvas(size, size).paint(move |painter| {
        painter.rounded(Rect::new(0.0, 0.0, size, size), size * 0.5, color);
    });
}

/// Icon-only button with the text as accessible name and a tooltip.
///
/// Default size, not `small`: a 22 px square is a small target for the
/// pointer, and these sit next to other controls.
pub fn icon_button(ui: &mut Ui<'_>, icon: IconName, label: &'static str) -> bool {
    ui.button(label)
        .icon(icon)
        .icon_only()
        .ghost()
        .tooltip(label)
        .clicked()
}

/// Icon-only button that shows a spinner instead of its icon while `busy`
/// (a refresh already in flight); the tooltip still explains it.
pub fn icon_button_disabled(
    ui: &mut Ui<'_>,
    icon: IconName,
    label: &'static str,
    busy: bool,
) -> bool {
    ui.button(label)
        .icon(icon)
        .icon_only()
        .ghost()
        .loading(busy)
        .tooltip(label)
        .clicked()
}

/// Icon-only destructive button: danger tone, so a trash can that
/// *deletes* never wears the same neutral face as copy and folder.
pub fn icon_button_danger(ui: &mut Ui<'_>, icon: IconName, label: &'static str) -> bool {
    ui.button(label)
        .icon(icon)
        .icon_only()
        .danger()
        .tooltip(label)
        .clicked()
}

/// Icon-only button that shows the current route, for the compact rail.
pub fn rail_button(ui: &mut Ui<'_>, icon: IconName, label: &'static str, active: bool) -> bool {
    let button = ui.button(label).icon(icon).icon_only().tooltip(label);
    let button = match active {
        true => button.primary(),
        false => button.ghost(),
    };
    button.clicked()
}

/// The shared "Restart ADB" button. Restarting kills the shared adb
/// server, so while sessions run the first click only arms the
/// confirmation (danger tone, confirm label) and the second executes;
/// with nothing running it fires immediately.
pub fn restart_adb_button(ui: &mut Ui<'_>, state: &mut DeskState, commands: &mut Vec<Command>) {
    let locale = state.settings.locale;
    let label = match state.restart_adb_confirm {
        true => Msg::ConfirmRestartAdb,
        false => Msg::RestartAdb,
    };
    let button = ui.button(t(locale, label)).icon(IconName::Refresh).small();
    let button = match state.restart_adb_confirm {
        true => button.danger(),
        false => button.outline(),
    };
    if button.clicked()
        && let Some(command) = state.request_restart_adb()
    {
        commands.push(command);
    }
}

/// The color and text of a device status badge.
pub fn status_look(status: DeviceStatus, theme: &Theme) -> (Color, Msg) {
    match status {
        DeviceStatus::Running => (theme.success, Msg::StatusRunning),
        DeviceStatus::Starting => (theme.warning, Msg::StatusStarting),
        DeviceStatus::Stopping => (theme.warning, Msg::StatusStopping),
        DeviceStatus::Ready => (theme.muted_foreground, Msg::StatusReady),
        DeviceStatus::Unauthorized => (theme.warning, Msg::StatusUnauthorized),
        DeviceStatus::Offline => (theme.muted_foreground, Msg::StatusOffline),
        DeviceStatus::Failed => (theme.danger, Msg::StatusFailed),
    }
}

/// The badge tone matching [`status_look`].
pub fn status_tone(status: DeviceStatus) -> Tone {
    match status {
        DeviceStatus::Running => Tone::Success,
        DeviceStatus::Starting | DeviceStatus::Stopping | DeviceStatus::Unauthorized => {
            Tone::Warning
        }
        DeviceStatus::Failed => Tone::Danger,
        DeviceStatus::Ready | DeviceStatus::Offline => Tone::Neutral,
    }
}

/// A label / value row for the session summary.
pub fn kv(ui: &mut Ui<'_>, label: &str, value: &str) {
    ui.row().w_fill().gap(10).items_start().children(|ui| {
        ui.text(label).text_sm().muted().w(96);
        ui.text(value).text_sm();
    });
}

/// A small label above a control.
pub fn labeled<'a>(ui: &mut Ui<'a>, label: &str, control: impl FnOnce(&mut Ui<'a>)) {
    ui.column().gap(4).children(|ui| {
        ui.text(label).text_sm().muted();
        control(ui);
    });
}

/// A section heading inside a panel.
pub fn section(ui: &mut Ui<'_>, text: &str) {
    ui.text(text).font_semibold();
}

/// Muted explanation text.
pub fn note(ui: &mut Ui<'_>, text: &str) {
    ui.text(text).text_sm().muted();
}

/// A smaller heading for a group inside a card (the launch form's sections).
pub fn group_heading(ui: &mut Ui<'_>, text: &str) {
    ui.text(text).text_sm().font_bold().muted();
}
