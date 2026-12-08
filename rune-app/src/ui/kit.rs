//! Official rune-kit shell for ScrcpyGUI.
//!
//! The shell, sidebar, toolbar, cards and form controls come from rune-kit with
//! the OpenCode theme. The console, file drop zone and scrcpy-specific icons stay
//! custom because the kit has no equivalent.

use rune::{Cx, El, LiveRegion, ScrollSpec, TextEdit, col, el, row, text};
use rune_kit::glyphs;
use rune_kit::shell::RowStatus;
use rune_kit::{
    Button, ButtonVariant, ControlSize, CopyButton, Dialog, Field, IconButton, IconButtonVariant,
    Keybind, Kit, Menu, MenuItem, Progress, SegmentedControl, Sidebar, SidebarHeader, SidebarRow,
    SidebarSection, Slider, Spinner, Switch, TextInput, Toast, ToastRegion, root,
};
use rune_theme_opencode as theme;

use crate::backend::ScrcpyConfig;
use crate::backend::commands;
use crate::i18n::{language_name, t, tv};
use crate::icons;
use crate::ui::Ui;
use crate::ui::design;
use crate::ui::state::{SessionKind, Transport};

const FPS: &[&str] = &["Auto", "30", "60", "90", "120"];
const RES: &[&str] = &["0", "3840", "2560", "1920", "1600", "1280", "1024", "800"];
const CODEC: &[&str] = &["h264", "h265", "av1", "vp8", "vp9"];
const ASPECT: &[&str] = &["0", "16:9", "4:3"];
const AUDIO_CODEC: &[&str] = &["auto", "opus", "aac", "flac", "raw"];
const PRESETS: &[&str] = &["Screen", "1080p", "1440p", "4K", "21:9", "Custom"];

/// The PC's primary screen, rounded to 8 px; 1920x1080 off Windows.
fn pc_screen() -> (u32, u32) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        if w > 0 && h > 0 {
            return ((w as u32 / 8) * 8, (h as u32 / 8) * 8);
        }
    }
    (1920, 1080)
}

/// Bitrate as a quality word; the raw numbers go in the tooltip.
fn quality_key(mbps: u32) -> &'static str {
    match mbps {
        0..=4 => "session.qualityLow",
        5..=12 => "session.qualityMedium",
        _ => "session.qualityHigh",
    }
}
const LOCALES: &[&str] = &["en", "fr", "pt-BR", "zh-CN", "zh-TW", "ru", "id", "ar"];
/// `--gamepad` modes; "disabled" means no flag is passed.
const GAMEPAD_OPTIONS: &[&str] = &["disabled", "uhid", "aoa"];
/// `--record-format` containers exposed in the GUI. Video containers only:
/// the audio-only ones are left to the CLI.
const RECORD_FORMAT_OPTIONS: &[&str] = &["mkv", "mp4"];
const AUDIO_SOURCE_OPTIONS: &[&str] = &[
    "output",
    "playback",
    "mic",
    "mic-unprocessed",
    "mic-camcorder",
    "mic-voice-recognition",
    "mic-voice-communication",
];
const AUDIO_BIT_RATE_OPTIONS: &[&str] = &["default", "64K", "96K", "128K", "192K", "256K"];
const ORIENTATION_OPTIONS: &[&str] = &[
    "default", "0", "90", "180", "270", "flip0", "flip90", "flip180", "flip270",
];
const RECORD_ORIENTATION_OPTIONS: &[&str] = &["default", "0", "90", "180", "270"];
const ANGLE_OPTIONS: &[&str] = &["default", "0", "90", "180", "270"];
const RENDER_FIT_OPTIONS: &[&str] = &["default", "letterbox", "stretched", "unscaled"];
const IME_OPTIONS: &[&str] = &["default", "local", "fallback", "hide"];

/// `Auto` plus the scrcpy `--render-driver` values legal on this OS, mirroring
/// the backend allowlist. `swiftshader`/`native` are not SDL driver names; the
/// old static list sent illegal values that scrcpy ignored.
fn renderer_options() -> Vec<&'static str> {
    let mut opts = vec!["Auto"];
    for driver in commands::RENDER_DRIVER_VALUES {
        if commands::is_render_driver_allowed_on_os(driver) {
            opts.push(driver);
        }
    }
    opts
}

/// `--hwdec` options legal on this OS. `resolve_hwdec_flag` already drops a
/// cross-platform value, but showing it invites a silent no-op.
fn hwdec_options() -> Vec<&'static str> {
    let mut opts = vec!["auto", "disabled"];
    if cfg!(target_os = "windows") {
        opts.push("d3d11va");
    }
    if cfg!(target_os = "linux") {
        opts.push("vaapi");
    }
    if cfg!(target_os = "macos") {
        opts.push("videotoolbox");
    }
    opts
}

fn tr(s: &Ui, key: &str) -> &'static str {
    t(&s.locale, key)
}

fn flip(field: &mut Option<bool>, fallback: bool) {
    *field = Some(!field.unwrap_or(fallback));
}

/// Whether a device serial is wireless: an `ip:port` from `adb connect`, or the
/// mDNS form `adb-<instance>._adb-tls-connect._tcp`. A plain `adb-` mDNS serial
/// has no colon, so the old `contains(':')` check mislabeled it USB.
fn is_wireless_serial(serial: &str) -> bool {
    serial.contains(':') || serial.contains("_adb-tls-") || serial.starts_with("adb-")
}

fn preset_name(w: u32, h: u32) -> &'static str {
    if (w, h) == pc_screen() {
        return "Screen";
    }
    match (w, h) {
        (1920, 1080) => "1080p",
        (2560, 1440) => "1440p",
        (3840, 2160) => "4K",
        (3440, 1440) => "21:9",
        _ => "Custom",
    }
}

