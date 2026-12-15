//! Settings: the few things a user changes after first run. Appearance and
//! language live here too; theme previews moved to their own page.

use cpui::accesskit::Role;
use cpui::{Appearance, Color, CursorIcon, IconName, Key, Painter, Rect, Ui};

use crate::backend::Command;
use crate::i18n::{Locale, Msg, t};
use crate::state::{CloseBehavior, DeskState, Route};
use crate::theme::{Palette, ThemeEntry, themes};
use crate::view::widgets;

pub fn page(ui: &mut Ui<'_>, state: &mut DeskState, commands: &mut Vec<Command>) {
    let theme = ui.theme();
    let locale = state.settings.locale;

    if let Some(paths) = ui.file_dialog_result("settings-scrcpy")
        && let Some(path) = paths.first()
    {
        state.settings.scrcpy_path = path.to_string_lossy().into_owned();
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

    ui.column().w_fill().max_w(680).gap(12).children(|ui| {
        ui.row().w_fill().items_start().children(|ui| {
            ui.column().w_fill().gap(2).children(|ui| {
                ui.heading(t(locale, Msg::Settings));
                widgets::note(ui, t(locale, Msg::SettingsHint));
            });
            ui.row().gap(8).items_center().children(|ui| {
                if ui
                    .button(format!("← {}", t(locale, Msg::Back)))
                    .small()
                    .ghost()
                    .clicked()
                {
                    state.route = Route::Device;
                }
                if ui.button(t(locale, Msg::Done)).small().outline().clicked() {
                    state.route = Route::Device;
                }
            });
        });

        // General: close behaviour, global hotkey and native title bar.
        ui.column()
            .w_fill()
            .gap(8)
            .p(14)
            .bg(theme.surface)
            .border(1, theme.border)
            .rounded_md()
            .children(|ui| {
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
                    ui.checkbox(
                        &mut state.settings.native_title_bar,
                        t(locale, Msg::NativeTitleBar),
                    );
                });
                widgets::note(ui, t(locale, Msg::GlobalHotkeyHint));
                widgets::note(ui, t(locale, Msg::NativeTitleBarHint));
            });

        // Tools: status first, manual paths only when needed.
        ui.column()
            .w_fill()
            .gap(8)
            .p(14)
            .bg(theme.surface)
            .border(1, theme.border)
            .rounded_md()
            .children(|ui| {
                widgets::section(ui, t(locale, Msg::ToolPaths));
                ui.row().w_fill().items_center().gap(8).children(|ui| {
                    widgets::dot(
                        ui,
                        7.0,
                        match state.tools.ready {
                            true => theme.success,
                            false => theme.danger,
                        },
                    );
                    ui.column().gap(1).children(|ui| {
                        ui.text(format!(
                            "scrcpy {} · adb {}",
                            state.tools.scrcpy, state.tools.adb
                        ))
                        .mono()
                        .text_sm();
                        ui.text(t(
                            locale,
                            match state.tools.ready {
                                true => Msg::ToolsReady,
                                false => Msg::ToolsMissing,
                            },
                        ))
                        .text_sm()
                        .muted();
                    });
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
                if let Some(text) = &state.tools_download {
                    widgets::note(ui, text);
                }
                let mut manual_open = state.tools_manual_open || !state.tools.ready;
                ui.collapsible(t(locale, Msg::ManualPaths))
                    .open(&mut manual_open)
                    .children(|ui| {
                        let mut submitted = false;
                        ui.form().children(|ui| {
                            ui.field(t(locale, Msg::ScrcpyPath)).children(|ui| {
                                ui.row().w_fill().gap(8).children(|ui| {
                                    submitted |= ui
                                        .text_input(&mut state.settings.scrcpy_path)
                                        .mono()
                                        .small()
                                        .w(360)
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
                                        .w(360)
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
                                        .w(360);
                                    if state.settings.record_dir != before {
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
                        widgets::note(ui, t(locale, Msg::RecordDirSyncHint));
                        if submitted {
                            commands.push(Command::RediscoverTools {
                                scrcpy_path: state.settings.scrcpy_path.clone(),
                                adb_path: state.settings.adb_path.clone(),
                            });
                        }
                    });
                state.tools_manual_open = manual_open;
            });

        // Appearance and themes: the daily controls first, previews one
        // click away instead of filling the whole Settings screen.
        ui.column()
            .w_fill()
            .gap(8)
            .p(14)
            .bg(theme.surface)
            .border(1, theme.border)
            .rounded_md()
            .children(|ui| {
                widgets::section(ui, t(locale, Msg::AppearanceThemes));
                ui.form().children(|ui| {
                    ui.field(t(locale, Msg::Appearance)).children(|ui| {
                        let options = [
                            (Appearance::System, t(locale, Msg::AppearanceSystem)),
                            (Appearance::Light, t(locale, Msg::AppearanceLight)),
                            (Appearance::Dark, t(locale, Msg::AppearanceDark)),
                        ];
                        if ui
                            .select(&mut state.settings.appearance, &options)
                            .w(180)
                            .changed()
                        {
                            ui.set_appearance(state.settings.appearance);
                        }
                    });
                    ui.field(t(locale, Msg::Language)).children(|ui| {
                        ui.select(&mut state.settings.locale, &Locale::ALL).w(180);
                    });
                });
                let light = themes()
                    .get(false, Some(state.settings.theme.light.as_str()))
                    .name(locale);
                let dark = themes()
                    .get(true, Some(state.settings.theme.dark.as_str()))
                    .name(locale);
                ui.row().w_fill().items_center().gap(8).children(|ui| {
                    ui.text(format!(
                        "{}: {} · {}: {}",
                        t(locale, Msg::ThemeLight),
                        light,
                        t(locale, Msg::ThemeDark),
                        dark
                    ))
                    .text_sm()
                    .muted();
                    ui.spacer();
                    if ui
                        .button(t(locale, Msg::ChangeTheme))
                        .small()
                        .outline()
                        .clicked()
                    {
                        state.route = Route::Themes;
                    }
                });
            });

        ui.row().w_fill().items_center().children(|ui| {
            ui.text(format!("Scrcpy Desk {}", env!("CARGO_PKG_VERSION")))
                .text_sm()
                .muted();
            ui.spacer();
            if ui
                .button(t(locale, Msg::DiagnosticsConsole))
                .small()
                .ghost()
                .clicked()
            {
                state.route = Route::Diagnostics;
            }
        });
    });
}

/// The secondary theme page: the Winc-style preview grid lives here, away
/// from the daily settings.
pub fn themes_page(ui: &mut Ui<'_>, state: &mut DeskState) {
    let locale = state.settings.locale;
    ui.column().w_fill().max_w(720).gap(12).children(|ui| {
        ui.row().w_fill().items_start().children(|ui| {
            ui.column().w_fill().gap(3).children(|ui| {
                if ui
                    .button(format!("← {}", t(locale, Msg::Back)))
                    .small()
                    .ghost()
                    .clicked()
                {
                    state.route = Route::Settings;
                }
                ui.heading(t(locale, Msg::Theme));
                widgets::note(ui, t(locale, Msg::ThemeHint));
            });
            if ui.button(t(locale, Msg::Done)).small().outline().clicked() {
                state.route = Route::Settings;
            }
        });
        theme_grid(ui, state, locale);
    });
}

/// 浅色与深色各一排主题缩略图，像 Winc 的主题网格：每张卡片用目标主题的真实
/// 调色板画一个迷你窗口，选中项带强调色描边，点击即写回并立即应用。
fn theme_grid(ui: &mut Ui<'_>, state: &mut DeskState, locale: Locale) {
    /// Winc's grid: four cards per row, two rows for the eight themes.
    const GAP: f32 = 16.0;
    const THUMB_H: f32 = 100.0;
    const MAX_GRID_W: f32 = 720.0;

    let current_dark = ui.theme().is_dark();
    let slots = [
        state.settings.theme.light.clone(),
        state.settings.theme.dark.clone(),
    ];
    let mut chosen: Option<(bool, &'static str)> = None;
    let available = ui.available_width().clamp(240.0, MAX_GRID_W);
    let columns = if available >= 600.0 { 4 } else { 2 };
    let tile_w = ((available - GAP * (columns - 1) as f32) / columns as f32)
        .floor()
        .max(110.0);

    ui.column().w_fill().gap(14).children(|ui| {
        for dark in [false, true] {
            let slot = if dark { 1 } else { 0 };
            let heading = if dark {
                Msg::ThemeDark
            } else {
                Msg::ThemeLight
            };
            ui.column().w_fill().gap(10).children(|ui| {
                ui.row().w_fill().items_center().gap(8).children(|ui| {
                    ui.text(t(locale, heading)).text_sm().font_medium().muted();
                });
                for chunk in themes().list(dark).chunks(columns) {
                    ui.row().w_fill().gap(GAP).children(|ui| {
                        for entry in chunk {
                            if theme_tile(
                                ui,
                                *entry,
                                entry.id == slots[slot],
                                tile_w,
                                THUMB_H,
                                locale,
                            ) {
                                chosen = Some((dark, entry.id));
                            }
                        }
                    });
                }
            });
        }
    });

    if let Some((dark, id)) = chosen {
        if dark {
            state.settings.theme.dark = id.to_owned();
        } else {
            state.settings.theme.light = id.to_owned();
        }
        state.settings.theme.apply(ui);
        if current_dark != dark {
            let msg = if dark {
                Msg::ThemeSavedDark
            } else {
                Msg::ThemeSavedLight
            };
            ui.toast(t(locale, msg));
        } else {
            let name = themes().get(dark, Some(id)).name(locale);
            ui.toast(format!("{}: {name}", t(locale, Msg::Theme)))
                .success();
        }
    }
}

/// 一张主题卡片：上面的迷你窗口可以点击或用 Enter / Space 选择，下面是主题名。
fn theme_tile(
    ui: &mut Ui<'_>,
    entry: ThemeEntry,
    selected: bool,
    width: f32,
    height: f32,
    locale: Locale,
) -> bool {
    let label = entry.name(locale);
    let palette = entry.palette;
    let ring = ui.theme().accent;
    ui.column().w(width).gap(5).items_center().children(|ui| {
        let response = ui
            .canvas(width, height)
            .keys(&[Key::Enter, Key::Space])
            .aria_role(Role::Button)
            .aria_label(label)
            .rounded(6.0)
            .paint(|p| {
                let state = p.response();
                let (w, h) = p.size();
                let radius = 6.0;
                let edge = if selected {
                    2.5
                } else if state.hovered() {
                    1.5
                } else {
                    1.0
                };
                let edge_color = if selected {
                    ring
                } else if state.hovered() {
                    palette.accent
                } else {
                    palette.border
                };
                p.rounded(Rect::new(0.0, 0.0, w, h), radius, edge_color);
                let inner = Rect::new(
                    edge,
                    edge,
                    (w - 2.0 * edge).max(0.0),
                    (h - 2.0 * edge).max(0.0),
                );
                mini_window(p, palette, inner, (radius - edge * 0.5).max(2.0));
            });
        if response.hovered() {
            ui.set_cursor(CursorIcon::Pointer);
        }
        if selected {
            ui.text(label).text_sm().font_medium();
        } else {
            ui.text(label).text_sm().muted();
        }
        response.clicked()
            || ui.key_pressed_on(&response, Key::Enter)
            || ui.key_pressed_on(&response, Key::Space)
    })
}

/// 用一套主题的真实配色画 Winc 风格的迷你窗口：三颗窗口圆点、左侧文件树、
/// 右侧编辑区（当前标签、行号栏、用语法色画的代码行、当前行带子和一条绿色新增）。
/// 只为展示配色，不读当前主题，所以 16 张预览彼此可比。
fn mini_window(p: &mut Painter<'_>, palette: &Palette, rect: Rect, radius: f32) {
    if rect.w <= 6.0 || rect.h <= 6.0 {
        return;
    }
    let unit = rect.h / 66.0;
    let bar = (2.0 * unit).max(1.5);
    let pitch = 6.5 * unit;
    let pad = (4.0 * unit).round();
    let panel_radius = 3.0 * unit;

    p.rounded(rect, radius, palette.frame_bg);

    let top = (8.0 * unit).round();
    let inner = Rect::new(
        rect.x + pad,
        rect.y + top,
        (rect.w - pad * 2.0).max(0.0),
        (rect.h - top - pad).max(0.0),
    );
    if inner.w <= 6.0 || inner.h <= 6.0 {
        return;
    }
    let side_w = (inner.w * 0.30).round();
    let side = Rect::new(inner.x, inner.y, side_w, inner.h);
    let editor = Rect::new(
        side.x + side.w + pad,
        inner.y,
        (inner.x + inner.w - (side.x + side.w + pad)).max(0.0),
        inner.h,
    );
    if editor.w <= 4.0 {
        return;
    }
    p.rounded(side, panel_radius, palette.sidebar_bg);
    p.rounded(editor, panel_radius, palette.editor_bg);

    // 左上角三颗窗口按钮圆点，比正文更淡。
    for i in 0..3 {
        let d = 2.5 * unit;
        p.rounded(
            Rect::new(
                rect.x + pad + 1.0 + i as f32 * 4.5 * unit,
                rect.y + 3.0 * unit,
                d,
                d,
            ),
            d / 2.0,
            palette.text_dim.alpha(0.6),
        );
    }

    // 左侧文件树：普通行、选中行、Git 修改与新增行。
    let rows: [(f32, Color); 6] = [
        (0.55, palette.text_muted),
        (0.70, palette.text_muted),
        (0.60, palette.text),
        (0.75, palette.git_modified),
        (0.50, palette.text_muted),
        (0.65, palette.git_added),
    ];
    for (i, (share, color)) in rows.into_iter().enumerate() {
        let y = side.y + 5.0 * unit + i as f32 * pitch;
        if i == 2 {
            p.rounded(
                Rect::new(
                    side.x + 2.0,
                    y - 2.0 * unit,
                    (side.w - 4.0).max(0.0),
                    bar + 4.0 * unit,
                ),
                1.5 * unit,
                palette.selected,
            );
        }
        let indent = if i == 0 { 0.0 } else { 3.0 * unit };
        mini_line(
            p,
            side.x + 4.0 * unit + indent,
            y,
            ((side.w - 10.0 * unit) * share).max(1.5),
            bar,
            color,
        );
    }

    // 右侧编辑区：当前标签页。
    let tab = Rect::new(
        editor.x + 3.0 * unit,
        editor.y + 3.0 * unit,
        (editor.w * 0.34).round(),
        7.0 * unit,
    );
    p.rounded(tab, 2.0 * unit, palette.tab_edge);
    p.rounded(
        Rect::new(
            tab.x + 0.5,
            tab.y + 0.5,
            (tab.w - 1.0).max(0.0),
            (tab.h - 1.0).max(0.0),
        ),
        2.0 * unit,
        palette.tab_fill,
    );
    mini_line(
        p,
        tab.x + 3.0 * unit,
        tab.y + (tab.h - bar) / 2.0,
        (tab.w - 6.0 * unit).max(1.5),
        bar,
        palette.text,
    );

    // 行号栏 + 六行代码：不同语法色拼成一行，第 3 行是当前行，第 5 行是新增。
    let gutter = editor.x + 4.0 * unit;
    let x0 = editor.x + 12.0 * unit;
    let room = editor.x + editor.w - 4.0 * unit - x0;
    if room <= 0.0 {
        return;
    }
    let code: [(f32, &[(Color, f32)]); 6] = [
        (0.0, &[(palette.syntax_comment, 0.55)]),
        (
            0.0,
            &[
                (palette.syntax_keyword, 0.14),
                (palette.syntax_function, 0.28),
                (palette.syntax_text, 0.08),
            ],
        ),
        (
            0.10,
            &[
                (palette.syntax_keyword, 0.10),
                (palette.syntax_text, 0.12),
                (palette.syntax_string, 0.32),
            ],
        ),
        (
            0.10,
            &[
                (palette.syntax_property, 0.16),
                (palette.syntax_builtin, 0.20),
            ],
        ),
        (
            0.10,
            &[
                (palette.syntax_function, 0.20),
                (palette.syntax_number, 0.08),
            ],
        ),
        (0.0, &[(palette.syntax_text, 0.06)]),
    ];
    for (i, (indent, parts)) in code.into_iter().enumerate() {
        let y = tab.y + tab.h + 5.0 * unit + i as f32 * pitch;
        if y + bar > editor.y + editor.h - 2.0 * unit {
            break;
        }
        let band = Rect::new(editor.x, y - 2.0 * unit, editor.w, bar + 4.0 * unit);
        let number = if i == 2 {
            p.rect(band, palette.current_line);
            palette.gutter_text_current
        } else if i == 4 {
            p.rect(band, palette.diff_added.line);
            p.rect(
                Rect::new(gutter + 4.0 * unit, band.y, 1.0 * unit, band.h),
                palette.diff_added.mark,
            );
            palette.gutter_text
        } else {
            palette.gutter_text
        };
        mini_line(p, gutter, y, (3.0 * unit).max(2.0), bar, number);
        let mut x = x0 + indent * room;
        for &(color, share) in parts {
            let width = (share * room).round().max(1.5);
            if x + width > editor.x + editor.w - 2.0 * unit {
                break;
            }
            mini_line(p, x, y, width, bar, color);
            x += width + 2.0 * unit;
        }
    }
}

/// One rounded text line in the miniature theme preview.
fn mini_line(p: &mut Painter<'_>, x: f32, y: f32, w: f32, h: f32, color: Color) {
    if w <= 0.0 {
        return;
    }
    p.rounded(Rect::new(x, y, w, h), h / 2.0, color);
}
