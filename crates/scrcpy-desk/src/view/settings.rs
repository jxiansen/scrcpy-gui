//! The Settings route: appearance, language, system integration, tool paths
//! and the recording folder.

use cpui::Ui;

use crate::backend::Command;
use crate::i18n::{Msg, t};
use crate::state::{CloseBehavior, DeskState};
use crate::view::widgets;

pub fn page(ui: &mut Ui<'_>, state: &mut DeskState, _commands: &mut Vec<Command>) {
    let theme = ui.theme();
    let locale = state.settings.locale;

    if let Some(paths) = ui.file_dialog_result("settings-scrcpy")
        && let Some(path) = paths.first()
    {
        state.settings.scrcpy_path = path.to_string_lossy().into_owned();
    }
    if let Some(paths) = ui.file_dialog_result("settings-adb")
        && let Some(path) = paths.first()
    {
        state.settings.adb_path = path.to_string_lossy().into_owned();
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
                ui.form().children(|ui| {
                    ui.field(t(locale, Msg::ScrcpyPath)).children(|ui| {
                        ui.row().w_fill().gap(8).children(|ui| {
                            ui.text_input(&mut state.settings.scrcpy_path)
                                .mono()
                                .small()
                                .w(400);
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
                            ui.text_input(&mut state.settings.adb_path)
                                .mono()
                                .small()
                                .w(400);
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
            });
    });
}