fn valid_hex(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn display_option(locale: &str, key: &str, value: &str) -> String {
    let label = match (key, value) {
        ("fps" | "renderer", "Auto") | ("hwdec", "auto") => "controlPanel.rendererAuto",
        ("audio", "auto") => "sessionBehavior.audioCodecAuto",
        ("hwdec", "disabled") => "controlPanel.hardwareDecodingDisabled",
        ("res", "0") => "controlPanel.resolutionOriginal",
        ("aspect", "0") => "controlPanel.aspectDefault",
        ("lens", "Auto Select") => "controlPanel.autoSelect",
        ("lens", "Back") => "controlPanel.facingBack",
        ("lens", "Front") => "controlPanel.facingFront",
        ("lens", "External") => "controlPanel.facingExternal",
        ("preset", "Custom") => "controlPanel.custom",
        ("preset", "Screen") => "controlPanel.presetScreen",
        ("preset", "1080p") => "controlPanel.preset1080p",
        ("preset", "1440p") => "controlPanel.preset1440p",
        ("preset", "4K") => "controlPanel.preset4k",
        ("preset", "21:9") => "controlPanel.presetUltrawide",
        ("gamepad", "disabled") => "controlPanel.gamepadDisabled",
        ("gamepad", "uhid") => "controlPanel.gamepadUhid",
        ("gamepad", "aoa") => "controlPanel.gamepadAoa",
        ("record_format", _) => return value.to_uppercase(),
        ("audio_source", "output") => "sessionBehavior.audioSourceOutput",
        ("audio_source", "playback") => "sessionBehavior.audioSourcePlayback",
        ("audio_source", "mic") => "sessionBehavior.audioSourceMic",
        ("audio_source", "mic-unprocessed") => "sessionBehavior.audioSourceMicUnprocessed",
        ("audio_source", "mic-camcorder") => "sessionBehavior.audioSourceMicCamcorder",
        ("audio_source", "mic-voice-recognition") => {
            "sessionBehavior.audioSourceMicVoiceRecognition"
        }
        ("audio_source", "mic-voice-communication") => {
            "sessionBehavior.audioSourceMicVoiceCommunication"
        }
        // Every select's "default" reads as the one translated word.
        (_, "default") => "controlPanel.defaultValue",
        ("render_fit", "letterbox") => "controlPanel.renderFitLetterbox",
        ("render_fit", "stretched") => "controlPanel.renderFitStretched",
        ("render_fit", "unscaled") => "controlPanel.renderFitUnscaled",
        ("display_ime_policy", "local") => "controlPanel.imeLocal",
        ("display_ime_policy", "fallback") => "controlPanel.imeFallback",
        ("display_ime_policy", "hide") => "controlPanel.imeHide",
        ("camera_size", "auto") => "controlPanel.cameraSizeAuto",
        ("start_app", "none") => "controlPanel.appNone",
        ("angle", _) => return format!("{value}°"),
        ("rotation", _) => return format!("{value}°"),
        _ => return value.to_string(),
    };
    t(locale, label).to_string()
}

/// What a lens choice stores. The named options are camera *facing* values;
/// only a numeric id may go into `camera_id` (scrcpy rejects names there).
#[derive(Clone, Debug, PartialEq, Eq)]
enum LensChoice {
    /// Clear both fields and let scrcpy choose.
    Auto,
    /// `camera_facing`: back, front or external.
    Facing(&'static str),
    /// `camera_id`: a numeric camera index.
    Id(String),
}

fn lens_choice(value: &str) -> Option<LensChoice> {
    match value {
        "Auto Select" => Some(LensChoice::Auto),
        "Back" => Some(LensChoice::Facing("back")),
        "Front" => Some(LensChoice::Facing("front")),
        "External" => Some(LensChoice::Facing("external")),
        other if !other.is_empty() && other.bytes().all(|b| b.is_ascii_digit()) => {
            Some(LensChoice::Id(other.to_string()))
        }
        _ => None,
    }
}

fn write_lens_choice(config: &mut ScrcpyConfig, value: &str) {
    match lens_choice(value) {
        Some(LensChoice::Auto) => {
            config.camera_id = None;
            config.camera_facing = None;
        }
        Some(LensChoice::Facing(facing)) => {
            config.camera_id = None;
            config.camera_facing = Some(facing.to_string());
        }
        Some(LensChoice::Id(id)) => {
            config.camera_id = Some(id);
            config.camera_facing = None;
        }
        None => {}
    }
}

/// The dropdown value matching the stored lens config, so a saved facing or id
/// shows as the selected option again.
fn lens_current(config: &ScrcpyConfig) -> String {
    if let Some(id) = config
        .camera_id
        .as_deref()
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
    {
        return id.to_string();
    }
    match config.camera_facing.as_deref() {
        Some(facing) if facing.eq_ignore_ascii_case("back") => "Back".into(),
        Some(facing) if facing.eq_ignore_ascii_case("front") => "Front".into(),
        Some(facing) if facing.eq_ignore_ascii_case("external") => "External".into(),
        _ => "Auto Select".into(),
    }
}

fn apply_choice(s: &mut Ui, key: &str, v: &str) {
    match key {
        "fps" => s.config.fps = if v == "Auto" { None } else { v.parse().ok() },
        "codec" => {
            s.config.codec = Some(v.into());
            // Encoders are codec-specific; a stale pick would be rejected by
            // scrcpy. Clear it and re-list for the new codec.
            s.config.video_encoder = None;
            s.refresh_encoders();
        }
        "res" => s.config.res = Some(v.into()),
        "rotation" => s.config.rotation = Some(v.into()),
        "display_orientation" => {
            s.config.display_orientation = if v == "default" { None } else { Some(v.into()) };
            // The legacy `rotation` value is superseded by this explicit
            // control; clear it so "default" really means default.
            s.config.rotation = None;
        }
        "capture_orientation" => {
            s.config.capture_orientation = if v == "default" { None } else { Some(v.into()) };
        }
        "record_orientation" => {
            s.config.record_orientation = if v == "default" { None } else { Some(v.into()) };
        }
        "angle" => {
            s.config.angle = if v == "default" { None } else { Some(v.into()) };
        }
        "render_fit" => {
            s.config.render_fit = if v == "default" { None } else { Some(v.into()) };
        }
        "display_ime_policy" => {
            s.config.display_ime_policy = if v == "default" { None } else { Some(v.into()) };
        }
        "camera_size" => {
            s.config.camera_size = if v == "auto" { None } else { Some(v.into()) };
        }
        "audio_source" => s.config.audio_source = Some(v.into()),
        "audio_bit_rate" => {
            s.config.audio_bit_rate = if v == "default" { None } else { Some(v.into()) };
        }
        "start_app" => {
            let value = if v == "none" {
                String::new()
            } else {
                v.to_string()
            };
            s.start_app.replace_text(value.clone());
            s.config.start_app = if value.is_empty() { None } else { Some(value) };
        }
        "renderer" => {
            s.config.render_driver = if v == "Auto" { None } else { Some(v.into()) };
        }
        "hwdec" => s.config.hwdec = Some(v.into()),
        "aspect" => s.config.camera_ar = Some(v.into()),
        "audio" => s.config.audio_codec = Some(v.into()),
        "display" => {
            s.config.display_id = if v == "auto" { None } else { v.parse().ok() };
        }
        "video_encoder" => {
            s.config.video_encoder = if v == "auto" { None } else { Some(v.into()) };
        }
        "gamepad" => {
            s.config.gamepad = if v == "disabled" {
                None
            } else {
                Some(v.into())
            };
        }
        "record_format" => s.config.record_format = Some(v.into()),
        "lens" => {
            write_lens_choice(&mut s.config, v);
            // A capture size is valid for one camera only; drop the old pick
            // and re-list for the new camera.
            s.config.camera_size = None;
            s.refresh_camera_sizes();
        }
        "preset" => match v {
            "Custom" => s.vd_custom = true,
            "Screen" => {
                s.vd_custom = false;
                let (w, h) = pc_screen();
                s.config.vd_width = Some(w);
                s.config.vd_height = Some(h);
            }
            "1080p" => {
                s.vd_custom = false;
                s.config.vd_width = Some(1920);
                s.config.vd_height = Some(1080);
            }
            "1440p" => {
                s.vd_custom = false;
                s.config.vd_width = Some(2560);
                s.config.vd_height = Some(1440);
            }
            "4K" => {
                s.vd_custom = false;
                s.config.vd_width = Some(3840);
                s.config.vd_height = Some(2160);
            }
            "21:9" => {
                s.vd_custom = false;
                s.config.vd_width = Some(3440);
                s.config.vd_height = Some(1440);
            }
            _ => {}
        },
        _ => {}
    }
    s.save_config();
}

/// Every dropdown goes through this helper. The option list is a light
/// anchored panel under the trigger (not rune-kit's Select, whose
/// `anchored_fit` squeezes it to ~50 px, and not a modal Dialog, which feels
/// disruptive for a quick choice). A transparent full-window press target sits
/// under the panel, so an outside click dismisses it without a scrim and
/// without blocking the visuals; the trigger toggles it too.
///
/// `labels[i]` is what the user reads and `raw[i]` the value stored in the
/// config and passed to `apply_choice`, so a dynamic list (displays, encoders)
/// can supply its own labels without going through `display_option`.
fn select_panel(
    s: &Ui,
    k: &Kit,
    layer: &mut Vec<El>,
    key: &'static str,
    labels: &[String],
    raw: &[String],
    current: &str,
    label: &str,
    _width: f32,
) -> El {
    let current_label = raw
        .iter()
        .position(|value| value == current)
        .and_then(|index| labels.get(index))
        .cloned()
        .unwrap_or_else(|| current.to_string());
    let open = s.open_select.as_deref() == Some(key);

    if open {
        // Below the panel in stacking order, transparent so it never hides the
        // page; any click that misses an option lands here and closes the menu.
        layer.push(
            el().key(format!("{key}-options-outside"))
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(rune::Color::TRANSPARENT)
                .a11y_hidden()
                .on_press(|s: &mut Ui| s.open_select = None),
        );
        let mut panel = col()
            .key(format!("{key}-options"))
            .w(220.0)
            .fill(k.c.layer_02)
            .border(1.0, k.c.border_muted)
            .radius(6.0)
            .padding(design::SP_XS)
            .gap(design::SP_HAIR)
            .anchored(
                format!("{key}-trigger"),
                rune::Side::Bottom,
                rune::Align::Start,
                4.0,
            );
        for (i, option) in labels.iter().enumerate() {
            let value = raw[i].clone();
            let chosen = current == value.as_str();
            panel = panel.child(
                Button::new(option.clone())
                    .variant(if chosen {
                        ButtonVariant::Contrast
                    } else {
                        ButtonVariant::Ghost
                    })
                    .control_size(ControlSize::Small)
                    .on_press(move |s: &mut Ui| {
                        apply_choice(s, key, &value);
                        s.open_select = None;
                    })
                    .build(k),
            );
        }
        layer.push(panel);
    }

    let trigger = row()
        .key(format!("{key}-trigger"))
        .w_full()
        .h(design::ROW_MD)
        .px(design::SP_MD)
        .gap(design::SP_SM)
        .center_y()
        .radius(k.radius.sm)
        .fill(k.c.bg_button_neutral)
        .border(1.0, k.c.border_base)
        .focusable(true)
        .role("combobox")
        .label(label)
        .expanded(open)
        .on_press(move |s: &mut Ui| {
            s.open_select = if s.open_select.as_deref() == Some(key) {
                None
            } else {
                Some(key.into())
            };
        })
        .child(
            text(current_label)
                .font(k.ty.ui)
                .color(k.c.text_base)
                .grow(1.0)
                .truncate(),
        )
        .child(rune::icon(k.glyph.chevron_down, 14.0).color(k.c.icon_faint));
    k.interactive(trigger)
        .focus_ring(2.0, 1.0, k.c.border_focus)
}

fn select_control(
    s: &Ui,
    k: &Kit,
    layer: &mut Vec<El>,
    key: &'static str,
    options: &[&str],
    current: &str,
    label: &str,
    width: f32,
) -> El {
    let labels: Vec<String> = options
        .iter()
        .map(|value| display_option(&s.locale, key, value))
        .collect();
    let raw: Vec<String> = options.iter().map(|value| (*value).to_string()).collect();
    select_panel(s, k, layer, key, &labels, &raw, current, label, width)
}

/// A labelled form field. The label stays secondary (11 muted) and the value
/// stays primary (13 base), unlike `rune_kit::Field`, whose 13 medium label
/// wins over the control's muted value.
fn field(label: &str, control: El, k: &Kit) -> El {
    col()
        .w_full()
        .gap(design::SP_SM)
        .child(
            text(label.to_string())
                .font(k.ty.small_medium)
                .color(k.c.text_muted),
        )
        .child(control)
}

fn cell(content: El) -> El {
    col().grow(1.0).min_w(240.0).child(content)
}

fn grid(fields: Vec<El>) -> El {
    row()
        .w_full()
        .gap(design::SP_XL)
        .flex_wrap()
        .items_start()
        .children(fields)
}

/// A settings row: 13/20 label with the 36x16 switch at the trailing edge.
fn switch_row(k: &Kit, label: &str, on: bool, f: impl Fn(&mut Ui) + 'static) -> El {
    row()
        .w_full()
        .h(design::ROW_SM)
        .gap(design::SP_SM)
        .center_y()
        .child(
            text(label.to_string())
                .font(k.ty.ui)
                .color(k.c.text_base)
                .grow(1.0)
                .shrink()
                .truncate(),
        )
        .child(
            Switch::new(on)
                .label(label)
                .hide_label()
                .on_toggle(f)
                .build(k)
                .key(format!("switch-{label}")),
        )
}

fn labeled_slider(k: &Kit, label: &str, value: String, slider: El) -> El {
    col()
        .w_full()
        .gap(design::SP_SM)
        .child(
            row()
                .w_full()
                .gap(design::SP_SM)
                .center_y()
                .child(text(label).font(k.ty.small_medium).color(k.c.text_muted))
                .child(row().grow(1.0))
                .child(
                    text(value)
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .dir(rune::Direction::Ltr),
                ),
        )
        .child(slider)
}

/// The new select trigger fills its field, so the value is no longer used;
/// kept for the call sites while the old fixed-width layout is phased out.
const SELECT_W: f32 = 0.0;
/// A slider has to fit a half-width field in the 588 pt config column
/// (264 pt minus the label), so 240 replaces the old 300.
const SLIDER_W: f32 = 240.0;

fn folder_button(
    _s: &Ui,
    k: &Kit,
    label: &str,
    apply: impl Fn(&mut Ui, std::path::PathBuf) + Clone + 'static,
) -> El {
    let title = label.to_string();
    Button::new(label)
        .variant(ButtonVariant::Outline)
        .control_size(ControlSize::Small)
        .on_press_tx(move |_ui: &mut Ui, tx: &mut rune::Tx| {
            let opts = rune::FileDialogOptions {
                title: title.clone(),
                ..Default::default()
            };
            let apply = apply.clone();
            tx.open_folder(
                opts,
                move |s: &mut Ui, result: rune::file_dialog::FileDialogResult, _| {
                    if let Ok(Some(path)) = result {
                        apply(s, path);
                    }
                },
            );
        })
        .build(k)
}

fn background_color(s: &Ui, k: &Kit, tr: &dyn Fn(&str) -> &'static str) -> El {
    let value = s.config.background_color.clone().unwrap_or_default();
    row()
        .w_full()
        .gap(design::SP_SM)
        .center_y()
        .child(
            Field::new()
                .label(tr("controlPanel.backgroundColor"))
                .control(
                    TextInput::new(&s.background_color)
                        .label(tr("controlPanel.backgroundColor"))
                        .placeholder("#000000")
                        .width(None)
                        .on_edit(|s: &mut Ui| &mut s.background_color)
                        .on_submit(|s: &mut Ui, _| {
                            let v = s.background_color.text.trim().to_string();
                            if valid_hex(&v) {
                                s.config.background_color = Some(v);
                                s.save_config();
                            }
                        })
                        .build(k),
                )
                .build(k)
                .grow(1.0),
        )
        .child(
            Button::new(tr("controlPanel.backgroundColorNone"))
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .disabled(value.is_empty())
                .on_press(|s: &mut Ui| {
                    s.config.background_color = None;
                    s.background_color.replace_text("");
                    s.save_config();
                })
                .build(k),
        )
}

fn section_heading(k: &Kit, title: &str) -> El {
    text(title.to_string())
        .font(k.ty.small_medium.tracking(0.4))
        .color(k.c.text_muted)
}

fn select_field(
    s: &Ui,
    k: &Kit,
    layer: &mut Vec<El>,
    key: &'static str,
    options: &[&str],
    current: &str,
    label: &'static str,
) -> El {
    field(
        tr(s, label),
        select_control(s, k, layer, key, options, current, tr(s, label), SELECT_W),
        k,
    )
}

fn bitrate_field(s: &Ui, k: &Kit) -> El {
    let slider = Slider::new("bitrate", s.config.bitrate.unwrap_or(8) as f32)
        .range(1.0..=50.0)
        .step(1.0)
        .label(tr(s, "controlPanel.bitrate"))
        .hide_label()
        .width(SLIDER_W)
        .on_change(|s: &mut Ui, v, done| {
            s.config.bitrate = Some(v.round() as u32);
            // Only the release writes prefs; a drag would otherwise persist
            // every intermediate value.
            if done {
                s.save_config();
            }
        })
        .build(k);
    labeled_slider(
        k,
        tr(s, "controlPanel.bitrate"),
        format!("{} Mbps", s.config.bitrate.unwrap_or(8)),
        slider,
    )
}

/// `--time-limit` in whole minutes; 0 = no limit. Stored in seconds.
fn record_time_limit_field(s: &Ui, k: &Kit) -> El {
    let minutes = (s.config.record_time_limit.unwrap_or(0) as f32) / 60.0;
    let slider = Slider::new("record_time_limit", minutes)
        .range(0.0..=120.0)
        .step(1.0)
        .label(tr(s, "sessionBehavior.recordTimeLimit"))
        .hide_label()
        .width(SLIDER_W)
        .on_change(|s: &mut Ui, v, done| {
            let seconds = (v.round() as u32).saturating_mul(60);
            s.config.record_time_limit = (seconds > 0).then_some(seconds);
            if done {
                s.save_config();
            }
        })
        .build(k);
    let value_text = if minutes <= 0.0 {
        tr(s, "sessionBehavior.recordTimeLimitOff").to_string()
    } else {
        format!("{} min", minutes.round() as u32)
    };
    labeled_slider(
        k,
        tr(s, "sessionBehavior.recordTimeLimit"),
        value_text,
        slider,
    )
}

fn audio_buffer_field(s: &Ui, k: &Kit) -> El {
    let value = s.config.audio_buffer.unwrap_or(0) as f32;
    let slider = Slider::new("audio_buffer", value)
        .range(0.0..=500.0)
        .step(8.0)
        .label(tr(s, "sessionBehavior.audioBuffer"))
        .hide_label()
        .width(SLIDER_W)
        .on_change(|s: &mut Ui, v, done| {
            let milliseconds = v.round() as u32;
            s.config.audio_buffer = (milliseconds > 0).then_some(milliseconds);
            if done {
                s.save_config();
            }
        })
        .build(k);
    let value_text = if value <= 0.0 {
        tr(s, "sessionBehavior.audioBufferDefault").to_string()
    } else {
        format!("{} ms", value as u32)
    };
    labeled_slider(k, tr(s, "sessionBehavior.audioBuffer"), value_text, slider)
}

fn screen_off_timeout_field(s: &Ui, k: &Kit) -> El {
    let value = s.config.screen_off_timeout.unwrap_or(0) as f32;
    let slider = Slider::new("screen_off_timeout", value)
        .range(0.0..=3600.0)
        .step(30.0)
        .label(tr(s, "sessionBehavior.screenOffTimeout"))
        .hide_label()
        .width(SLIDER_W)
        .on_change(|s: &mut Ui, v, done| {
            let seconds = v.round() as u32;
            s.config.screen_off_timeout = (seconds > 0).then_some(seconds);
            if done {
                s.save_config();
            }
        })
        .build(k);
    let value_text = if value <= 0.0 {
        tr(s, "sessionBehavior.screenOffTimeoutDefault").to_string()
    } else {
        format!("{} s", value as u32)
    };
    labeled_slider(
        k,
        tr(s, "sessionBehavior.screenOffTimeout"),
        value_text,
        slider,
    )
}

fn start_app_picker(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> El {
    let mut raw = vec!["none".to_string()];
    let mut labels = vec![tr(s, "controlPanel.appNone").to_string()];
    for app in &s.apps {
        raw.push(app.package.clone());
        labels.push(if app.label.is_empty() {
            app.package.clone()
        } else {
            format!("{} · {}", app.label, app.package)
        });
    }
    let current = s.config.start_app.clone().unwrap_or_else(|| "none".into());
    select_panel(
        s,
        k,
        layer,
        "start_app",
        &labels,
        &raw,
        &current,
        tr(s, "sessionBehavior.startAppPick"),
        260.0,
    )
}

fn zoom_field(s: &Ui, k: &Kit) -> El {
    let value = s.config.camera_zoom.unwrap_or(1.0);
    let slider = Slider::new("zoom", value)
        .range(1.0..=5.0)
        .step(0.1)
        .label(tr(s, "controlPanel.cameraZoom"))
        .hide_label()
        .width(SLIDER_W)
        .on_change(|s: &mut Ui, v, done| {
            s.config.camera_zoom = Some(v);
            if done {
                s.save_config();
            }
        })
        .build(k);
    labeled_slider(
        k,
        tr(s, "controlPanel.cameraZoom"),
        format!("{value:.1}x"),
        slider,
    )
}

fn dimension_slider(
    s: &Ui,
    k: &Kit,
    key: &'static str,
    label: &'static str,
    value: u32,
    range: std::ops::RangeInclusive<f32>,
    unit: &'static str,
    set: fn(&mut Ui, u32),
) -> El {
    let slider = Slider::new(key, value as f32)
        .range(range)
        .step(8.0)
        .label(tr(s, label))
        .hide_label()
        .width(SLIDER_W)
        .on_change(move |s: &mut Ui, v, done| {
            // Encoders want sizes aligned to 8 px.
            let v = if unit == " px" {
                (v / 8.0).round() * 8.0
            } else {
                v.round()
            };
            set(s, v as u32);
            if done {
                s.save_config();
            }
        })
        .build(k);
    labeled_slider(k, tr(s, label), format!("{value}{unit}"), slider)
}

fn essential_fields(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> Vec<El> {
    match s.tab {
        SessionKind::Mirror => vec![
            cell(select_field(
                s,
                k,
                layer,
                "res",
                RES,
                s.config.res.as_deref().unwrap_or("0"),
                "controlPanel.resolution",
            )),
            cell(select_field(
                s,
                k,
                layer,
                "fps",
                FPS,
                &s.config
                    .fps
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "Auto".into()),
                "controlPanel.fps",
            )),
            cell(bitrate_field(s, k)),
            cell(select_field(
                s,
                k,
                layer,
                "codec",
                CODEC,
                s.config.codec.as_deref().unwrap_or("h264"),
                "controlPanel.codec",
            )),
        ],
        SessionKind::Camera => vec![
            cell(field(
                tr(s, "controlPanel.cameraDevice"),
                lens_select(s, k, layer),
                k,
            )),
            cell(select_field(
                s,
                k,
                layer,
                "aspect",
                ASPECT,
                s.config.camera_ar.as_deref().unwrap_or("0"),
                "controlPanel.aspect",
            )),
            cell(zoom_field(s, k)),
            cell(select_field(
                s,
                k,
                layer,
                "fps",
                FPS,
                &s.config
                    .fps
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "Auto".into()),
                "controlPanel.fps",
            )),
        ],
        SessionKind::Desktop => {
            // Presets lead; the size sliders appear only for "Custom".
            let preset = preset_name(
                s.config.vd_width.unwrap_or(1920),
                s.config.vd_height.unwrap_or(1080),
            );
            let custom = s.vd_custom || preset == "Custom";
            let mut fields = vec![
                cell(select_field(
                    s,
                    k,
                    layer,
                    "preset",
                    PRESETS,
                    if custom { "Custom" } else { preset },
                    "controlPanel.quickPresets",
                )),
                cell(dimension_slider(
                    s,
                    k,
                    "vdDpi",
                    "controlPanel.uiScaling",
                    s.config.vd_dpi.unwrap_or(420),
                    120.0..=640.0,
                    "",
                    |s, v| s.config.vd_dpi = Some(v),
                )),
            ];
            if custom {
                fields.push(cell(dimension_slider(
                    s,
                    k,
                    "vdWidth",
                    "controlPanel.width",
                    s.config.vd_width.unwrap_or(1920),
                    480.0..=3840.0,
                    " px",
                    |s, v| s.config.vd_width = Some(v),
                )));
                fields.push(cell(dimension_slider(
                    s,
                    k,
                    "vdHeight",
                    "controlPanel.height",
                    s.config.vd_height.unwrap_or(1080),
                    360.0..=2160.0,
                    " px",
                    |s, v| s.config.vd_height = Some(v),
                )));
            }
            fields
        }
    }
}

/// The `--display-id` picker: "auto" (main display) plus the device's listed
/// displays, fetched by `Ui::refresh_displays`.
fn display_select(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> El {
    let mut raw = vec!["auto".to_string()];
    let mut labels = vec![tr(s, "controlPanel.displayMain").to_string()];
    for display in &s.displays {
        raw.push(display.id.to_string());
        labels.push(if display.size.is_empty() {
            format!("#{}", display.id)
        } else {
            format!("#{} · {}", display.id, display.size)
        });
    }
    let current = s
        .config
        .display_id
        .map(|id| id.to_string())
        .unwrap_or_else(|| "auto".to_string());
    select_panel(
        s,
        k,
        layer,
        "display",
        &labels,
        &raw,
        &current,
        tr(s, "controlPanel.display"),
        SELECT_W,
    )
}

/// The `--video-encoder` picker: "auto" plus the encoders the device lists for
/// the current codec (`Ui::refresh_encoders` re-runs when the codec changes).
fn video_encoder_select(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> El {
    let mut raw = vec!["auto".to_string()];
    let mut labels = vec![tr(s, "controlPanel.videoEncoderAuto").to_string()];
    for encoder in &s.video_encoders {
        raw.push(encoder.id.clone());
        labels.push(format!(
            "{} ({})",
            encoder.id,
            if encoder.hw { "hw" } else { "sw" }
        ));
    }
    let current = s
        .config
        .video_encoder
        .clone()
        .unwrap_or_else(|| "auto".to_string());
    select_panel(
        s,
        k,
        layer,
        "video_encoder",
        &labels,
        &raw,
        &current,
        tr(s, "controlPanel.videoEncoder"),
        SELECT_W,
    )
}

/// The camera picker: facing labels plus the real ids from `--list-cameras`.
/// Raw values stay compatible with `lens_choice` (names or numeric ids).
fn lens_select(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> El {
    let mut raw = vec![
        "Auto Select".to_string(),
        "Back".to_string(),
        "Front".to_string(),
        "External".to_string(),
    ];
    let mut labels = vec![
        tr(s, "controlPanel.autoSelect").to_string(),
        tr(s, "controlPanel.facingBack").to_string(),
        tr(s, "controlPanel.facingFront").to_string(),
        tr(s, "controlPanel.facingExternal").to_string(),
    ];
    for camera in &s.cameras {
        let id = camera.id.to_string();
        if raw.iter().any(|value| value == &id) {
            continue;
        }
        raw.push(id);
        let facing = if camera.facing.is_empty() {
            String::new()
        } else {
            format!(" · {}", camera.facing)
        };
        let size = if camera.size.is_empty() {
            String::new()
        } else {
            format!(" · {}", camera.size)
        };
        labels.push(format!("#{}{}{}", camera.id, facing, size));
    }
    let current = lens_current(&s.config);
    select_panel(
        s,
        k,
        layer,
        "lens",
        &labels,
        &raw,
        &current,
        tr(s, "controlPanel.cameraDevice"),
        SELECT_W,
    )
}

/// The `--camera-size` picker: "auto" plus the sizes reported for the selected
/// camera (all cameras when none is pinned).
fn camera_size_select(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> El {
    let mut raw = vec!["auto".to_string()];
    let mut labels = vec![tr(s, "controlPanel.cameraSizeAuto").to_string()];
    let selected_camera = s
        .config
        .camera_id
        .as_deref()
        .and_then(|value| value.parse::<u32>().ok());
    for entry in &s.camera_sizes {
        if selected_camera.is_some() && entry.camera.is_some() && entry.camera != selected_camera {
            continue;
        }
        if !raw.iter().any(|value| value == &entry.size) {
            raw.push(entry.size.clone());
            labels.push(entry.size.clone());
        }
    }
    let current = s
        .config
        .camera_size
        .clone()
        .unwrap_or_else(|| "auto".to_string());
    select_panel(
        s,
        k,
        layer,
        "camera_size",
        &labels,
        &raw,
        &current,
        tr(s, "controlPanel.cameraSize"),
        SELECT_W,
    )
}

fn advanced_display_fields(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> Vec<El> {
    let mut fields = Vec::new();
    if matches!(s.tab, SessionKind::Desktop) {
        fields.push(cell(select_field(
            s,
            k,
            layer,
            "fps",
            FPS,
            &s.config
                .fps
                .map(|v| v.to_string())
                .unwrap_or_else(|| "Auto".into()),
            "controlPanel.fps",
        )));
    }
    if matches!(s.tab, SessionKind::Mirror) {
        fields.push(cell(field(
            tr(s, "controlPanel.display"),
            display_select(s, k, layer),
            k,
        )));
    }
    // The legacy `rotation` config still feeds `--display-orientation`; the
    // UI now edits the explicit orientation flags.
    fields.push(cell(select_field(
        s,
        k,
        layer,
        "display_orientation",
        ORIENTATION_OPTIONS,
        s.config
            .display_orientation
            .as_deref()
            .or(s.config.rotation.as_deref())
            .unwrap_or("default"),
        "controlPanel.displayOrientation",
    )));
    fields.push(cell(select_field(
        s,
        k,
        layer,
        "capture_orientation",
        ORIENTATION_OPTIONS,
        s.config.capture_orientation.as_deref().unwrap_or("default"),
        "controlPanel.captureOrientation",
    )));
    fields.push(cell(select_field(
        s,
        k,
        layer,
        "record_orientation",
        RECORD_ORIENTATION_OPTIONS,
        s.config.record_orientation.as_deref().unwrap_or("default"),
        "controlPanel.recordOrientation",
    )));
    fields.push(cell(select_field(
        s,
        k,
        layer,
        "angle",
        ANGLE_OPTIONS,
        s.config.angle.as_deref().unwrap_or("default"),
        "controlPanel.angle",
    )));
    fields.push(cell(select_field(
        s,
        k,
        layer,
        "render_fit",
        RENDER_FIT_OPTIONS,
        s.config.render_fit.as_deref().unwrap_or("default"),
        "controlPanel.renderFit",
    )));
    if matches!(s.tab, SessionKind::Desktop) {
        fields.push(cell(select_field(
            s,
            k,
            layer,
            "display_ime_policy",
            IME_OPTIONS,
            s.config.display_ime_policy.as_deref().unwrap_or("default"),
            "controlPanel.displayImePolicy",
        )));
    }
    if matches!(s.tab, SessionKind::Camera) {
        fields.push(cell(field(
            tr(s, "controlPanel.cameraSize"),
            camera_size_select(s, k, layer),
            k,
        )));
    }
    fields
}

fn advanced_encoding_fields(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> Vec<El> {
    vec![
        cell(select_field(
            s,
            k,
            layer,
            "renderer",
            &renderer_options(),
            s.config.render_driver.as_deref().unwrap_or("Auto"),
            "controlPanel.graphicsRenderer",
        )),
        cell(select_field(
            s,
            k,
            layer,
            "hwdec",
            &hwdec_options(),
            s.config.hwdec.as_deref().unwrap_or("auto"),
            "controlPanel.hardwareDecoding",
        )),
        cell(field(
            tr(s, "controlPanel.videoEncoder"),
            video_encoder_select(s, k, layer),
            k,
        )),
        cell(select_field(
            s,
            k,
            layer,
            "gamepad",
            GAMEPAD_OPTIONS,
            s.config.gamepad.as_deref().unwrap_or("disabled"),
            "controlPanel.gamepad",
        )),
    ]
}

fn advanced_switches(s: &Ui, k: &Kit) -> El {
    let mut cells = Vec::new();
    cells.push(col().grow(1.0).min_w(0.0).child(switch_row(
        k,
        tr(s, "controlPanel.vsync"),
        s.config.vsync.unwrap_or(true),
        |s| {
            flip(&mut s.config.vsync, true);
            s.save_config();
        },
    )));
    cells.push(col().grow(1.0).min_w(0.0).child(switch_row(
        k,
        tr(s, "controlPanel.ignoreEncoderConstraints"),
        s.config.ignore_video_encoder_constraints.unwrap_or(false),
        |s| {
            flip(&mut s.config.ignore_video_encoder_constraints, false);
            s.save_config();
        },
    )));
    cells.push(col().grow(1.0).min_w(0.0).child(switch_row(
        k,
        tr(s, "controlPanel.noControl"),
        s.config.no_control.unwrap_or(false),
        |s| {
            flip(&mut s.config.no_control, false);
            s.save_config();
        },
    )));
    if matches!(s.tab, SessionKind::Camera) {
        cells.push(col().grow(1.0).min_w(0.0).child(switch_row(
            k,
            tr(s, "controlPanel.cameraHighSpeed"),
            s.config.camera_high_speed.unwrap_or(false),
            |s| {
                flip(&mut s.config.camera_high_speed, false);
                s.save_config();
            },
        )));
    }
    if matches!(s.tab, SessionKind::Desktop) {
        cells.push(col().grow(1.0).min_w(0.0).child(switch_row(
            k,
            tr(s, "controlPanel.flexDisplay"),
            s.config.flex_display.unwrap_or(false),
            |s| {
                flip(&mut s.config.flex_display, false);
                s.save_config();
            },
        )));
    }
    col().w_full().gap(0.0).children(cells)
}

/// Free-form advanced input committed on Enter. The field edits a `TextEdit`
/// buffer; `on_submit` validates and persists (or restores the stored value).
fn advanced_text_field(
    k: &Kit,
    label: &str,
    placeholder: &str,
    value: &TextEdit,
    get_text: fn(&Ui) -> &TextEdit,
    on_edit: fn(&mut Ui) -> &mut TextEdit,
    on_submit: fn(&mut Ui, &str),
) -> El {
    field(
        label,
        TextInput::new(value)
            .label(label)
            .placeholder(placeholder)
            .width(None)
            .on_edit(on_edit)
            .on_submit(move |s: &mut Ui, _| {
                let text = get_text(s).text.trim().to_string();
                on_submit(s, &text);
            })
            .build(k),
        k,
    )
}

fn valid_crop(value: &str) -> bool {
    let parts: Vec<&str> = value.split(':').collect();
    parts.len() == 4
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
}

fn commit_crop(s: &mut Ui, text: &str) {
    if !text.is_empty() && !valid_crop(text) {
        let current = s.config.crop.clone().unwrap_or_default();
        s.crop.replace_text(current);
        return;
    }
    s.config.crop = if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    };
    s.save_config();
}

fn commit_window_title(s: &mut Ui, text: &str) {
    s.config.window_title = if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    };
    s.save_config();
}

fn commit_window_dimension(s: &mut Ui, text: &str, width: bool) {
    if text.is_empty() {
        if width {
            s.config.window_width = None;
        } else {
            s.config.window_height = None;
        }
        s.save_config();
        return;
    }
    match text.parse::<u32>() {
        Ok(value) if (100..=10000).contains(&value) => {
            if width {
                s.config.window_width = Some(value);
            } else {
                s.config.window_height = Some(value);
            }
            s.save_config();
        }
        _ => {
            let current = if width {
                s.config.window_width
            } else {
                s.config.window_height
            };
            let fallback = current.map(|value| value.to_string()).unwrap_or_default();
            if width {
                s.window_width.replace_text(fallback);
            } else {
                s.window_height.replace_text(fallback);
            }
        }
    }
}

fn commit_window_width(s: &mut Ui, text: &str) {
    commit_window_dimension(s, text, true);
}

fn commit_window_height(s: &mut Ui, text: &str) {
    commit_window_dimension(s, text, false);
}

fn commit_start_app(s: &mut Ui, text: &str) {
    s.config.start_app = if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    };
    s.save_config();
}

fn advanced_toggle(s: &Ui, k: &Kit) -> El {
    let toggle = row()
        .key("advanced-toggle")
        .w_full()
        .h(design::ROW_LG)
        .min_h(design::ROW_LG)
        .shrink_by(0.0)
        .gap(design::SP_SM)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted)
        .focusable(true)
        .role("button")
        .label(tr(s, "advanced.title"))
        .expanded(s.advanced_open)
        .on_press(|s: &mut Ui| {
            s.advanced_open = !s.advanced_open;
            s.advanced_group = None;
            if s.advanced_open {
                s.refresh_displays();
                s.refresh_encoders();
                s.refresh_cameras();
                s.refresh_camera_sizes();
                s.refresh_apps();
            }
        })
        .child(rune::icon(&icons::SLIDERS, 14.0).color(k.c.icon_muted))
        .child(
            text(tr(s, "advanced.title"))
                .font(k.ty.ui_medium)
                .color(k.c.text_base),
        )
        .child(
            text(tr(s, "advanced.hint"))
                .font(k.ty.small)
                .color(k.c.text_muted)
                .grow(1.0)
                .truncate(),
        )
        .child(
            rune::icon(
                if s.advanced_open {
                    k.glyph.chevron_up
                } else {
                    k.glyph.chevron_down
                },
                14.0,
            )
            .color(k.c.icon_muted),
        );
    k.interactive(toggle).focus_ring(2.0, 1.0, k.c.border_focus)
}

fn advanced_group_section(k: &Kit, key: &'static str, title: &str, content: El, open: bool) -> El {
    let header = row()
        .key(format!("advanced-group-{key}"))
        .w_full()
        .h(design::ROW_MD)
        .min_h(design::ROW_MD)
        .shrink_by(0.0)
        .gap(design::SP_SM)
        .center_y()
        .radius(k.radius.sm)
        .focusable(true)
        .role("button")
        .label(title)
        .expanded(open)
        .on_press(move |s: &mut Ui| {
            s.advanced_group = if s.advanced_group.as_deref() == Some(key) {
                None
            } else {
                Some(key.into())
            };
        })
        .child(
            text(title.to_string())
                .font(k.ty.small_medium)
                .color(k.c.text_muted),
        )
        .child(row().grow(1.0))
        .child(
            rune::icon(
                if open {
                    k.glyph.chevron_up
                } else {
                    k.glyph.chevron_down
                },
                14.0,
            )
            .color(k.c.icon_muted),
        );
    let header = k.interactive(header).focus_ring(2.0, 1.0, k.c.border_focus);
    let mut section = col().w_full().child(header);
    if open {
        section = section.child(col().w_full().mt(design::SP_XS).child(content));
    }
    section
}

fn advanced_encoding_content(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> El {
    let mut content = col()
        .w_full()
        .gap(design::SP_LG)
        .child(grid(advanced_encoding_fields(s, k, layer)));
    if matches!(s.tab, SessionKind::Desktop | SessionKind::Camera) {
        content = content.child(bitrate_field(s, k));
    }
    content
}

fn advanced_window_content(s: &Ui, k: &Kit) -> El {
    let mut content = col()
        .w_full()
        .gap(design::SP_LG)
        .child(advanced_text_field(
            k,
            tr(s, "controlPanel.crop"),
            tr(s, "controlPanel.cropPlaceholder"),
            &s.crop,
            |s| &s.crop,
            |s| &mut s.crop,
            commit_crop,
        ))
        .child(advanced_text_field(
            k,
            tr(s, "controlPanel.windowTitle"),
            tr(s, "controlPanel.windowTitlePlaceholder"),
            &s.window_title,
            |s| &s.window_title,
            |s| &mut s.window_title,
            commit_window_title,
        ))
        .child(
            row()
                .w_full()
                .gap(design::SP_XL)
                .flex_wrap()
                .items_start()
                .children(vec![
                    cell(advanced_text_field(
                        k,
                        tr(s, "controlPanel.windowWidth"),
                        tr(s, "controlPanel.windowSizePlaceholder"),
                        &s.window_width,
                        |s| &s.window_width,
                        |s| &mut s.window_width,
                        commit_window_width,
                    )),
                    cell(advanced_text_field(
                        k,
                        tr(s, "controlPanel.windowHeight"),
                        tr(s, "controlPanel.windowSizePlaceholder"),
                        &s.window_height,
                        |s| &s.window_height,
                        |s| &mut s.window_height,
                        commit_window_height,
                    )),
                ]),
        );
    if matches!(s.tab, SessionKind::Desktop) {
        content = content.child(background_color(s, k, &|key| tr(s, key)));
    }
    content.child(
        col()
            .w_full()
            .gap(0.0)
            .child(switch_row(
                k,
                tr(s, "sessionBehavior.alwaysOnTop"),
                s.config.always_on_top.unwrap_or(false),
                |s| {
                    flip(&mut s.config.always_on_top, false);
                    s.save_config();
                },
            ))
            .child(switch_row(
                k,
                tr(s, "sessionBehavior.fullScreen"),
                s.config.fullscreen.unwrap_or(false),
                |s| {
                    flip(&mut s.config.fullscreen, false);
                    s.save_config();
                },
            ))
            .child(switch_row(
                k,
                tr(s, "sessionBehavior.borderless"),
                s.config.borderless.unwrap_or(false),
                |s| {
                    flip(&mut s.config.borderless, false);
                    s.save_config();
                },
            ))
            .child(switch_row(
                k,
                tr(s, "sessionBehavior.rememberWindowPosition"),
                s.remember_position,
                |s| s.toggle_remember_position(),
            )),
    )
}

fn advanced_recording_content(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> El {
    let mut content = col().w_full().gap(design::SP_SM).child(switch_row(
        k,
        tr(s, "sessionBehavior.recordFeed"),
        s.config.record.unwrap_or(false),
        |s| {
            flip(&mut s.config.record, false);
            s.save_config();
        },
    ));
    if s.config.record.unwrap_or(false) {
        content = content
            .child(
                row()
                    .w_full()
                    .gap(design::SP_SM)
                    .center_y()
                    .child(
                        text(
                            s.config
                                .record_path
                                .as_deref()
                                .unwrap_or_else(|| tr(s, "sessionBehavior.defaultVideosFolder")),
                        )
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .truncate()
                        .grow(1.0),
                    )
                    .child(folder_button(
                        s,
                        k,
                        tr(s, "sessionBehavior.change"),
                        |s, path| {
                            s.set_record_path(path.to_string_lossy().to_string());
                        },
                    )),
            )
            .child(field(
                tr(s, "sessionBehavior.recordFormat"),
                select_control(
                    s,
                    k,
                    layer,
                    "record_format",
                    RECORD_FORMAT_OPTIONS,
                    s.config.record_format.as_deref().unwrap_or("mkv"),
                    tr(s, "sessionBehavior.recordFormat"),
                    170.0,
                ),
                k,
            ))
            .child(record_time_limit_field(s, k))
            .child(switch_row(
                k,
                tr(s, "sessionBehavior.recordNoPlayback"),
                s.config.record_no_playback.unwrap_or(false),
                |s| {
                    flip(&mut s.config.record_no_playback, false);
                    s.save_config();
                },
            ))
            .child(switch_row(
                k,
                tr(s, "sessionBehavior.noWindow"),
                s.config.no_window.unwrap_or(false),
                |s| {
                    flip(&mut s.config.no_window, false);
                    s.save_config();
                },
            ))
            .child(switch_row(
                k,
                tr(s, "sessionBehavior.noVideoPlayback"),
                s.config.no_video_playback.unwrap_or(false),
                |s| {
                    flip(&mut s.config.no_video_playback, false);
                    s.save_config();
                },
            ))
            .child(switch_row(
                k,
                tr(s, "sessionBehavior.noAudioPlayback"),
                s.config.no_audio_playback.unwrap_or(false),
                |s| {
                    flip(&mut s.config.no_audio_playback, false);
                    s.save_config();
                },
            ));
    }
    content
}

fn advanced_audio_content(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> El {
    col()
        .w_full()
        .gap(design::SP_SM)
        .child(switch_row(
            k,
            tr(s, "sessionBehavior.forwardAudio"),
            s.config.audio_enabled.unwrap_or(true),
            |s| {
                flip(&mut s.config.audio_enabled, true);
                s.save_config();
            },
        ))
        .child(
            row()
                .w_full()
                .gap(design::SP_XL)
                .flex_wrap()
                .items_start()
                .children(vec![
                    cell(field(
                        tr(s, "sessionBehavior.audioCodec"),
                        select_control(
                            s,
                            k,
                            layer,
                            "audio",
                            AUDIO_CODEC,
                            s.config.audio_codec.as_deref().unwrap_or("auto"),
                            tr(s, "sessionBehavior.audioCodec"),
                            170.0,
                        ),
                        k,
                    )),
                    cell(field(
                        tr(s, "sessionBehavior.audioBitRate"),
                        select_control(
                            s,
                            k,
                            layer,
                            "audio_bit_rate",
                            AUDIO_BIT_RATE_OPTIONS,
                            s.config.audio_bit_rate.as_deref().unwrap_or("default"),
                            tr(s, "sessionBehavior.audioBitRate"),
                            170.0,
                        ),
                        k,
                    )),
                ]),
        )
        .child(field(
            tr(s, "sessionBehavior.audioSource"),
            select_control(
                s,
                k,
                layer,
                "audio_source",
                AUDIO_SOURCE_OPTIONS,
                s.config.audio_source.as_deref().unwrap_or("output"),
                tr(s, "sessionBehavior.audioSource"),
                220.0,
            ),
            k,
        ))
        .child(audio_buffer_field(s, k))
}

fn advanced_device_content(s: &Ui, k: &Kit) -> El {
    col()
        .w_full()
        .gap(0.0)
        .child(switch_row(
            k,
            tr(s, "sessionBehavior.stayAwake"),
            s.config.stay_awake.unwrap_or(false),
            |s| {
                flip(&mut s.config.stay_awake, false);
                s.save_config();
            },
        ))
        .child(switch_row(
            k,
            tr(s, "sessionBehavior.keepActive"),
            s.config.keep_active.unwrap_or(false),
            |s| {
                flip(&mut s.config.keep_active, false);
                s.save_config();
            },
        ))
        .child(switch_row(
            k,
            tr(s, "sessionBehavior.screenOff"),
            s.config.turn_off.unwrap_or(false),
            |s| {
                flip(&mut s.config.turn_off, false);
                s.save_config();
            },
        ))
        .child(switch_row(
            k,
            tr(s, "sessionBehavior.disableScreensaver"),
            s.config.disable_screensaver.unwrap_or(false),
            |s| {
                flip(&mut s.config.disable_screensaver, false);
                s.save_config();
            },
        ))
        .child(switch_row(
            k,
            tr(s, "sessionBehavior.powerOffOnClose"),
            s.config.power_off_on_close.unwrap_or(false),
            |s| {
                flip(&mut s.config.power_off_on_close, false);
                s.save_config();
            },
        ))
        .child(screen_off_timeout_field(s, k))
}

fn advanced_app_content(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> El {
    col()
        .w_full()
        .gap(design::SP_LG)
        .child(advanced_text_field(
            k,
            tr(s, "sessionBehavior.startApp"),
            tr(s, "controlPanel.startAppPlaceholder"),
            &s.start_app,
            |s| &s.start_app,
            |s| &mut s.start_app,
            commit_start_app,
        ))
        .child(field(
            tr(s, "sessionBehavior.startAppPick"),
            start_app_picker(s, k, layer),
            k,
        ))
}

fn advanced_debug_content(s: &Ui, k: &Kit) -> El {
    col()
        .w_full()
        .gap(0.0)
        .child(switch_row(
            k,
            tr(s, "sessionBehavior.showTouches"),
            s.config.show_touches.unwrap_or(false),
            |s| {
                flip(&mut s.config.show_touches, false);
                s.save_config();
            },
        ))
        .child(switch_row(
            k,
            tr(s, "sessionBehavior.printFps"),
            s.config.print_fps.unwrap_or(false),
            |s| {
                flip(&mut s.config.print_fps, false);
                s.save_config();
            },
        ))
        .child(advanced_switches(s, k))
}

fn advanced_content(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> El {
    // Three user groups; debug stays in developer mode.
    let groups = [
        ("picture", "session.advancedPicture"),
        ("window", "session.advancedWindow"),
        ("device", "session.advancedDevice"),
        ("debug", "session.advancedDebug"),
    ];
    let mut list = col().w_full().gap(design::SP_HAIR);
    for (key, title_key) in groups {
        // Debug options are developer-only.
        if key == "debug" && !s.dev_mode {
            continue;
        }
        let open = s.advanced_group.as_deref() == Some(key);
        let content = if open {
            match key {
                "picture" => {
                    let picture = grid(advanced_display_fields(s, k, layer));
                    let encoding = advanced_encoding_content(s, k, layer);
                    col()
                        .w_full()
                        .gap(design::SP_XL)
                        .child(picture)
                        .child(encoding)
                }
                "window" => {
                    let window = advanced_window_content(s, k);
                    let recording = advanced_recording_content(s, k, layer);
                    let audio = advanced_audio_content(s, k, layer);
                    col()
                        .w_full()
                        .gap(design::SP_XL)
                        .child(window)
                        .child(section_heading(k, tr(s, "session.advancedRecording")))
                        .child(recording)
                        .child(section_heading(k, tr(s, "session.advancedAudio")))
                        .child(audio)
                }
                "device" => {
                    let device = advanced_device_content(s, k);
                    let app = advanced_app_content(s, k, layer);
                    col()
                        .w_full()
                        .gap(design::SP_XL)
                        .child(device)
                        .child(section_heading(k, tr(s, "session.advancedApp")))
                        .child(app)
                }
                _ => advanced_debug_content(s, k),
            }
        } else {
            col()
        };
        list = list.child(advanced_group_section(
            k,
            key,
            tr(s, title_key),
            content,
            open,
        ));
    }
    list
}

fn input_switches(s: &Ui, k: &Kit) -> El {
    let mut cells = Vec::new();
    match s.tab {
        SessionKind::Mirror => {
            cells.push(col().grow(1.0).min_w(0.0).child(switch_row(
                k,
                tr(s, "controlPanel.hidKeyboard"),
                s.config.hid_keyboard.unwrap_or(false),
                |s| {
                    flip(&mut s.config.hid_keyboard, false);
                    s.save_config();
                },
            )));
            cells.push(col().grow(1.0).min_w(0.0).child(switch_row(
                k,
                tr(s, "controlPanel.hidMouse"),
                s.config.hid_mouse.unwrap_or(false),
                |s| {
                    flip(&mut s.config.hid_mouse, false);
                    s.save_config();
                },
            )));
            cells.push(col().grow(1.0).min_w(0.0).child(switch_row(
                k,
                tr(s, "controlPanel.pureHid"),
                s.config.otg_pure.unwrap_or(false),
                |s| {
                    flip(&mut s.config.otg_pure, false);
                    s.save_config();
                },
            )));
        }
        SessionKind::Camera => {
            cells.push(col().grow(1.0).min_w(0.0).child(switch_row(
                k,
                tr(s, "controlPanel.cameraTorch"),
                s.config.camera_torch.unwrap_or(false),
                |s| {
                    flip(&mut s.config.camera_torch, false);
                    s.save_config();
                },
            )));
        }
        SessionKind::Desktop => {
            cells.push(col().grow(1.0).min_w(0.0).child(switch_row(
                k,
                tr(s, "controlPanel.hidKeyboard"),
                s.config.hid_keyboard.unwrap_or(false),
                |s| {
                    flip(&mut s.config.hid_keyboard, false);
                    s.save_config();
                },
            )));
            cells.push(col().grow(1.0).min_w(0.0).child(switch_row(
                k,
                tr(s, "controlPanel.hidMouse"),
                s.config.hid_mouse.unwrap_or(false),
                |s| {
                    flip(&mut s.config.hid_mouse, false);
                    s.save_config();
                },
            )));
        }
    }
    // Pure HID (OTG) replaces the HID keyboard/mouse pair; hide the pair.
    if s.tab == SessionKind::Mirror && s.config.otg_pure.unwrap_or(false) {
        cells.drain(..2);
    }
    col().w_full().gap(design::SP_HAIR).children(cells)
}

fn settings_card(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> El {
    let header = row()
        .w_full()
        .center_y()
        .justify_between()
        .child(
            text(tr(s, "controlPanel.engineConfiguration"))
                .font(k.ty.body_medium)
                .color(k.c.text_base),
        )
        .child(row());
    let groups = col()
        .w_full()
        .gap(design::SP_2XL)
        .child(
            col()
                .w_full()
                .gap(design::SP_MD)
                .child(section_heading(k, tr(s, "session.pictureGroup")))
                .child(grid(essential_fields(s, k, layer))),
        )
        .child(
            col()
                .w_full()
                .gap(design::SP_XS)
                .child(section_heading(k, tr(s, "settings.inputGroup")))
                .child(input_switches(s, k)),
        );
    let mut body = col().w_full().child(groups).child(advanced_toggle(s, k));
    if s.advanced_open {
        body = body.child(advanced_content(s, k, layer));
    }
    // Without a core no option can take effect: dim the card so the session
    // panel's install action leads.
    let blocked = matches!(
        session_state(s),
        SessionState::NoCore | SessionState::Downloading
    );
    design::card(k)
        .key("settings-card")
        .opacity(if blocked { 0.5 } else { 1.0 })
        .instant_changes()
        .mt(design::SP_LG)
        .child(header)
        .child(
            col()
                .w_full()
                .mt(design::SP_XL)
                .gap(design::SP_XL)
                .child(body),
        )
}

fn page_header(s: &Ui, k: &Kit) -> El {
    let title = design::title();
    let running = s.running.get(&s.config.device).copied().unwrap_or(false);
    let (title_key, sub_key) = if running {
        ("session.nextTitle", "session.nextLaunch")
    } else {
        ("session.newTitle", "session.newSubtitle")
    };
    col()
        .w_full()
        .gap(design::SP_XS)
        .mb(design::SP_LG)
        .child(text(tr(s, title_key)).font(title).color(k.c.text_base))
        .child(text(tr(s, sub_key)).font(k.ty.ui).color(k.c.text_muted))
}

fn mode_row(s: &Ui, k: &Kit) -> El {
    let kinds = [
        SessionKind::Mirror,
        SessionKind::Camera,
        SessionKind::Desktop,
    ];
    let mut tabs = row()
        .key("mode-row")
        .w_full()
        .h(design::ROW_MD)
        .padding(design::SP_HAIR)
        .gap(design::SP_HAIR)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
        .radius(k.radius.md)
        .role("radiogroup")
        .label(tr(s, "controlPanel.captureSource"));
    for kind in kinds {
        let selected = s.tab == kind;
        let (label, icon, key) = match kind {
            SessionKind::Mirror => (tr(s, "controlPanel.screen"), &icons::PHONE, "mode-mirror"),
            SessionKind::Camera => (tr(s, "controlPanel.camera"), &icons::CAMERA, "mode-camera"),
            SessionKind::Desktop => (
                tr(s, "controlPanel.desktop"),
                &icons::MONITOR,
                "mode-desktop",
            ),
        };
        let tab = col()
            .grow(1.0)
            .h_full()
            .justify_between()
            .radius(k.radius.sm)
            .fill(if selected {
                k.c.layer_02
            } else {
                rune::Color::TRANSPARENT
            })
            .focusable(true)
            .role("radio")
            .label(label)
            .checked(selected)
            .on_press(move |s: &mut Ui| {
                // An open dropdown is anchored to controls that are about to unmount.
                s.open_select = None;
                s.set_tab(kind);
                s.advanced_open = false;
                s.advanced_group = None;
            })
            .child(
                row()
                    .w_full()
                    .grow(1.0)
                    .center()
                    .gap(design::SP_SM)
                    .child(rune::icon(icon, 14.0).color(if selected {
                        k.c.icon_base
                    } else {
                        k.c.icon_muted
                    }))
                    .child(
                        text(label)
                            .font(if selected { k.ty.ui_medium } else { k.ty.ui })
                            .color(if selected {
                                k.c.text_base
                            } else {
                                k.c.text_muted
                            }),
                    ),
            )
            .child(el().h(2.0).w_full().fill(if selected {
                k.c.bg_accent
            } else {
                rune::Color::TRANSPARENT
            }));
        tabs = tabs.child(k.interactive(tab).key(key));
    }
    // The tab names the mode; no line repeating it underneath.
    col().w_full().mb(design::SP_LG).child(tabs)
}

fn has_device(s: &Ui) -> bool {
    !s.config.device.is_empty()
        && (s.devices.iter().any(|d| d.serial == s.config.device)
            || s.running.contains_key(&s.config.device))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SessionState {
    NoDevice,
    NoCore,
    Downloading,
    Ready,
    Running,
}

fn session_state(s: &Ui) -> SessionState {
    if s.running.get(&s.config.device).copied().unwrap_or(false) {
        return SessionState::Running;
    }
    if s.download.active {
        return SessionState::Downloading;
    }
    if s.scrcpy_ok == Some(false) {
        return SessionState::NoCore;
    }
    if !has_device(s) {
        return SessionState::NoDevice;
    }
    SessionState::Ready
}

fn selected_device_label(s: &Ui) -> String {
    s.devices
        .iter()
        .find(|d| d.serial == s.config.device)
        .map(|d| d.label().to_string())
        .unwrap_or_else(|| s.config.device.clone())
}

fn selected_device_transport(s: &Ui) -> &'static str {
    if is_wireless_serial(&s.config.device) {
        tr(s, "sidebar.wifi")
    } else {
        tr(s, "sidebar.usb")
    }
}

fn session_mode_label(s: &Ui, mode: SessionKind) -> &'static str {
    match mode {
        SessionKind::Mirror => tr(s, "session.modeMirror"),
        SessionKind::Camera => tr(s, "session.modeCamera"),
        SessionKind::Desktop => tr(s, "session.modeDesktop"),
    }
}

fn session_picture(s: &Ui, mode: SessionKind, config: &ScrcpyConfig) -> String {
    match mode {
        SessionKind::Mirror => format!(
            "{} · {} {}",
            display_option(&s.locale, "res", config.res.as_deref().unwrap_or("0")),
            display_option(
                &s.locale,
                "fps",
                &config
                    .fps
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "Auto".into()),
            ),
            tr(s, "session.fpsUnit"),
        ),
        SessionKind::Camera => format!(
            "{} · {}",
            display_option(&s.locale, "lens", &lens_current(config)),
            display_option(
                &s.locale,
                "aspect",
                config.camera_ar.as_deref().unwrap_or("0")
            ),
        ),
        SessionKind::Desktop => format!(
            "{}×{} · {} DPI",
            config.vd_width.unwrap_or(1920),
            config.vd_height.unwrap_or(1080),
            config.vd_dpi.unwrap_or(420)
        ),
    }
}

fn session_encoding(config: &ScrcpyConfig) -> String {
    format!(
        "{} Mbps · {}",
        config.bitrate.unwrap_or(8),
        config.codec.clone().unwrap_or_else(|| "h264".into())
    )
}

#[allow(dead_code)]
fn kv_row(k: &Kit, label: &str, value: String) -> El {
    row()
        .w_full()
        .gap(design::SP_SM)
        .center_y()
        .pt(design::SP_SM)
        .pb(design::SP_SM)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_muted)
        .child(
            text(label.to_string())
                .font(k.ty.small)
                .color(k.c.text_muted),
        )
        .child(row().grow(1.0))
        .child(
            text(value)
                .font(k.ty.small)
                .color(k.c.text_base)
                .dir(rune::Direction::Ltr)
                .truncate(),
        )
}

fn check_row(k: &Kit, label: String, ok: bool) -> El {
    row()
        .w_full()
        .mt(design::SP_SM)
        .gap(design::SP_SM)
        .center_y()
        // Shape as well as colour carries the state.
        .child(
            rune::icon(if ok { k.glyph.check } else { k.glyph.circle_x }, 12.0).color(if ok {
                k.c.success.fg
            } else {
                k.c.warning.fg
            }),
        )
        .child(
            text(label)
                .font(k.ty.small)
                .color(if ok { k.c.text_muted } else { k.c.warning.fg })
                .truncate(),
        )
}

fn connect_steps(s: &Ui, k: &Kit) -> El {
    let steps = [
        "session.stepUsb",
        "session.stepPlug",
        "session.stepAuthorize",
    ];
    let mut list = col().w_full().gap(design::SP_SM).mt(design::SP_MD);
    for (index, key) in steps.into_iter().enumerate() {
        list = list.child(
            row()
                .w_full()
                .gap(design::SP_SM)
                .items_start()
                .child(
                    el().size(16.0, 16.0)
                        .radius(8.0)
                        .fill(k.c.info.bg)
                        .center()
                        .child(
                            text((index + 1).to_string())
                                .font(k.ty.small_medium)
                                .color(k.c.info.fg),
                        ),
                )
                .child(
                    text(tr(s, key))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .wrap(),
                ),
        );
    }
    list
}

fn session_device_row(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> El {
    let avatar = el()
        .size(28.0, 28.0)
        .radius(6.0)
        .fill(k.c.layer_03)
        .center()
        .child(rune::icon(&icons::PHONE, 15.0).color(k.c.icon_base));
    let trigger = IconButton::new(&icons::MORE)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Regular)
        .label(tr(s, "session.deviceMenu"))
        .on_press(|s: &mut Ui| {
            s.device_menu_open = true;
            s.open_select = None;
        })
        .build(k)
        .key("device-menu-trigger");
    let trigger = Menu::new("device-menu")
        .label(tr(s, "session.deviceMenu"))
        .trigger(trigger)
        .open(s.device_menu_open)
        .item(
            MenuItem::new(tr(s, "device.disconnect"))
                .danger(true)
                .on_select(|s: &mut Ui| {
                    s.device_menu_open = false;
                    s.request_disconnect();
                }),
        )
        .on_close(|s: &mut Ui| s.device_menu_open = false)
        .build(k, layer);
    row()
        .w_full()
        .gap(design::SP_SM)
        .center_y()
        .pt(design::SP_MD)
        .pb(design::SP_MD)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_muted)
        .child(avatar)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(selected_device_label(s))
                        .font(k.ty.ui_medium)
                        .color(k.c.text_base)
                        .truncate(),
                )
                // The serial is a tooltip, not a second name.
                .child(
                    text(selected_device_transport(s).to_string())
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .truncate()
                        .help(s.config.device.clone()),
                ),
        )
        .child(trigger)
}

fn session_panel(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> El {
    let state = session_state(s);
    let head = row().w_full().gap(design::SP_SM).center_y().child(
        text(tr(s, "session.title"))
            .font(k.ty.ui_medium)
            .color(k.c.text_base),
    );
    let mut panel = design::panel(k).key("session-panel").w(260.0).child(head);

    match state {
        SessionState::NoDevice => {
            panel = panel
                .child(
                    el().size(design::ICON_TILE, design::ICON_TILE)
                        .radius(8.0)
                        .mt(design::SP_LG)
                        .fill(k.c.layer_03)
                        .center()
                        .child(rune::icon(&icons::PHONE, 18.0).color(k.c.icon_muted)),
                )
                .child(
                    text(tr(s, "ui.noDevice"))
                        .font(k.ty.body_medium)
                        .color(k.c.text_base)
                        .mt(design::SP_MD),
                )
                .child(
                    text(tr(s, "device.emptyBody"))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .mt(design::SP_XS)
                        .wrap(),
                )
                .child(connect_steps(s, k))
                .child(
                    Button::new(tr(s, "sidebar.connect"))
                        .variant(ButtonVariant::Contrast)
                        .control_size(ControlSize::ExtraLarge)
                        .on_press(|s: &mut Ui| s.connect_open = true)
                        .build(k)
                        .w_full()
                        .mt(design::SP_LG)
                        .key("session-cta"),
                )
                .child(
                    Button::new(tr(s, "sidebar.refresh"))
                        .variant(ButtonVariant::Outline)
                        .control_size(ControlSize::Regular)
                        .on_press(|s: &mut Ui| s.refresh_devices())
                        .build(k)
                        .w_full()
                        .mt(design::SP_SM),
                )
                .child(
                    text(tr(s, "session.noDeviceHint"))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .mt(design::SP_MD)
                        .wrap(),
                );
        }
        SessionState::Downloading => {
            panel = panel
                .child(session_device_row(s, k, layer))
                .child(
                    Progress::new(Some(s.download.percent as f32 / 100.0))
                        .label(tr(s, "session.downloading"))
                        .show_value()
                        .build(k)
                        .mt(design::SP_LG),
                )
                .child(
                    text(tr(s, "session.downloadBody"))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .mt(design::SP_SM)
                        .wrap(),
                )
                .child(
                    Button::new(tr(s, "session.downloading"))
                        .variant(ButtonVariant::Loading)
                        .control_size(ControlSize::ExtraLarge)
                        .build(k)
                        .w_full()
                        .mt(design::SP_LG)
                        .key("session-cta"),
                );
        }
        SessionState::NoCore => {
            panel = panel
                .child(session_device_row(s, k, layer))
                .child(
                    el().size(design::ICON_TILE, design::ICON_TILE)
                        .radius(8.0)
                        .mt(design::SP_LG)
                        .fill(k.c.warning.bg)
                        .border(0.5, k.c.warning.border)
                        .center()
                        .child(rune::icon(k.glyph.circle_x, 18.0).color(k.c.warning.fg)),
                )
                .child(
                    text(tr(s, "session.noCoreTitle"))
                        .font(k.ty.ui_medium)
                        .color(k.c.text_base)
                        .mt(design::SP_MD),
                )
                .child(
                    text(tr(s, "session.noCoreBody"))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .mt(design::SP_XS)
                        .wrap(),
                )
                .child(
                    Button::new(tr(s, "header.installCore"))
                        .variant(ButtonVariant::Contrast)
                        .control_size(ControlSize::ExtraLarge)
                        .on_press(|s: &mut Ui| s.download_scrcpy())
                        .build(k)
                        .w_full()
                        .mt(design::SP_LG)
                        .key("session-cta"),
                )
                .child(
                    folder_button(s, k, tr(s, "header.selectFolder"), |s, path| {
                        s.set_scrcpy_path(Some(path.to_string_lossy().to_string()));
                    })
                    .w_full()
                    .mt(design::SP_SM)
                    .key("session-choose-folder"),
                )
                .child(
                    text(tr(s, "session.noCoreHint"))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .mt(design::SP_MD)
                        .wrap(),
                );
        }
        SessionState::Running => {
            let device = s.config.device.clone();
            let snapshot = s.session_snapshots.get(&device);
            let mode = snapshot.map(|snap| snap.mode).unwrap_or(s.tab);
            let config = snapshot.map(|snap| &snap.config).unwrap_or(&s.config);
            panel = panel
                .child(
                    text(
                        s.session_elapsed(&device)
                            .map(hms)
                            .unwrap_or_else(|| "00:00:00".into()),
                    )
                    .font(design::timer())
                    .color(k.c.text_base)
                    .dir(rune::Direction::Ltr)
                    .mt(design::SP_LG),
                )
                .child(
                    row()
                        .w_full()
                        .gap(design::SP_SM)
                        .center_y()
                        .mt(design::SP_HAIR)
                        .child(el().size(5.0, 5.0).radius(2.5).fill(k.c.success.fg))
                        .child(
                            text(tr(s, "device.live"))
                                .font(k.ty.small_medium)
                                .color(k.c.success.fg),
                        ),
                )
                // Device and status only; the launched parameters are a tooltip.
                .child(
                    text(format!(
                        "{} · {}",
                        session_picture(s, mode, config),
                        tr(s, quality_key(config.bitrate.unwrap_or(8)))
                    ))
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .mt(design::SP_SM)
                    .help(session_encoding(config))
                    .key("session-quality"),
                )
                .child(session_device_row(s, k, layer).help(format!(
                    "{} · {} · {}",
                    session_mode_label(s, mode),
                    session_picture(s, mode, config),
                    session_encoding(config)
                )))
                .child(el().h(16.0))
                .child(
                    Button::new(tr(s, "controlPanel.stopSession"))
                        .variant(ButtonVariant::Danger)
                        .control_size(ControlSize::ExtraLarge)
                        .on_press(move |s: &mut Ui| s.stop_session(&device))
                        .build(k)
                        .w_full()
                        .key("session-cta"),
                )
                .child(
                    Button::new(tr(s, "session.recenter"))
                        .variant(ButtonVariant::Outline)
                        .control_size(ControlSize::Large)
                        .on_press(move |s: &mut Ui| {
                            let _ = commands::recenter_scrcpy_window(
                                s.state.clone(),
                                s.config.device.clone(),
                            );
                        })
                        .build(k)
                        .w_full()
                        .mt(design::SP_SM)
                        .key("session-recenter"),
                )
                .child(shortcuts_button(s, k))
                .child(
                    text(tr(s, "session.shortcutRecenter"))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .mt(design::SP_MD)
                        .wrap(),
                );
        }
        SessionState::Ready => {
            let label = match s.tab {
                SessionKind::Mirror => tr(s, "controlPanel.startMission"),
                SessionKind::Camera => tr(s, "controlPanel.engageCamera"),
                SessionKind::Desktop => tr(s, "controlPanel.ejectToDesktop"),
            };
            panel = panel
                // The launch column already shows every chosen parameter; the
                // panel keeps only the device, problems and the action.
                .child(session_device_row(s, k, layer));
            if s.scrcpy_ok == Some(false) {
                panel = panel.child(check_row(k, tr(s, "session.checkCore").to_string(), false));
            }
            panel = panel
                .child(el().h(16.0))
                .child(
                    Button::new(label)
                        .variant(ButtonVariant::Contrast)
                        .control_size(ControlSize::ExtraLarge)
                        .on_press(|s: &mut Ui| s.start_session())
                        .build(k)
                        .w_full()
                        .key("session-cta"),
                )
                .child(shortcuts_button(s, k));
        }
    }
    panel
}

fn hms(duration: std::time::Duration) -> String {
    let seconds = duration.as_secs();
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    )
}

/// One sentence and one button for each first-run blocker.
fn first_run_guide(s: &Ui, k: &Kit) -> Option<El> {
    let (key, body, button, action): (&str, &str, &str, fn(&mut Ui)) =
        if s.scrcpy_ok == Some(false) && !s.download.active {
            (
                "guide-core",
                tr(s, "session.noCoreBody"),
                tr(s, "header.installCore"),
                |s| s.download_scrcpy(),
            )
        } else if !s.unauthorized.is_empty() {
            (
                "guide-authorize",
                tr(s, "guide.authorizeBody"),
                tr(s, "sidebar.refresh"),
                |s| s.refresh_devices(),
            )
        } else {
            (
                "guide-debugging",
                tr(s, "guide.debuggingBody"),
                tr(s, "sidebar.refresh"),
                |s| s.refresh_devices(),
            )
        };
    Some(
        col()
            .key(key)
            .w_full()
            .gap(design::SP_MD)
            .mt(design::SP_XL)
            .child(text(body).font(k.ty.ui).color(k.c.text_base).wrap())
            .child(
                Button::new(button)
                    .variant(ButtonVariant::Contrast)
                    .control_size(ControlSize::Large)
                    .on_press(move |s: &mut Ui| action(s))
                    .build(k)
                    .key("guide-action"),
            ),
    )
}

fn empty_main(s: &Ui, k: &Kit) -> El {
    let steps = [
        ("01", "session.stepUsb"),
        ("02", "session.stepPlug"),
        ("03", "session.stepAuthorize"),
    ];
    let mut step_cells = Vec::new();
    for (number, key) in steps {
        step_cells.push(
            col()
                .grow(1.0)
                .min_w(180.0)
                .gap(design::SP_XS)
                .child(text(number).font(k.ty.small_medium).color(k.c.text_accent))
                .child(text(tr(s, key)).font(k.ty.ui).color(k.c.text_base).wrap()),
        );
    }
    let mut strip = design::card(k)
        .key("empty-main")
        .max_w(720.0)
        .child(
            text(tr(s, "session.connectTitle"))
                .font(design::title())
                .color(k.c.text_base),
        )
        .child(
            text(tr(s, "session.connectBody"))
                .font(k.ty.ui)
                .color(k.c.text_muted)
                .mt(design::SP_XS)
                .wrap(),
        )
        .child(
            row()
                .w_full()
                .flex_wrap()
                .gap(design::SP_XL)
                .mt(design::SP_2XL)
                .children(step_cells),
        )
        .child(
            row()
                .w_full()
                .gap(design::SP_SM)
                .mt(design::SP_2XL)
                .child(
                    Button::new(tr(s, "sidebar.wirelessConnect"))
                        .variant(ButtonVariant::Contrast)
                        .control_size(ControlSize::ExtraLarge)
                        .on_press(|s: &mut Ui| s.connect_open = true)
                        .build(k)
                        .key("device-connect"),
                )
                .child(
                    Button::new(tr(s, "sidebar.refresh"))
                        .variant(ButtonVariant::Outline)
                        .control_size(ControlSize::ExtraLarge)
                        .on_press(|s: &mut Ui| s.refresh_devices())
                        .build(k),
                ),
        );
    if s.download.active {
        strip = strip.child(
            Progress::new(Some(s.download.percent as f32 / 100.0))
                .label(tr(s, "session.downloading"))
                .show_value()
                .build(k)
                .mt(design::SP_XL),
        );
    } else if s.scrcpy_ok == Some(false) {
        strip = strip.child(
            row()
                .w_full()
                .gap(design::SP_SM)
                .center_y()
                .mt(design::SP_XL)
                .child(rune::icon(k.glyph.circle_x, 14.0).color(k.c.warning.fg))
                .child(
                    text(tr(s, "session.missingCoreLink"))
                        .font(k.ty.small)
                        .color(k.c.warning.fg)
                        .grow(1.0),
                )
                .child(
                    Button::new(tr(s, "header.installCore"))
                        .variant(ButtonVariant::Outline)
                        .control_size(ControlSize::Small)
                        .on_press(|s: &mut Ui| s.download_scrcpy())
                        .build(k),
                ),
        );
    }
    if let Some(guide) = first_run_guide(s, k) {
        strip = strip.child(guide);
    }
    strip
}

#[allow(dead_code)]
fn console_strip(s: &Ui, k: &Kit) -> El {
    let preview = s
        .logs
        .last()
        .map(|(_, line)| line.clone())
        .unwrap_or_default();
    let preview_text = text(preview)
        .font(k.ty.mono)
        .color(k.c.text_muted)
        .dir(rune::Direction::Ltr)
        .truncate()
        .grow(1.0);
    let preview_text = if s.console_open {
        preview_text
    } else {
        preview_text.live_region(LiveRegion::Polite)
    };
    let header = row()
        .key("console-toggle")
        .w_full()
        .h(design::ROW_LG)
        .px(design::SP_3XL)
        .gap(design::SP_MD)
        .center_y()
        .label(tr(s, "logPanel.log"))
        .expanded(s.console_open)
        .focusable(true)
        .role("button")
        .on_press(|s: &mut Ui| s.console_open = !s.console_open)
        .child(rune::icon(&glyphs::FILE_CODE, 14.0).color(k.c.icon_muted))
        .child(
            text(tr(s, "logPanel.log"))
                .font(k.ty.small_medium)
                .color(k.c.text_muted),
        )
        .child(preview_text)
        .child(
            rune::icon(
                if s.console_open {
                    k.glyph.chevron_up
                } else {
                    k.glyph.chevron_down
                },
                16.0,
            )
            .color(k.c.icon_muted),
        );
    let header = k.interactive(header);
    let mut strip = col()
        .key("console")
        .w_full()
        .fill(k.c.bg_deep)
        .child(el().h(1.0).w_full().fill(k.c.border_muted))
        .child(header);
    if s.console_open {
        let mut logs = col().key("console-lines").w_full().gap(design::SP_HAIR);
        for (i, (time, line)) in s.logs.iter().enumerate() {
            let mut entry = row().key(format!("log-{i}")).gap(design::SP_MD);
            if i + 1 == s.logs.len() {
                entry = entry.live_region(LiveRegion::Polite);
            }
            entry = entry
                .child(
                    text(time.clone())
                        .font(k.ty.mono)
                        .color(k.c.text_muted)
                        .dir(rune::Direction::Ltr),
                )
                .child(
                    text(line.clone())
                        .font(k.ty.mono)
                        .color(k.c.text_muted)
                        .dir(rune::Direction::Ltr)
                        .truncate(),
                );
            logs = logs.child(entry);
        }
        let logs = logs
            .scroll(ScrollSpec { stick_bottom: true })
            .h(180.0)
            .min_h(0.0);
        let body = col()
            .w_full()
            .max_w(1200.0)
            .self_center()
            .gap(design::SP_SM)
            .child(
                row()
                    .w_full()
                    .child(row().grow(1.0))
                    .child(
                        CopyButton::new(
                            s.logs
                                .iter()
                                .map(|(ts, line)| format!("{ts} {line}"))
                                .collect::<Vec<_>>()
                                .join("\n"),
                        )
                        .build(k)
                        .key("console-copy"),
                    )
                    .child(
                        Button::new(tr(s, "logPanel.report"))
                            .variant(ButtonVariant::GhostMuted)
                            .control_size(ControlSize::Small)
                            .on_press(|s: &mut Ui| s.export_report())
                            .build(k)
                            .key("console-export"),
                    )
                    .child(
                        Button::new(tr(s, "logPanel.clear"))
                            .variant(ButtonVariant::GhostMuted)
                            .control_size(ControlSize::Small)
                            .on_press(|s: &mut Ui| s.logs.clear())
                            .build(k)
                            .key("console-clear"),
                    ),
            )
            .child(logs)
            .child(
                TextInput::new(&s.command)
                    .label(tr(s, "logPanel.terminalPlaceholder"))
                    .placeholder(tr(s, "logPanel.terminalPlaceholder"))
                    .width(None)
                    .on_edit(|s: &mut Ui| &mut s.command)
                    .on_submit(|s: &mut Ui, _| {
                        let cmd = s.command.text.clone();
                        s.run_command(cmd);
                        s.command.replace_text("");
                    })
                    .build(k)
                    .key("console-input"),
            );
        strip = strip.child(
            col()
                .w_full()
                .px(design::SP_3XL)
                .pb(design::SP_MD)
                .child(body),
        );
    }
    strip
}

fn main_view(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> El {
    let body = if has_device(s) {
        row()
            .w_full()
            .gap(design::SP_2XL)
            .items_start()
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(page_header(s, k))
                    .child(mode_row(s, k))
                    .child(settings_card(s, k, layer)),
            )
            .child(session_panel(s, k, layer))
    } else {
        col().w_full().child(empty_main(s, k))
    };
    let scroll = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .px(design::SP_3XL)
        .pt(design::SP_3XL)
        .pb(design::SP_LG)
        .child(col().w_full().max_w(1200.0).self_center().child(body));
    col()
        .key("main")
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .fill(k.c.bg_base)
        .child(scroll)
        .children(
            (s.dev_mode || has_error_log(s))
                .then(|| console_strip(s, k))
                .into_iter()
                .collect::<Vec<_>>(),
        )
}

/// Outside developer mode the log strip appears only once something failed.
fn has_error_log(s: &Ui) -> bool {
    s.logs.iter().any(|(_, line)| {
        let l = line.to_ascii_lowercase();
        l.contains("error")
            || l.contains("failed")
            || line.contains("错误")
            || line.contains("失败")
    })
}

fn topbar(s: &Ui, k: &Kit, insets: rune::ChromeInsets) -> El {
    let dot = match s.scrcpy_ok {
        Some(true) => k.c.success.fg,
        Some(false) | None => k.c.warning.fg,
    };
    let status = if s.download.active {
        tv(
            &s.locale,
            "header.syncingComponents",
            &[("progress", &s.download.percent.to_string())],
        )
    } else if s.scrcpy_ok == Some(true) {
        tr(s, "header.scrcpyReady").to_string()
    } else if s.scrcpy_ok == Some(false) {
        // The raw backend message is English; it stays in the tooltip and log.
        tr(s, "session.noCoreTitle").to_string()
    } else {
        s.scrcpy_message.clone()
    };
    let mut status_row = row()
        .max_w(320.0)
        .gap(design::SP_SM)
        .center_y()
        .child(el().size(6.0, 6.0).radius(3.0).fill(dot));
    if s.download.active {
        status_row = status_row.child(
            el().key("sync-spinner")
                .size(12.0, 12.0)
                .center()
                .child(Spinner::new().size(12.0).color(k.c.success.fg).build(k)),
        );
    }
    status_row = status_row.child(
        text(status.clone())
            .font(k.ty.small)
            .color(k.c.text_muted)
            .truncate()
            .help(status),
    );
    // A healthy core says nothing; only problems and downloads speak.
    if s.scrcpy_ok == Some(true) && !s.download.active {
        status_row = row();
    }
    let brand = row()
        .gap(design::SP_SM)
        .center_y()
        .child(rune::icon(&icons::BRAND, 22.0))
        .child(text("ScrcpyGUI").font(k.ty.ui_medium).color(k.c.text_base));
    let settings = IconButton::new(&icons::GEAR)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Regular)
        .label(tr(s, "settings.title"))
        .on_press(|s: &mut Ui| {
            s.settings_open = !s.settings_open;
            if s.settings_open {
                // The drawer's start-app picker needs the installed-app list.
                if s.apps.is_empty() {
                    s.refresh_apps();
                }
            } else {
                s.open_select = None;
            }
        })
        .build(k)
        .key("open-settings");
    col()
        .key("topbar")
        .w_full()
        .child(
            row()
                .w_full()
                .h(design::TOPBAR_H - 1.0)
                .pl(16.0 + insets.leading)
                .pr(insets.trailing + 8.0)
                .gap(design::SP_SM)
                .center_y()
                .window_drag()
                .child(brand)
                .child(row().grow(1.0))
                .child(status_row)
                .children(s.update.as_ref().map(|info| {
                    Button::new(tv(
                        &s.locale,
                        "alerts.updateNotice",
                        &[("latest", &info.latest)],
                    ))
                    .variant(ButtonVariant::Ghost)
                    .control_size(ControlSize::Small)
                    .on_press(|s: &mut Ui| s.update_dialog_open = true)
                    .build(k)
                    .key("update-notice")
                }))
                .child(settings),
        )
        .child(el().h(1.0).w_full().fill(k.c.border_muted))
}

fn rail(s: &Ui, k: &Kit) -> El {
    let refresh = IconButton::new(&icons::ROTATE)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .label(tr(s, "sidebar.refresh"))
        .disabled(s.is_refreshing)
        .on_press(|s: &mut Ui| s.refresh_devices())
        .build(k)
        .key("refresh-devices");
    let add = IconButton::new(&icons::PLUS)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .label(tr(s, "sidebar.wirelessConnect"))
        .on_press(|s: &mut Ui| s.connect_open = true)
        .build(k)
        .key("open-connect");
    let actions = row().gap(design::SP_HAIR).child(refresh).child(add);
    let mut sidebar = Sidebar::new().header(
        SidebarHeader::new(tr(s, "sidebar.devices"))
            .action(actions)
            .build(k),
    );
    if !s.running.is_empty() {
        let stop_all = IconButton::new(&icons::POWER)
            .variant(IconButtonVariant::GhostMuted)
            .control_size(ControlSize::Small)
            .label(tr(s, "session.stopAll"))
            .on_press(|s: &mut Ui| s.stop_all_confirm = true)
            .build(k)
            .key("stop-all");
        let mut running_rows = Vec::new();
        for serial in s.running.keys() {
            let known = s.devices.iter().find(|d| d.serial == *serial);
            let label = known
                .map(|d| d.label().to_string())
                .unwrap_or_else(|| serial.clone());
            let subtitle = known
                .map(|_| {
                    let mode = s
                        .session_snapshots
                        .get(serial)
                        .map(|snap| snap.mode)
                        .unwrap_or(s.tab);
                    session_mode_label(s, mode).to_string()
                })
                .unwrap_or_else(|| tr(s, "device.live").to_string());
            let target = serial.clone();
            running_rows.push(
                SidebarRow::new(label)
                    .subtitle(subtitle)
                    .icon(&icons::PHONE)
                    .selected(s.config.device == *serial)
                    .status(RowStatus::Other(
                        el().size(6.0, 6.0).radius(3.0).fill(k.c.success.fg),
                    ))
                    .on_select(move |s: &mut Ui, _| s.select_device(target.clone()))
                    .build(k)
                    .key(format!("running-{serial}")),
            );
        }
        sidebar = sidebar.section(
            SidebarSection::new(tr(s, "session.running"))
                .key("running-section")
                .count(s.running.len())
                .action(stop_all)
                .rows(running_rows),
        );
    }
    let mut devices = Vec::new();
    if s.devices.is_empty() {
        devices.push(
            SidebarRow::new(tr(s, "sidebar.noDevicesDetected"))
                .subtitle(tr(s, "device.emptyBody"))
                .build(k)
                .key("no-devices"),
        );
    }
    for device in &s.devices {
        // A live device is already listed under "Running".
        if s.running.contains_key(&device.serial) {
            continue;
        }
        let serial = device.serial.clone();
        let transport = if is_wireless_serial(&serial) {
            tr(s, "sidebar.wifi")
        } else {
            tr(s, "sidebar.usb")
        };
        let selected = s.config.device == serial;
        let row = SidebarRow::new(device.label())
            .subtitle(transport.to_string())
            .icon(&icons::PHONE)
            .selected(selected)
            .on_select(move |s: &mut Ui, _| s.select_device(serial.clone()));
        devices.push(row.build(k).key(format!("device-{}", device.serial)));
    }
    if !devices.is_empty() {
        sidebar = sidebar.section(
            // The rail header already says "Devices"; no second title with a count.
            SidebarSection::new(tr(s, "sidebar.ready")).rows(devices),
        );
    }
    if !s.history.is_empty() {
        let mut recent = Vec::new();
        for ip in &s.history {
            let target = ip.clone();
            recent.push(
                SidebarRow::new(ip)
                    .detail(tr(s, "sidebar.connect"))
                    .on_select(move |s: &mut Ui, _| {
                        s.ip.replace_text(target.clone());
                        s.connect(target.clone());
                    })
                    .build(k)
                    .key(format!("recent-{ip}")),
            );
        }
        sidebar = sidebar.section(
            SidebarSection::new(tr(s, "sidebar.recentDevices"))
                .count(s.history.len())
                .rows(recent),
        );
    }
    sidebar = sidebar.footer(
        col()
            .w_full()
            .gap(design::SP_HAIR)
            .child(
                SidebarRow::new(tr(s, "sidebar.flashPushFiles"))
                    .icon(&icons::PASTE)
                    .on_select(|s: &mut Ui, tx: &mut rune::Tx| {
                        let opts = rune::FileDialogOptions {
                            title: tr(s, "sidebar.flashPushFiles").into(),
                            ..Default::default()
                        };
                        tx.open_file(opts, |s: &mut Ui, result, _| {
                            if let Ok(Some(path)) = result {
                                s.handle_file(path);
                            }
                        });
                    })
                    .build(k)
                    .key("push-files"),
            )
            .child(
                SidebarRow::new(tr(s, "footer.aboutScrcpyGui"))
                    .icon(&glyphs::FILE)
                    .on_select(|s: &mut Ui, _| s.about_open = true)
                    .build(k)
                    .key("about"),
            ),
    );
    col()
        .key("rail")
        .w(264.0)
        .h_full()
        .fill(k.c.bg_deep)
        .child(sidebar.build(k))
}

fn pair_rows(items: Vec<El>) -> El {
    let mut rows = col().w_full().gap(0.0);
    let mut iter = items.into_iter();
    while let Some(first) = iter.next() {
        let second = iter.next();
        let mut row = row()
            .w_full()
            .gap(design::SP_LG)
            .child(col().grow(1.0).min_w(0.0).child(first));
        row = match second {
            Some(second) => row.child(col().grow(1.0).min_w(0.0).child(second)),
            None => row.child(col().grow(1.0).min_w(0.0)),
        };
        rows = rows.child(row);
    }
    rows
}

fn drawer_section(k: &Kit, title: &str, content: El) -> El {
    col()
        .w_full()
        .gap(design::SP_SM)
        .child(section_heading(k, title))
        .child(content)
}

fn drawer_appearance(s: &Ui, k: &Kit, _layer: &mut Vec<El>, system_dark: bool) -> El {
    let selected = match s.color_mode.as_str() {
        "light" => 0,
        "dark" => 1,
        _ => 2,
    };
    // rune-kit's Select popup is clipped to 50 px inside the drawer by
    // anchored_fit, so language selection uses the same light anchored panel
    // as the other `select_control` dropdowns (see `locale_options`).
    let language = Button::new(language_name(&s.locale, &s.locale))
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Regular)
        .on_press(|s: &mut Ui| s.open_select = Some("locale".into()))
        .build(k)
        .key("locale-trigger");
    let themes = SegmentedControl::new(
        &[
            tr(s, "header.colorModes.light"),
            tr(s, "header.colorModes.dark"),
            tr(s, "header.colorModes.system"),
        ],
        Some(selected),
    )
    .label(tr(s, "settings.appearance"))
    .width(None)
    .on_pick(move |s: &mut Ui, i, _| {
        s.set_color_mode(
            match i {
                0 => "light",
                1 => "dark",
                _ => "system",
            },
            system_dark,
        );
    })
    .build(k);
    let content = col()
        .w_full()
        .gap(design::SP_SM)
        .child(themes)
        // Wrapping in Field gives the trigger a real width; a bare Select in a
        // drawer shrinks to its text and anchored_fit then clips the options.
        .child(field(tr(s, "header.languageLabel"), language, k))
        .child(switch_row(
            k,
            tr(s, "header.panelOnTop"),
            s.panel_on_top,
            |s| s.toggle_panel_on_top(),
        ));
    drawer_section(k, tr(s, "settings.appearance"), content)
}

fn shortcut_row(k: &Kit, label: &str, keys: &[&str]) -> El {
    row()
        .w_full()
        .h(design::ROW_SM)
        .gap(design::SP_SM)
        .center_y()
        .child(
            text(label.to_string())
                .font(k.ty.ui)
                .color(k.c.text_muted)
                .grow(1.0)
                .shrink()
                .truncate()
                .help(label.to_string()),
        )
        .child(Keybind::new(keys).build(k))
}

fn drawer_shortcuts(s: &Ui, k: &Kit) -> El {
    let mut session = Vec::new();
    for (key, label) in [
        ("F", "shortcuts.full"),
        ("H", "shortcuts.home"),
        ("B", "shortcuts.back"),
        ("S", "shortcuts.recents"),
        ("P", "shortcuts.power"),
        ("R", "shortcuts.rotate"),
        ("V", "shortcuts.paste"),
        ("O", "shortcuts.off"),
    ] {
        session.push(shortcut_row(k, tr(s, label), &["Alt", key]));
    }
    let mut app = Vec::new();
    for (key, label) in [("C", "shortcuts.recenter"), ("W", "shortcuts.drag")] {
        app.push(shortcut_row(
            k,
            tr(s, label),
            &["Ctrl", "Alt", "Shift", key],
        ));
    }
    drawer_section(
        k,
        tr(s, "shortcuts.title"),
        col()
            .w_full()
            .gap(design::SP_SM)
            .child(section_heading(k, tr(s, "shortcuts.sessionTitle")))
            .child(pair_rows(session))
            .child(section_heading(k, tr(s, "shortcuts.appTitle")))
            // Four-key chords don't fit two per row; list them one per row.
            // Four-key chords don't fit two per row; list them one per row.
            .child(col().w_full().children(app)),
    )
}

fn drawer_core(s: &Ui, k: &Kit) -> El {
    let path = s
        .config
        .scrcpy_path
        .clone()
        .unwrap_or_else(|| "scrcpy · Rust".into());
    let mut buttons = row().w_full().gap(design::SP_SM).child(folder_button(
        s,
        k,
        tr(s, "header.selectFolder"),
        |s, path| {
            s.set_scrcpy_path(Some(path.to_string_lossy().to_string()));
        },
    ));
    if s.scrcpy_ok == Some(false) {
        buttons = buttons.child(
            Button::new(tr(s, "header.installCore"))
                .variant(ButtonVariant::Contrast)
                .control_size(ControlSize::Small)
                .on_press(|s: &mut Ui| s.download_scrcpy())
                .build(k),
        );
    }
    buttons = buttons.child(
        Button::new(tr(s, "ui.endAdb"))
            .variant(ButtonVariant::Danger)
            .control_size(ControlSize::Small)
            .on_press(|s: &mut Ui| {
                s.settings_open = false;
                s.open_select = None;
                s.confirm_kill_adb = true;
            })
            .build(k),
    );
    drawer_section(
        k,
        tr(s, "footer.core"),
        col()
            .w_full()
            .gap(design::SP_SM)
            .child(
                col()
                    .w_full()
                    .gap(design::SP_HAIR)
                    .child(text("scrcpy").font(k.ty.ui_medium).color(k.c.text_base))
                    .child(text(path).font(k.ty.small).color(k.c.text_muted).truncate()),
            )
            .child(buttons)
            .child(switch_row(k, tr(s, "settings.devMode"), s.dev_mode, |s| {
                s.dev_mode = !s.dev_mode;
                let _ = s.prefs.set("dev_mode", &s.dev_mode);
            }))
            .child(switch_row(
                k,
                tr(s, "settings.autoStart"),
                s.auto_start,
                |s| {
                    s.auto_start = !s.auto_start;
                    let _ = s.prefs.set("auto_start", &s.auto_start);
                },
            )),
    )
}

fn drawer_session_options(s: &Ui, k: &Kit) -> El {
    drawer_section(
        k,
        tr(s, "settings.sessionOptions"),
        col()
            .w_full()
            .gap(design::SP_SM)
            .child(
                text(tr(s, "settings.sessionOptionsHint"))
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .wrap(),
            )
            .child(
                Button::new(tr(s, "settings.openLaunch"))
                    .variant(ButtonVariant::Outline)
                    .control_size(ControlSize::Regular)
                    .on_press_tx(|s: &mut Ui, tx: &mut rune::Tx| {
                        s.settings_open = false;
                        s.open_select = None;
                        s.advanced_open = true;
                        s.advanced_group = None;
                        tx.scroll_into_view("advanced-toggle");
                    })
                    .build(k)
                    .key("open-launch-settings"),
            ),
    )
}

fn settings_drawer(s: &Ui, k: &Kit, layer: &mut Vec<El>, system_dark: bool) {
    if !s.settings_open {
        return;
    }
    let mut popups = Vec::new();
    let body = col()
        .w_full()
        .gap(design::SP_XL)
        .child(drawer_appearance(s, k, &mut popups, system_dark))
        .child(drawer_session_options(s, k))
        .child(drawer_core(s, k));
    let header = row()
        .w_full()
        .h(50.0)
        .px(design::SP_LG)
        .center_y()
        .child(
            text(tr(s, "settings.title"))
                .font(k.ty.body_medium)
                .color(k.c.text_base)
                .grow(1.0),
        )
        .child(
            IconButton::new(k.glyph.close)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .label(tr(s, "common.close"))
                .on_press(|s: &mut Ui| {
                    s.settings_open = false;
                    s.open_select = None;
                })
                .build(k)
                .key("close-settings"),
        );
    let panel = col()
        .key("settings-drawer")
        .pin(None, Some(48.0), Some(0.0), Some(0.0))
        .w(380.0)
        .fill(k.c.layer_01)
        .child(header)
        .child(el().h(1.0).w_full().fill(k.c.border_muted))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    col()
                        .w_full()
                        .padding(design::SP_LG)
                        .gap(design::SP_XL)
                        .child(body),
                ),
        );
    // The drawer is modal, so its own subtree is the only place an outside
    // click can be caught while a dropdown inside it is open. Popups are pushed
    // after this panel, so option buttons stay above the catcher.
    let panel = if s.open_select.is_some() {
        panel.child(
            el().key("settings-select-outside")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(rune::Color::TRANSPARENT)
                .a11y_hidden()
                .on_press(|s: &mut Ui| s.open_select = None),
        )
    } else {
        panel
    };
    let panel = k
        .elevate(panel, &k.elevation.overlay)
        .modal(true, |s: &mut Ui| {
            s.settings_open = false;
            s.open_select = None;
        });
    layer.push(
        el().key("settings-scrim")
            .pin(Some(0.0), Some(48.0), Some(0.0), Some(0.0))
            .fill(k.c.scrim)
            .on_press(|s: &mut Ui| {
                s.settings_open = false;
                s.open_select = None;
            }),
    );
    layer.push(panel);
    layer.extend(popups);
}

