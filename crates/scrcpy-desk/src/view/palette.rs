//! The command palette and app-wide keyboard shortcuts.
//!
//! Ctrl+K opens a small search overlay of navigation and session actions;
//! Ctrl+, jumps to Settings, Ctrl+Shift+D to Diagnostics and F5 refreshes
//! the device list. The overlay is a CPUI dialog so Escape and the scrim
//! dismiss it and the widget underneath does not keep the keyboard.

use std::time::Instant;

use cpui::{CursorIcon, Key, Shortcut, Ui};

use crate::backend::Command;
use crate::i18n::{Locale, Msg, t};
use crate::state::{DeskState, Route};
use crate::view::{chrome, device, pairing};

/// CPUI's key for the command palette dialog.
pub const DIALOG: &str = "command-palette";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Device,
    Advanced,
    Settings,
    Themes,
    Diagnostics,
    AddDevice,
    Refresh,
    Recenter,
    CopyReport,
}

impl Action {
    const ALL: [Action; 9] = [
        Action::Device,
        Action::Advanced,
        Action::Settings,
        Action::Themes,
        Action::Diagnostics,
        Action::AddDevice,
        Action::Refresh,
        Action::Recenter,
        Action::CopyReport,
    ];

    fn label(self, locale: Locale) -> &'static str {
        match self {
            Action::Device => t(locale, Msg::Devices),
            Action::Advanced => t(locale, Msg::AdvancedSettings),
            Action::Settings => t(locale, Msg::Settings),
            Action::Themes => t(locale, Msg::Theme),
            Action::Diagnostics => t(locale, Msg::DiagnosticsConsole),
            Action::AddDevice => t(locale, Msg::AddDevice),
            Action::Refresh => t(locale, Msg::RefreshDevices),
            Action::Recenter => t(locale, Msg::RecenterWindow),
            Action::CopyReport => t(locale, Msg::CopyReport),
        }
    }

    /// Extra words the search matches even when the localized label uses
    /// different terms.
    fn keywords(self) -> &'static str {
        match self {
            Action::Device => "device devices home 设备 主页",
            Action::Advanced => "advanced launch settings 高级 启动 设置",
            Action::Settings => "settings preferences 设置",
            Action::Themes => "theme themes appearance 主题 外观",
            Action::Diagnostics => "diagnostics console logs 诊断 控制台 日志",
            Action::AddDevice => "add pair wifi wireless 添加 配对 无线",
            Action::Refresh => "refresh rescan devices 刷新 重新检测",
            Action::Recenter => "recenter mirror window front 镜像 窗口 居中 眼前",
            Action::CopyReport => "copy report diagnostics 复制 报告",
        }
    }

    fn shortcut(self) -> Option<Shortcut> {
        match self {
            Action::Settings => Some(Shortcut::command(',')),
            Action::Diagnostics => Some(Shortcut::command('d').shift()),
            Action::Refresh => Some(Shortcut::new(Key::F5)),
            _ => None,
        }
    }

    fn enabled(self, state: &DeskState) -> bool {
        match self {
            Action::Recenter => state
                .selected
                .as_ref()
                .and_then(|key| state.device(key))
                .is_some_and(|device| device.is_running()),
            Action::Advanced => state.selected.is_some(),
            _ => true,
        }
    }
}

fn filtered(query: &str, state: &DeskState, locale: Locale) -> Vec<Action> {
    let needle = query.trim().to_lowercase();
    Action::ALL
        .into_iter()
        .filter(|action| action.enabled(state))
        .filter(|action| {
            if needle.is_empty() {
                return true;
            }
            let label = action.label(locale).to_lowercase();
            label.contains(&needle) || action.keywords().contains(&needle)
        })
        .collect()
}

/// Opens the palette with a fresh query and the first row highlighted.
pub fn open(ui: &mut Ui<'_>, state: &mut DeskState) {
    state.palette_open = true;
    state.palette_query.clear();
    state.palette_index = 0;
    ui.open_dialog(DIALOG);
}

/// Handles the global shortcuts before the rest of the frame's widgets can
/// claim them. Does nothing while another modal or the palette is open.
pub fn shortcuts(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    now: Instant,
) {
    let modal = state.palette_open
        || ui.is_dialog_open(pairing::DIALOG)
        || ui.is_dialog_open(chrome::QUIT_DIALOG)
        || ui.is_dialog_open(device::RECORD_DIALOG);
    if modal {
        return;
    }
    if ui.shortcut_pressed(Shortcut::command('k')) {
        open(ui, state);
    } else if ui.shortcut_pressed(Shortcut::command(',')) {
        state.route = Route::Settings;
    } else if ui.shortcut_pressed(Shortcut::command('d').shift()) {
        state.route = Route::Diagnostics;
    } else if ui.shortcut_pressed(Shortcut::new(Key::F5))
        && let Some(command) = state.request_refresh(now)
    {
        commands.push(command);
    }
}

