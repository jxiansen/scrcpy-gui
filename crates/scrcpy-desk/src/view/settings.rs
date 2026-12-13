//! The Settings route: appearance, language, system integration, tool paths
//! and the recording folder.

use cpui::{IconName, Ui};

use crate::backend::Command;
use crate::i18n::{Msg, t};
use crate::state::{CloseBehavior, DeskState};
use crate::view::widgets;

pub fn page(ui: &mut Ui<'_>, state: &mut DeskState, commands: &mut Vec<Command>) {
    let theme = ui.theme();
    let locale = state.settings.locale;

    if let Some(paths) = ui.file_dialog_result("settings-scrcpy")
        && let Some(path) = paths.first()
    {
        state.settings.scrcpy_path = path.to_string_lossy().into_owned();
        // A picked path applies now, not at the next launch.
        commands.push(Command::RediscoverTools {
            scrcpy_path: state.settings.scrcpy_path.clone(),
            adb_path: state.settings.adb_path.clone(),
        });
    }
    if let Some(paths) = ui.file_dialog_result("settings-adb")
        && let Some(path) = paths.first()
    {
        state.settings.adb_path = path.to_string_lossy().into_owned();
        commands.push(Command::RediscoverTools {
            scrcpy_path: state.settings.scrcpy_path.clone(),
            adb_path: state.settings.adb_path.clone(),
        });
    }
    if let Some(paths) = ui.file_dialog_result("settings-record-dir")
        && let Some(path) = paths.first()
    {
        state.settings.record_dir = path.to_string_lossy().into_owned();
        state.draft.record_path = state.settings.record_dir.clone();
    }

    ui.column().w_fill().max_w(780).gap(14).children(|ui| {
        ui.heading(t(locale, Msg::Settings));
        widgets::note(ui, t(locale, Msg::SettingsHint));
        // Appearance and language are deliberately not here; say where they
        // are, so nobody hunts through Settings for them.
        widgets::note(ui, t(locale, Msg::SettingsTopBarHint));

        ui.column()
            .w_fill()
            .gap(10)
            .p(14)
            .bg(theme.surface)
            .border(1, theme.border)
            .rounded_md()
            .children(|ui| {
                // Appearance and language live in the top bar (always visible).
                widgets::section(ui, t(locale, Msg::SystemIntegration));
                ui.form().children(|ui| {
                    ui.field(t(locale, Msg::CloseBehavior)).children(|ui| {
                        let options = [
                            (CloseBehavior::Quit, t(locale, Msg::CloseBehaviorQuit)),
                            (CloseBehavior::Tray, t(locale, Msg::CloseBehaviorTray)),
                        ];
                        ui.select(&mut state.settings.close_behavior, &options)
                            .w(220);
                    });
                    ui.checkbox(
                        &mut state.settings.hotkey_enabled,
                        t(locale, Msg::GlobalHotkey),
                    );
                });
                widgets::note(ui, t(locale, Msg::GlobalHotkeyHint));

                ui.separator();
                widgets::section(ui, t(locale, Msg::ToolPaths));
                let mut submitted = false;
                ui.form().children(|ui| {
                    ui.field(t(locale, Msg::ScrcpyPath)).children(|ui| {
                        ui.row().w_fill().gap(8).children(|ui| {
                            submitted |= ui
                                .text_input(&mut state.settings.scrcpy_path)
                                .mono()
                                .small()
                                .w(400)
                                .response()
                                .submitted();
                            if ui
                                .button(t(locale, Msg::Browse))
                                .small()
                                .outline()
                                .clicked()
                            {
                                ui.show_file_dialog(
                                    "settings-scrcpy",
                                    cpui::FileDialog::open_file()
                                        .filter(t(locale, Msg::ScrcpyPath), &["exe"]),
                                );
                            }
                        });
                    });
                    ui.field(t(locale, Msg::AdbPath)).children(|ui| {
                        ui.row().w_fill().gap(8).children(|ui| {
                            submitted |= ui
                                .text_input(&mut state.settings.adb_path)
                                .mono()
                                .small()
                                .w(400)
                                .response()
                                .submitted();
                            if ui
                                .button(t(locale, Msg::Browse))
                                .small()
                                .outline()
                                .clicked()
                            {
                                ui.show_file_dialog(
                                    "settings-adb",
                                    cpui::FileDialog::open_file()
                                        .filter(t(locale, Msg::AdbPath), &["exe"]),
                                );
                            }
                        });
                    });
                    ui.field(t(locale, Msg::RecordDir)).children(|ui| {
                        ui.row().w_fill().gap(8).children(|ui| {
                            let before = state.settings.record_dir.clone();
                            ui.text_input(&mut state.settings.record_dir)
                                .mono()
                                .small()
                                .w(400);
                            if state.settings.record_dir != before {
                                // The draft is what the next start reads.
                                state.draft.record_path = state.settings.record_dir.clone();
                            }
                            if ui
                                .button(t(locale, Msg::Browse))
                                .small()
                                .outline()
                                .clicked()
                            {
                                ui.show_file_dialog(
                                    "settings-record-dir",
                                    cpui::FileDialog::open_folder(),
                                );
                            }
                        });
                    });
                });
                widgets::note(ui, t(locale, Msg::ToolPathsApplyHint));
                if submitted {
                    // Enter in a path field applies it, like the button below.
                    commands.push(Command::RediscoverTools {
                        scrcpy_path: state.settings.scrcpy_path.clone(),
                        adb_path: state.settings.adb_path.clone(),
                    });
                }
                widgets::note(ui, t(locale, Msg::RecordDirSyncHint));

                // What is actually in force right now, and the button
                // that re-points the live supervisor at the fields above
                // (typed paths included) — the status line proves the
                // change landed instead of making the user relaunch.
                ui.row().w_fill().items_center().gap(8).children(|ui| {
                    widgets::dot(
                        ui,
                        7.0,
                        match state.tools.ready {
                            true => theme.success,
                            false => theme.danger,
                        },
                    );
                    ui.text(format!(
                        "scrcpy {} · adb {}",
                        state.tools.scrcpy, state.tools.adb
                    ))
                    .mono()
                    .text_sm()
                    .truncate();
                    ui.text(t(
                        locale,
                        match state.tools.ready {
                            true => Msg::ToolsReady,
                            false => Msg::ToolsMissing,
                        },
                    ))
                    .text_sm()
                    .font_medium();
                    ui.spacer();
                    if ui
                        .button(t(locale, Msg::RediscoverTools))
                        .icon(IconName::Refresh)
                        .small()
                        .outline()
                        .clicked()
                    {
                        commands.push(Command::RediscoverTools {
                            scrcpy_path: state.settings.scrcpy_path.clone(),
                            adb_path: state.settings.adb_path.clone(),
                        });
                    }
                });
                if !state.tools.ready {
                    widgets::note(ui, t(locale, Msg::ToolsMissingHint));
                }
            });
    });
}