/// `host[:port]` check for the wireless address fields; empty input shows no error.
fn address_error(s: &Ui, text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let (host, port) = match text.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (text, None),
    };
    let host_ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    let port_ok = port.is_none_or(|p| p.parse::<u16>().is_ok_and(|n| n > 0));
    (!(host_ok && port_ok)).then(|| tr(s, "sidebar.ipInvalid").to_string())
}

fn connect_dialog(s: &Ui, k: &Kit, layer: &mut Vec<El>) {
    let ip = Field::new()
        .label(tr(s, "ui.ipAddress"))
        .control(
            TextInput::new(&s.ip)
                .label(tr(s, "ui.ipAddress"))
                .placeholder(tr(s, "sidebar.ipPlaceholder"))
                .width(None)
                .on_edit(|s: &mut Ui| &mut s.ip)
                .on_submit(|s: &mut Ui, _| {
                    let ip = s.ip.text.clone();
                    s.connect(ip);
                })
                .build(k)
                .key("connect-ip"),
        )
        .error_opt(address_error(s, &s.ip.text))
        .build(k);
    let mut mdns = col()
        .w_full()
        .gap(design::SP_HAIR)
        .max_h(120.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    for service in &s.mdns {
        let address = service.address.clone();
        let label = format!("{} · {}", service.name, address);
        mdns = mdns.child(
            Button::new(label)
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .on_press(move |s: &mut Ui| {
                    s.ip.replace_text(address.clone());
                })
                .build(k),
        );
    }
    let pair_ip = Field::new()
        .label(tr(s, "ui.ipAddress"))
        .control(
            TextInput::new(&s.pair_ip)
                .label(tr(s, "ui.ipAddress"))
                .placeholder(tr(s, "sidebar.ipPlaceholder"))
                .width(None)
                .on_edit(|s: &mut Ui| &mut s.pair_ip)
                .build(k)
                .key("pair-ip"),
        )
        .build(k);
    let pair_code = Field::new()
        .label(tr(s, "ui.pairingCode"))
        .control(
            TextInput::new(&s.pair_code)
                .label(tr(s, "ui.pairingCode"))
                .placeholder(tr(s, "sidebar.pairingCodePlaceholder"))
                .width(None)
                .on_edit(|s: &mut Ui| &mut s.pair_code)
                .build(k)
                .key("pair-code"),
        )
        .build(k);
    let transport = SegmentedControl::new(
        &[tr(s, "sidebar.usb"), tr(s, "sidebar.wifi")],
        Some(if s.transport == Transport::Usb { 0 } else { 1 }),
    )
    .label(tr(s, "sidebar.deviceHub"))
    .width(None)
    .on_pick(|s: &mut Ui, i, _| {
        s.set_transport(if i == 0 {
            Transport::Usb
        } else {
            Transport::Wifi
        });
    })
    .build(k);
    let mut body = col()
        .w_full()
        .padding(design::SP_LG)
        .gap(design::SP_MD)
        .child(transport);
    match s.transport {
        Transport::Usb => {
            let mut actions = row().w_full().gap(design::SP_SM).items_center().child(
                Button::new(tr(s, "connect.refreshDevices"))
                    .variant(ButtonVariant::Outline)
                    .control_size(ControlSize::Regular)
                    .disabled(s.is_refreshing)
                    .on_press(|s: &mut Ui| s.refresh_devices())
                    .build(k)
                    .key("connect-refresh"),
            );
            if s.connecting {
                actions = actions.child(
                    Button::new(tr(s, "connect.cancel"))
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Regular)
                        .on_press(|s: &mut Ui| s.cancel_connect())
                        .build(k)
                        .key("connect-cancel"),
                );
            }
            body = body
                .child(
                    text(tr(s, "connect.usbTitle"))
                        .font(k.ty.body_medium)
                        .color(k.c.text_base),
                )
                .child(
                    text(tr(s, "connect.usbBody"))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .wrap(),
                )
                .child(actions);
        }
        Transport::Wifi => {
            let mut submit = row()
                .w_full()
                .gap(design::SP_SM)
                .items_end()
                .child(col().grow(1.0).min_w(0.0).child(ip))
                .child(
                    Button::new(if s.connecting {
                        tr(s, "sidebar.connecting")
                    } else {
                        tr(s, "sidebar.connect")
                    })
                    .variant(ButtonVariant::Contrast)
                    .control_size(ControlSize::Large)
                    .disabled(s.ip.text.trim().is_empty() || s.connecting)
                    .on_press(|s: &mut Ui| {
                        let ip = s.ip.text.clone();
                        s.connect(ip);
                    })
                    .build(k)
                    .key("connect-submit"),
                );
            if s.connecting {
                submit = submit.child(
                    Button::new(tr(s, "connect.cancel"))
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Large)
                        .on_press(|s: &mut Ui| s.cancel_connect())
                        .build(k)
                        .key("connect-cancel"),
                );
            }
            body = body
                .child(submit)
                .child(
                    text(tr(s, "sidebar.discoveredDevices"))
                        .font(k.ty.small_medium)
                        .color(k.c.text_muted),
                )
                .child(mdns)
                .child(
                    text(tr(s, "sidebar.pairDeviceTitle"))
                        .font(k.ty.small_medium)
                        .color(k.c.text_muted),
                )
                .child(row().w_full().gap(design::SP_SM).children([
                    col().grow(1.0).min_w(0.0).child(pair_ip),
                    col().grow(1.0).min_w(0.0).child(pair_code),
                ]))
                .child(
                    Button::new(if s.pairing {
                        tr(s, "sidebar.synchronizing")
                    } else {
                        tr(s, "sidebar.startPairing")
                    })
                    .variant(ButtonVariant::Outline)
                    .control_size(ControlSize::Regular)
                    .disabled(
                        s.pair_ip.text.trim().is_empty()
                            || s.pair_code.text.trim().is_empty()
                            || s.pairing,
                    )
                    .on_press(|s: &mut Ui| {
                        let ip = s.pair_ip.text.clone();
                        let code = s.pair_code.text.clone();
                        s.pair(ip, code);
                    })
                    .build(k)
                    .key("pair-submit"),
                );
        }
    }
    Dialog::new("connect", tr(s, "sidebar.connect"))
        .open(s.connect_open)
        .width(520.0)
        .fit()
        .on_close(|s: &mut Ui| s.connect_open = false)
        .child(body)
        .build(k, layer);
}