fn run_action(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    now: Instant,
    backend: &'static str,
    action: Action,
) {
    ui.close_dialog(DIALOG);
    state.palette_open = false;
    state.palette_query.clear();
    state.palette_index = 0;
    let locale = state.settings.locale;
    match action {
        Action::Device => state.route = Route::Device,
        Action::Advanced => {
            if state.selected.is_some() {
                state.route = Route::Advanced;
            }
        }
        Action::Settings => state.route = Route::Settings,
        Action::Themes => state.route = Route::Themes,
        Action::Diagnostics => state.route = Route::Diagnostics,
        Action::AddDevice => pairing::open(ui, state),
        Action::Refresh => {
            if let Some(command) = state.request_refresh(now) {
                commands.push(command);
            }
        }
        Action::Recenter => {
            if let Some(key) = state.selected.clone() {
                commands.push(Command::Recenter { key });
            }
        }
        Action::CopyReport => {
            ui.copy_text(state.report(now, backend));
            ui.toast(t(locale, Msg::ToastReportCopied)).success();
            commands.push(Command::CopyReport);
        }
    }
}

/// Declares the palette dialog while it is open.
pub fn render(
    ui: &mut Ui<'_>,
    state: &mut DeskState,
    commands: &mut Vec<Command>,
    now: Instant,
    backend: &'static str,
) {
    if !state.palette_open && !ui.is_dialog_open(DIALOG) {
        return;
    }
    if state.palette_open && !ui.is_dialog_open(DIALOG) {
        ui.open_dialog(DIALOG);
    }
    let locale = state.settings.locale;
    let theme = ui.theme();
    let picked = ui
        .dialog(DIALOG)
        .title(t(locale, Msg::CommandPalette))
        .children(|ui| {
            let down = ui.take_key(Key::Down);
            let up = ui.take_key(Key::Up);
            let enter = ui.take_key(Key::Enter);
            let before = filtered(&state.palette_query, state, locale);
            if !before.is_empty() {
                if down {
                    state.palette_index = (state.palette_index + 1) % before.len();
                }
                if up {
                    state.palette_index = (state.palette_index + before.len() - 1) % before.len();
                }
            }
            let changed = ui
                .text_input(&mut state.palette_query)
                .autofocus()
                .w_fill()
                .placeholder(t(locale, Msg::PalettePlaceholder))
                .changed();
            if changed {
                state.palette_index = 0;
            }
            let list = filtered(&state.palette_query, state, locale);
            if list.is_empty() {
                ui.text(t(locale, Msg::PaletteEmpty)).text_sm().muted();
                return None;
            }
            if state.palette_index >= list.len() {
                state.palette_index = list.len() - 1;
            }
            let clear = cpui::Color::hex(0x000000).alpha(0.0);
            let mut chosen = None;
            ui.scroll().w_fill().max_h(300.0).gap(2).children(|ui| {
                for (index, action) in list.iter().enumerate() {
                    let selected = index == state.palette_index;
                    let hint = action
                        .shortcut()
                        .map(|shortcut| shortcut.to_string())
                        .unwrap_or_default();
                    let (_, response) = ui
                        .row()
                        .w_fill()
                        .items_center()
                        .gap(8)
                        .px(8)
                        .py(6)
                        .rounded(6.0)
                        .bg(if selected { theme.muted } else { clear })
                        .hover(|style| style.bg(theme.muted))
                        .children_with_response(|ui| {
                            ui.text(action.label(locale)).text_sm();
                            ui.spacer();
                            if !hint.is_empty() {
                                ui.text(hint).mono().text_sm().muted();
                            }
                        });
                    if response.hovered() {
                        ui.set_cursor(CursorIcon::Pointer);
                        state.palette_index = index;
                    }
                    if response.clicked() {
                        chosen = Some(*action);
                    }
                }
            });
            if enter && chosen.is_none() {
                chosen = list.get(state.palette_index).copied();
            }
            chosen
        });
    if let Some(Some(action)) = picked {
        run_action(ui, state, commands, now, backend, action);
    } else if picked.is_none() && !ui.is_dialog_open(DIALOG) && state.palette_open {
        state.palette_open = false;
        state.palette_query.clear();
        state.palette_index = 0;
    }
}