fn locale_options(s: &Ui, k: &Kit, layer: &mut Vec<El>) {
    // The language list lives inside the settings drawer: without this guard a
    // future code path that closes the drawer without clearing `open_select`
    // would leave a panel anchored to a trigger that no longer exists.
    if !s.settings_open || s.open_select.as_deref() != Some("locale") {
        return;
    }
    layer.push(
        el().key("locale-options-outside")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(rune::Color::TRANSPARENT)
            .a11y_hidden()
            .on_press(|s: &mut Ui| s.open_select = None),
    );
    let mut panel = col()
        .key("locale-options")
        .w(200.0)
        .fill(k.c.layer_02)
        .radius(6.0)
        .padding(design::SP_XS)
        .gap(design::SP_HAIR)
        .anchored(
            "locale-trigger",
            rune::Side::Bottom,
            rune::Align::Start,
            4.0,
        );
    for code in LOCALES {
        let chosen = *code;
        panel = panel.child(
            Button::new(language_name(&s.locale, chosen))
                .variant(if s.locale == chosen {
                    ButtonVariant::Contrast
                } else {
                    ButtonVariant::Ghost
                })
                .control_size(ControlSize::Small)
                .on_press(move |s: &mut Ui| {
                    s.set_locale(chosen);
                    s.open_select = None;
                })
                .build(k),
        );
    }
    layer.push(panel);
}

fn about_dialog(s: &Ui, k: &Kit, layer: &mut Vec<El>) {
    Dialog::new("about", tr(s, "footer.aboutScrcpyGui"))
        .open(s.about_open)
        .width(420.0)
        .fit()
        .on_close(|s: &mut Ui| s.about_open = false)
        .child(
            col()
                .w_full()
                .padding(design::SP_LG)
                .gap(design::SP_SM)
                .child(
                    text(format!("ScrcpyGUI v{}", env!("CARGO_PKG_VERSION")))
                        .font(k.ty.body_medium)
                        .color(k.c.text_base),
                )
                .child(
                    text(format!(
                        "Core: scrcpy · UI: Rune · Rust · {}",
                        option_env!("SCRCPY_GUI_BUILD_DATE").unwrap_or("dev")
                    ))
                    .font(k.ty.small)
                    .color(k.c.text_muted),
                ),
        )
        .build(k, layer);
}

/// Shortcuts live where they are needed: a sheet opened from the session panel.
fn shortcuts_dialog(s: &Ui, k: &Kit, layer: &mut Vec<El>) {
    Dialog::new("shortcuts", tr(s, "shortcuts.title"))
        .open(s.shortcuts_open)
        .width(420.0)
        .fit()
        .on_close(|s: &mut Ui| s.shortcuts_open = false)
        .child(
            col()
                .w_full()
                .padding(design::SP_LG)
                .child(drawer_shortcuts(s, k)),
        )
        .build(k, layer);
}

fn shortcuts_button(s: &Ui, k: &Kit) -> El {
    Button::new(tr(s, "shortcuts.title"))
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .on_press(|s: &mut Ui| s.shortcuts_open = true)
        .build(k)
        .w_full()
        .mt(design::SP_SM)
        .key("open-shortcuts")
}

fn end_adb_dialog(s: &Ui, k: &Kit, layer: &mut Vec<El>) {
    Dialog::new("end-adb", tr(s, "ui.endAdb"))
        .open(s.confirm_kill_adb)
        .width(400.0)
        .fit()
        .on_close(|s: &mut Ui| s.confirm_kill_adb = false)
        .child(
            col().w_full().padding(design::SP_LG).child(
                Button::new(tr(s, "ui.end"))
                    .variant(ButtonVariant::Danger)
                    .control_size(ControlSize::Regular)
                    .on_press(|s: &mut Ui| {
                        s.confirm_kill_adb = false;
                        s.kill_adb();
                    })
                    .build(k),
            ),
        )
        .build(k, layer);
}

fn stop_all_dialog(s: &Ui, k: &Kit, layer: &mut Vec<El>) {
    let count = s.running.len();
    let count_text = count.to_string();
    Dialog::new("stop-all", tr(s, "session.stopAllTitle"))
        .open(s.stop_all_confirm)
        .width(420.0)
        .fit()
        .on_close(|s: &mut Ui| s.stop_all_confirm = false)
        .child(
            col()
                .w_full()
                .padding(design::SP_LG)
                .gap(design::SP_MD)
                .child(
                    text(tv(
                        &s.locale,
                        "session.stopAllBody",
                        &[("count", &count_text)],
                    ))
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .wrap(),
                )
                .child(
                    row()
                        .gap(design::SP_SM)
                        .child(
                            Button::new(tr(s, "session.stopAllConfirm"))
                                .variant(ButtonVariant::Danger)
                                .control_size(ControlSize::Regular)
                                .on_press(|s: &mut Ui| {
                                    s.stop_all_confirm = false;
                                    s.stop_all_sessions();
                                })
                                .build(k)
                                .key("stop-all-confirm"),
                        )
                        .child(
                            Button::new(tr(s, "common.cancel"))
                                .variant(ButtonVariant::Ghost)
                                .control_size(ControlSize::Regular)
                                .on_press(|s: &mut Ui| s.stop_all_confirm = false)
                                .build(k)
                                .key("stop-all-cancel"),
                        ),
                ),
        )
        .build(k, layer);
}

fn disconnect_dialog(s: &Ui, k: &Kit, layer: &mut Vec<El>) {
    Dialog::new("disconnect", tr(s, "device.disconnectConfirmTitle"))
        .open(s.disconnect_confirm)
        .width(420.0)
        .fit()
        .on_close(|s: &mut Ui| s.cancel_disconnect())
        .child(
            col()
                .w_full()
                .padding(design::SP_LG)
                .gap(design::SP_MD)
                .child(
                    text(tr(s, "device.disconnectConfirmBody"))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .wrap(),
                )
                .child(
                    row()
                        .gap(design::SP_SM)
                        .child(
                            Button::new(tr(s, "device.disconnectConfirm"))
                                .variant(ButtonVariant::Danger)
                                .control_size(ControlSize::Regular)
                                .on_press(|s: &mut Ui| s.confirm_disconnect())
                                .build(k)
                                .key("disconnect-confirm"),
                        )
                        .child(
                            Button::new(tr(s, "common.cancel"))
                                .variant(ButtonVariant::Ghost)
                                .control_size(ControlSize::Regular)
                                .on_press(|s: &mut Ui| s.cancel_disconnect())
                                .build(k)
                                .key("disconnect-cancel"),
                        ),
                ),
        )
        .build(k, layer);
}

fn update_dialog(s: &Ui, k: &Kit, layer: &mut Vec<El>) {
    // A new version is a quiet top-bar notice; the dialog opens only on request.
    if !s.update_dialog_open {
        return;
    }
    let Some(info) = &s.update else { return };
    let body = col()
        .w_full()
        .padding(design::SP_LG)
        .gap(design::SP_MD)
        .child(
            text(tv(
                &s.locale,
                "alerts.updateAvailableMessage",
                &[("latest", &info.latest), ("local", &info.local)],
            ))
            .font(k.ty.small)
            .color(k.c.text_muted)
            .wrap(),
        )
        .child(
            row()
                .gap(design::SP_SM)
                .child(
                    Button::new(tr(s, "alerts.updateBtn"))
                        .variant(ButtonVariant::Contrast)
                        .on_press(|s: &mut Ui| s.update_now())
                        .build(k),
                )
                .child(
                    Button::new(tr(s, "alerts.cancelBtn"))
                        .variant(ButtonVariant::Ghost)
                        .on_press(|s: &mut Ui| s.update_dialog_open = false)
                        .build(k),
                ),
        );
    Dialog::new("update", tr(s, "alerts.updateAvailableTitle"))
        .open(true)
        .width(460.0)
        .fit()
        .on_close(|s: &mut Ui| s.update_dialog_open = false)
        .child(body)
        .build(k, layer);
}

fn onboarding_dialog(s: &Ui, k: &Kit, layer: &mut Vec<El>) {
    if !(s.onboarding_open && s.scrcpy_ok == Some(false)) {
        return;
    }
    let body = col()
        .w_full()
        .padding(design::SP_LG)
        .gap(design::SP_MD)
        .child(
            text(tr(s, "onboarding.binariesDescription"))
                .font(k.ty.small)
                .color(k.c.text_muted)
                .wrap(),
        )
        .child(
            row()
                .gap(design::SP_SM)
                .child(
                    Button::new(tr(s, "onboarding.downloadCoreBinaries"))
                        .variant(ButtonVariant::Contrast)
                        .on_press(|s: &mut Ui| s.download_scrcpy())
                        .build(k),
                )
                .child(
                    Button::new(tr(s, "onboarding.continueToApp"))
                        .variant(ButtonVariant::Ghost)
                        .on_press(|s: &mut Ui| s.onboarding_open = false)
                        .build(k),
                ),
        );
    Dialog::new("onboarding", tr(s, "onboarding.coreInitialization"))
        .open(true)
        .width(520.0)
        .fit()
        .on_close(|s: &mut Ui| s.onboarding_open = false)
        .child(body)
        .build(k, layer);
}

fn alert_dialog(s: &Ui, k: &Kit, layer: &mut Vec<El>) {
    let Some(message) = &s.alert else { return };
    Dialog::new("alert", tr(s, "common.ok"))
        .open(true)
        .width(420.0)
        .fit()
        .on_close(|s: &mut Ui| s.alert = None)
        .child(
            col()
                .w_full()
                .padding(design::SP_LG)
                .gap(design::SP_SM)
                .child(text(message).font(k.ty.small).color(k.c.text_muted).wrap())
                .child(
                    Button::new(tr(s, "common.ok"))
                        .variant(ButtonVariant::Contrast)
                        .on_press(|s: &mut Ui| s.alert = None)
                        .build(k),
                ),
        )
        .build(k, layer);
}

pub fn view(s: &Ui, cx: &mut Cx<Ui>) -> El {
    let system_dark = cx.system_dark();
    let dark = s.resolved_dark(system_dark);
    let k = theme::kit(dark);
    // The system's caption symbols follow the OS appearance; keep them readable on
    // the app's own light or dark titlebar instead.
    cx.caption_color(k.c.icon_muted);
    let insets = cx.chrome_insets();
    let mut layer = Vec::new();
    if s.drop_hover {
        layer.push(
            el().key("drop-highlight")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(k.c.success.bg)
                .opacity(0.18),
        );
    }

    let main = main_view(s, k, &mut layer);
    let shell = col()
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .on_drop_files(|s: &mut Ui, files, _| {
            for path in files {
                s.handle_file(path.clone());
            }
        })
        .on_drop_hover(|s: &mut Ui, over, _| s.drop_hover = over)
        .child(topbar(s, k, insets))
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(rail(s, k))
                .child(el().w(1.0).h_full().fill(k.c.border_muted))
                .child(main),
        );

    settings_drawer(s, k, &mut layer, system_dark);
    connect_dialog(s, k, &mut layer);
    about_dialog(s, k, &mut layer);
    shortcuts_dialog(s, k, &mut layer);
    locale_options(s, k, &mut layer);
    end_adb_dialog(s, k, &mut layer);
    disconnect_dialog(s, k, &mut layer);
    stop_all_dialog(s, k, &mut layer);
    update_dialog(s, k, &mut layer);
    onboarding_dialog(s, k, &mut layer);
    alert_dialog(s, k, &mut layer);
    if !s.toasts.is_empty() {
        let mut region = ToastRegion::new();
        for note in &s.toasts {
            let seq = note.seq;
            region = region.toast(
                Toast::new(format!("app-toast-{seq}"), note.title.clone())
                    .description(note.description.clone())
                    .progress(1.0 - note.born.elapsed().as_secs_f32() / 6.0)
                    .on_close(move |s: &mut Ui| s.toasts.retain(|t| t.seq != seq))
                    .build(k),
            );
        }
        layer.push(region.build(k));
    }
    let page = root(shell, layer);
    page.dir(if s.locale == "ar" {
        rune::Direction::Rtl
    } else {
        rune::Direction::Ltr
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config_with(camera_id: Option<&str>, camera_facing: Option<&str>) -> ScrcpyConfig {
        ScrcpyConfig {
            camera_id: camera_id.map(str::to_string),
            camera_facing: camera_facing.map(str::to_string),
            ..ScrcpyConfig::default()
        }
    }

    #[test]
    fn elapsed_timer_uses_hours_minutes_seconds() {
        assert_eq!(hms(std::time::Duration::from_secs(0)), "00:00:00");
        assert_eq!(hms(std::time::Duration::from_secs(754)), "00:12:34");
        assert_eq!(hms(std::time::Duration::from_secs(3661)), "01:01:01");
    }

    #[test]
    fn session_state_prefers_running_then_missing_core_then_no_device() {
        let mut ui = Ui::default();
        ui.apply_fixture(false, SessionKind::Mirror);
        assert_eq!(session_state(&ui), SessionState::Ready);

        ui.running.insert("706fc5a1".into(), true);
        assert_eq!(session_state(&ui), SessionState::Running);

        ui.running.clear();
        ui.scrcpy_ok = Some(false);
        assert_eq!(session_state(&ui), SessionState::NoCore);

        ui.scrcpy_ok = Some(true);
        ui.devices.clear();
        assert_eq!(session_state(&ui), SessionState::NoDevice);
    }

    #[test]
    fn crop_validation_accepts_four_numbers() {
        assert!(valid_crop("1080:1920:0:100"));
        assert!(!valid_crop("1080:1920:0"));
        assert!(!valid_crop("a:b:c:d"));
        assert!(!valid_crop(""));
    }

    #[test]
    fn lens_names_map_to_camera_facing() {
        assert_eq!(lens_choice("Back"), Some(LensChoice::Facing("back")));
        assert_eq!(lens_choice("Front"), Some(LensChoice::Facing("front")));
        assert_eq!(
            lens_choice("External"),
            Some(LensChoice::Facing("external"))
        );
        assert_eq!(lens_choice("Auto Select"), Some(LensChoice::Auto));
    }

    #[test]
    fn only_numeric_values_become_camera_ids() {
        assert_eq!(lens_choice("0"), Some(LensChoice::Id("0".into())));
        assert_eq!(lens_choice("2"), Some(LensChoice::Id("2".into())));
        assert_eq!(lens_choice("Rear"), None);
        assert_eq!(lens_choice(""), None);
    }

    #[test]
    fn facing_choices_never_land_in_camera_id() {
        let mut config = config_with(Some("1"), None);

        write_lens_choice(&mut config, "Front");
        assert_eq!(config.camera_facing.as_deref(), Some("front"));
        assert!(
            config.camera_id.is_none(),
            "facing must not write camera_id"
        );

        write_lens_choice(&mut config, "External");
        assert_eq!(config.camera_facing.as_deref(), Some("external"));
        assert!(config.camera_id.is_none());
    }

    #[test]
    fn numeric_choices_write_camera_id_and_clear_facing() {
        let mut config = config_with(None, Some("back"));

        write_lens_choice(&mut config, "2");
        assert_eq!(config.camera_id.as_deref(), Some("2"));
        assert!(config.camera_facing.is_none());
    }

    #[test]
    fn auto_clears_both_fields_and_unknown_values_change_nothing() {
        let mut config = config_with(Some("3"), Some("front"));

        write_lens_choice(&mut config, "Auto Select");
        assert!(config.camera_facing.is_none());
        assert!(config.camera_id.is_none());

        let mut config = config_with(None, Some("back"));
        write_lens_choice(&mut config, "Rear");
        assert_eq!(config.camera_facing.as_deref(), Some("back"));
        assert!(config.camera_id.is_none());
    }

    #[test]
    fn lens_current_reflects_the_stored_field() {
        let mut config = ScrcpyConfig::default();
        assert_eq!(lens_current(&config), "Auto Select");

        config.camera_facing = Some("back".into());
        assert_eq!(lens_current(&config), "Back");
        config.camera_facing = Some("FRONT".into());
        assert_eq!(lens_current(&config), "Front");
        config.camera_facing = Some("external".into());
        assert_eq!(lens_current(&config), "External");

        config.camera_facing = None;
        config.camera_id = Some("1".into());
        assert_eq!(lens_current(&config), "1");

        // A legacy config may hold "Back" in camera_id; the backend ignores it,
        // so the dropdown must not pretend it is a working camera choice.
        config.camera_id = Some("Back".into());
        assert_eq!(lens_current(&config), "Auto Select");
    }
}
