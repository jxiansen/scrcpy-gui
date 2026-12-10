//! The only place that turns [`ScrcpyConfig`] into process arguments.
//!
//! Every value is validated against an allowlist or a conservative charset
//! before it becomes a flag. Arguments are kept as `Vec<OsString>` and are
//! never joined into a shell string, so spaces, quotes and non-UTF-8 paths stay
//! one argument and can never be interpreted by a shell.
//!
//! The builder is total: invalid or conflicting fields are dropped or
//! normalised and reported as [`ConfigWarning`]s. A caller that wants to block
//! a launch should inspect the warnings first.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::model::config::{ConfigWarning, ScrcpyConfig, SessionMode};

/// Video codecs scrcpy accepts for `--video-codec`.
pub const VIDEO_CODECS: &[&str] = &["h264", "h265", "av1", "vp8", "vp9"];

/// Audio codecs scrcpy accepts for `--audio-codec`.
pub const AUDIO_CODECS: &[&str] = &["opus", "aac", "flac", "raw"];

/// `--audio-source` values.
pub const AUDIO_SOURCES: &[&str] = &[
    "output",
    "playback",
    "mic",
    "mic-unprocessed",
    "mic-camcorder",
    "mic-voice-recognition",
    "mic-voice-communication",
];

/// `--render-fit` values.
pub const RENDER_FITS: &[&str] = &["letterbox", "stretched", "unscaled"];

/// `--display-ime-policy` values.
pub const IME_POLICIES: &[&str] = &["local", "fallback", "hide"];

/// Capture/display orientation values (record orientation is the numeric
/// subset).
pub const ORIENTATION_VALUES: &[&str] = &[
    "0", "90", "180", "270", "flip0", "flip90", "flip180", "flip270",
];

/// Record orientation values (scrcpy does not accept `flip*` for recording).
pub const RECORD_ORIENTATION_VALUES: &[&str] = &["0", "90", "180", "270"];

/// `--angle` values.
pub const ANGLE_VALUES: &[u32] = &[0, 90, 180, 270];

/// Recording containers scrcpy accepts for `--record-format`.
pub const RECORD_FORMATS: &[&str] = &["mp4", "mkv", "m4a", "mka", "opus", "aac", "flac", "wav"];

/// SDL render drivers scrcpy accepts for `--render-driver`.
pub const RENDER_DRIVER_VALUES: &[&str] = &[
    "direct3d",
    "opengl",
    "opengles2",
    "opengles",
    "metal",
    "software",
    "vulkan",
];

/// `--hwdec` values.
pub const HWDEC_VALUES: &[&str] = &["disabled", "vaapi", "d3d11va", "videotoolbox"];

/// `--gamepad` values.
pub const GAMEPAD_MODES: &[&str] = &["uhid", "aoa"];

/// Result of argument construction.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArgBuild {
    pub args: Vec<OsString>,
    pub warnings: Vec<ConfigWarning>,
}

impl ArgBuild {
    /// Lossy strings for logs and tests; never feed this back into a process.
    pub fn args_lossy(&self) -> Vec<String> {
        self.args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    /// Whether an exact argument is present (mostly useful in tests/UI hints).
    pub fn has_arg(&self, arg: &str) -> bool {
        self.args.iter().any(|candidate| candidate == arg)
    }

    /// Whether any argument starts with `prefix` (e.g. `--max-size=`).
    pub fn has_prefix(&self, prefix: &str) -> bool {
        self.args.iter().any(|candidate| {
            candidate
                .to_str()
                .is_some_and(|candidate| candidate.starts_with(prefix))
        })
    }
}

/// Builds scrcpy arguments with the default audio codec.
pub fn build_scrcpy_args(config: &ScrcpyConfig) -> ArgBuild {
    build_scrcpy_args_with_audio_codec(config, None)
}

/// Builds scrcpy arguments, optionally overriding the audio codec (used by the
/// automatic audio-fallback retry chain).
pub fn build_scrcpy_args_with_audio_codec(
    config: &ScrcpyConfig,
    audio_codec_override: Option<&str>,
) -> ArgBuild {
    let mut build = ArgBuild::default();
    let warnings = &mut build.warnings;
    let args = &mut build.args;

    if !config.device.trim().is_empty() {
        push_pair(args, "-s", config.device.trim());
    }

    if build_otg_if_requested(config, args, warnings) {
        return build;
    }

    let mode = config.session_mode;
    let codec = resolve_video_codec(config.video_codec.as_deref(), warnings);
    push_value(args, "--video-codec", codec);

    let hid_usable = !config.no_control;
    if (config.hid_keyboard || config.hid_mouse) && !hid_usable {
        warn(
            warnings,
            "hid-with-no-control",
            "hid_keyboard/hid_mouse",
            "HID keyboard/mouse need device control; ignored because no_control is set",
        );
    } else {
        if config.hid_keyboard {
            push_value(args, "--keyboard", "uhid");
        }
        if config.hid_mouse {
            push_value(args, "--mouse", "uhid");
        }
    }

    if let Some(driver) = resolve_render_driver(config.render_driver.as_deref(), warnings) {
        push_value(args, "--render-driver", driver);
    }
    if let Some(hwdec) = resolve_hwdec(config.hwdec.as_deref(), warnings) {
        push_value(args, "--hwdec", hwdec);
    }

    if let Some(raw) = config.video_bit_rate.as_deref() {
        match sanitize_bit_rate(raw) {
            Some(rate) => push_value(args, "--video-bit-rate", rate),
            None => warn(
                warnings,
                "invalid-video-bit-rate",
                "video_bit_rate",
                format!(
                    "invalid video bit rate {raw:?}; expected digits with an optional K/M suffix"
                ),
            ),
        }
    }

    build_audio(config, audio_codec_override, args, warnings);

    if config.always_on_top {
        args.push("--always-on-top".into());
    }
    if config.fullscreen {
        args.push("--fullscreen".into());
    }
    if config.borderless {
        args.push("--window-borderless".into());
    }

    if let Some(raw) = config.window_title.as_deref() {
        match sanitize_window_title(raw) {
            Some(title) => push_value(args, "--window-title", title),
            None => warn(
                warnings,
                "invalid-window-title",
                "window_title",
                "window title is empty, too long or contains control characters",
            ),
        }
    }
    build_window_size(
        config.window_width,
        "--window-width",
        "window_width",
        args,
        warnings,
    );
    build_window_size(
        config.window_height,
        "--window-height",
        "window_height",
        args,
        warnings,
    );

    if let Some(fit) = resolve_render_fit(config.render_fit.as_deref(), warnings) {
        push_value(args, "--render-fit", fit);
    }
    if let Some(raw) = config.crop.as_deref() {
        match sanitize_crop(raw) {
            Some(crop) => push_value(args, "--crop", crop),
            None => warn(
                warnings,
                "invalid-crop",
                "crop",
                "crop must be width:height:x:y with numeric fields",
            ),
        }
    }

    match (mode, config.display_id) {
        (SessionMode::Mirror, Some(id)) => push_value(args, "--display-id", id),
        (_, Some(_)) => warn(
            warnings,
            "display-id-ignored",
            "display_id",
            "--display-id only applies to mirror mode",
        ),
        (_, None) => {}
    }

    if let Some(raw) = config.video_encoder.as_deref() {
        match sanitize_encoder_name(raw) {
            Some(encoder) => push_value(args, "--video-encoder", encoder),
            None => warn(
                warnings,
                "invalid-video-encoder",
                "video_encoder",
                "video encoder name contains unsupported characters",
            ),
        }
    }

    if config.no_control {
        args.push("--no-control".into());
    }

    if let Some(gamepad) = resolve_gamepad(config.gamepad.as_deref(), warnings) {
        push_value(args, "--gamepad", gamepad);
    }

    if let Some(limit) = config.record_time_limit_s.filter(|limit| *limit > 0) {
        push_value(args, "--time-limit", limit);
    }
    if config.record_no_playback {
        if record_is_effective(config) {
            args.push("--no-playback".into());
        } else {
            warn(
                warnings,
                "no-playback-without-record",
                "record_no_playback",
                "--no-playback without recording produces no window and no file",
            );
        }
    }

    build_window_position(config, mode, args, warnings);
    build_orientations(config, args, warnings);
    build_device_behaviour(config, mode, args, warnings);

    match mode {
        SessionMode::Camera => build_camera_source(config, args, warnings),
        SessionMode::Desktop => build_virtual_display(config, args, warnings),
        SessionMode::Mirror => {}
    }

    if let Some(fps) = config.max_fps {
        if fps == 0 {
            warn(
                warnings,
                "invalid-fps",
                "max_fps",
                "fps must be greater than zero",
            );
        } else if mode == SessionMode::Camera {
            push_pair(args, "--camera-fps", fps.to_string());
        } else {
            push_value(args, "--max-fps", fps);
        }
    } else if mode == SessionMode::Camera && config.camera_high_speed {
        push_pair(args, "--camera-fps", "60");
    }

    if mode != SessionMode::Camera {
        if let Some(size) = config.max_size
            && size > 0
        {
            push_value(args, "--max-size", size);
        }
    } else if config.max_size.is_some_and(|size| size > 0) {
        warn(
            warnings,
            "camera-max-size-ignored",
            "max_size",
            "camera mode uses --camera-size; max_size is ignored",
        );
    }

    build_recording(config, args, warnings);
    build_playback_flags(config, args, warnings);

    if let Some(raw) = config.start_app.as_deref() {
        match sanitize_start_app(raw) {
            Some(app) => push_value(args, "--start-app", app),
            None => warn(
                warnings,
                "invalid-start-app",
                "start_app",
                "start-app must be a package, ?prefix or +package",
            ),
        }
    }

    if let Some(raw) = config.background_color.as_deref() {
        match sanitize_background_color(raw) {
            Some(color) => push_value(args, "--background-color", color),
            None => warn(
                warnings,
                "invalid-background-color",
                "background_color",
                "background color must be a short color token such as #000000",
            ),
        }
    }

    if config.ignore_video_encoder_constraints {
        args.push("--ignore-video-encoder-constraints".into());
    }

    warn_unused_fields(config, warnings);
    build
}

/// Returns `true` when the config was rendered as an OTG session and the
/// normal mirror/camera/desktop builder must be skipped.
fn build_otg_if_requested(
    config: &ScrcpyConfig,
    args: &mut Vec<OsString>,
    warnings: &mut Vec<ConfigWarning>,
) -> bool {
    if !config.otg {
        return false;
    }
    let has_hid = config.hid_keyboard || config.hid_mouse;
    if config.session_mode != SessionMode::Mirror {
        warn(
            warnings,
            "otg-ignored-mode",
            "otg",
            "OTG is only available in mirror mode; ignored",
        );
        return false;
    }
    if config.no_control {
        warn(
            warnings,
            "otg-with-no-control",
            "otg",
            "OTG requires control; ignored because no_control is set",
        );
        return false;
    }
    if !has_hid {
        warn(
            warnings,
            "otg-without-hid",
            "otg",
            "OTG without a HID keyboard or mouse has no input; ignored",
        );
        return false;
    }
    if config.record {
        warn(
            warnings,
            "otg-record-ignored",
            "record",
            "OTG mode cannot record video; recording options are ignored",
        );
    }

    if config.device.contains(['.', ':']) {
        // Wireless OTG fallback: scrcpy cannot open an OTG handle over TCP, so
        // keyboard/mouse use UHID while video and audio stay disabled.
        args.push("--no-video".into());
        args.push("--no-audio".into());
        args.push("--keyboard=uhid".into());
        args.push("--mouse=uhid".into());
    } else {
        args.push("--otg".into());
    }
    true
}

fn build_audio(
    config: &ScrcpyConfig,
    codec_override: Option<&str>,
    args: &mut Vec<OsString>,
    warnings: &mut Vec<ConfigWarning>,
) {
    if !config.audio {
        args.push("--no-audio".into());
        for (field, value) in [
            ("audio_codec", config.audio_codec.is_some()),
            ("audio_source", config.audio_source.is_some()),
            ("audio_bit_rate", config.audio_bit_rate.is_some()),
            ("audio_buffer_ms", config.audio_buffer_ms.is_some()),
            ("audio_dup", config.audio_dup),
        ] {
            if value {
                warn(
                    warnings,
                    "audio-option-ignored",
                    field,
                    format!("{field} is ignored because audio is disabled"),
                );
            }
        }
        return;
    }

    if let Some(codec) =
        resolve_audio_codec(config.audio_codec.as_deref(), codec_override, warnings)
    {
        push_value(args, "--audio-codec", codec);
    }
    let source = resolve_audio_source(config.audio_source.as_deref(), warnings);
    if let Some(source) = source {
        push_value(args, "--audio-source", source);
    }
    if config.audio_dup {
        if source == Some("playback") {
            args.push("--audio-dup".into());
        } else {
            warn(
                warnings,
                "audio-dup-requires-playback",
                "audio_dup",
                "--audio-dup only works with --audio-source=playback; ignored",
            );
        }
    }
    if let Some(raw) = config.audio_bit_rate.as_deref() {
        match sanitize_bit_rate(raw) {
            Some(rate) => push_value(args, "--audio-bit-rate", rate),
            None => warn(
                warnings,
                "invalid-audio-bit-rate",
                "audio_bit_rate",
                format!(
                    "invalid audio bit rate {raw:?}; expected digits with an optional K/M suffix"
                ),
            ),
        }
    }
    if let Some(buffer) = config.audio_buffer_ms
        && buffer > 0
    {
        push_value(args, "--audio-buffer", buffer);
    }
}

fn build_window_size(
    value: Option<u32>,
    flag: &str,
    field: &'static str,
    args: &mut Vec<OsString>,
    warnings: &mut Vec<ConfigWarning>,
) {
    if let Some(value) = value {
        if value >= 100 {
            push_value(args, flag, value);
        } else {
            warn(
                warnings,
                "window-size-too-small",
                field,
                format!("{field} must be at least 100 pixels; ignored"),
            );
        }
    }
}

fn build_window_position(
    config: &ScrcpyConfig,
    mode: SessionMode,
    args: &mut Vec<OsString>,
    warnings: &mut Vec<ConfigWarning>,
) {
    if config.window_x.is_none() && config.window_y.is_none() {
        return;
    }
    if mode != SessionMode::Mirror {
        warn(
            warnings,
            "window-position-ignored",
            "window_x/window_y",
            "the saved window position only applies to mirror mode",
        );
        return;
    }
    if config.fullscreen {
        warn(
            warnings,
            "window-position-fullscreen",
            "window_x/window_y",
            "the saved window position is ignored in fullscreen",
        );
        return;
    }
    if let Some(x) = config.window_x {
        push_value(args, "--window-x", x);
    }
    if let Some(y) = config.window_y {
        push_value(args, "--window-y", y);
    }
}

fn build_orientations(
    config: &ScrcpyConfig,
    args: &mut Vec<OsString>,
    warnings: &mut Vec<ConfigWarning>,
) {
    if let Some(value) = resolve_orientation(
        config.display_orientation.as_deref(),
        ORIENTATION_VALUES,
        "display_orientation",
        warnings,
    ) {
        push_value(args, "--display-orientation", value);
    }
    if let Some(value) = resolve_orientation(
        config.capture_orientation.as_deref(),
        ORIENTATION_VALUES,
        "capture_orientation",
        warnings,
    ) {
        push_value(args, "--capture-orientation", value);
    }
    if let Some(value) = resolve_orientation(
        config.record_orientation.as_deref(),
        RECORD_ORIENTATION_VALUES,
        "record_orientation",
        warnings,
    ) {
        push_value(args, "--record-orientation", value);
    }
    if let Some(angle) = config.angle
        && angle != 0
    {
        if ANGLE_VALUES.contains(&angle) {
            push_value(args, "--angle", angle);
        } else {
            warn(
                warnings,
                "invalid-angle",
                "angle",
                "angle must be 0, 90, 180 or 270",
            );
        }
    }
}

fn build_device_behaviour(
    config: &ScrcpyConfig,
    mode: SessionMode,
    args: &mut Vec<OsString>,
    warnings: &mut Vec<ConfigWarning>,
) {
    let can_control = mode != SessionMode::Camera;
    if can_control {
        if config.stay_awake {
            args.push("--stay-awake".into());
        }
        if config.keep_active {
            args.push("--keep-active".into());
        }
        if config.turn_screen_off {
            if config.no_control {
                warn(
                    warnings,
                    "turn-off-with-no-control",
                    "turn_screen_off",
                    "--turn-screen-off requires control; ignored because no_control is set",
                );
            } else {
                args.push("--turn-screen-off".into());
                args.push("--no-power-on".into());
            }
        }
    }

    if config.show_touches {
        args.push("--show-touches".into());
    }
    if config.disable_screensaver {
        args.push("--disable-screensaver".into());
    }
    if let Some(timeout) = config.screen_off_timeout_s {
        if timeout > 0 {
            push_value(args, "--screen-off-timeout", timeout);
        } else {
            warn(
                warnings,
                "invalid-screen-off-timeout",
                "screen_off_timeout_s",
                "screen-off timeout must be greater than zero",
            );
        }
    }
    if config.power_off_on_close {
        args.push("--power-off-on-close".into());
    }
    if config.print_fps {
        args.push("--print-fps".into());
    }
}

fn build_camera_source(
    config: &ScrcpyConfig,
    args: &mut Vec<OsString>,
    warnings: &mut Vec<ConfigWarning>,
) {
    args.push("--video-source=camera".into());

    match (config.camera_id, config.camera_facing.as_deref()) {
        (Some(id), Some(_)) => {
            warn(
                warnings,
                "camera-id-and-facing",
                "camera_id/camera_facing",
                "camera_id wins over camera_facing; the facing filter is ignored",
            );
            push_value(args, "--camera-id", id);
        }
        (Some(id), None) => push_value(args, "--camera-id", id),
        (None, Some(raw)) => match resolve_camera_facing(raw) {
            Some(facing) => push_value(args, "--camera-facing", facing),
            None => warn(
                warnings,
                "invalid-camera-facing",
                "camera_facing",
                "camera facing must be back, front or external",
            ),
        },
        (None, None) => {}
    }

    let explicit_size = config.camera_size.as_deref().map(str::trim);
    match explicit_size {
        Some(raw) if !raw.is_empty() => match sanitize_camera_size(raw) {
            Some(size) => push_value(args, "--camera-size", size),
            None => {
                warn(
                    warnings,
                    "invalid-camera-size",
                    "camera_size",
                    "camera size must be WIDTHxHEIGHT",
                );
                push_value(
                    args,
                    "--camera-size",
                    camera_size_for_max_size(config.max_size),
                );
            }
        },
        _ => push_value(
            args,
            "--camera-size",
            camera_size_for_max_size(config.max_size),
        ),
    }

    if let Some(raw) = config.camera_ar.as_deref() {
        match sanitize_camera_ar(raw) {
            Some(ar) => push_value(args, "--camera-ar", ar),
            None => warn(
                warnings,
                "invalid-camera-ar",
                "camera_ar",
                "camera aspect ratio must be sensor, W:H or a positive number",
            ),
        }
    }
    if config.camera_high_speed {
        args.push("--camera-high-speed".into());
    }
    if config.camera_torch {
        args.push("--camera-torch".into());
    }
    if let Some(zoom) = config.camera_zoom {
        if zoom > 1.005 {
            push_value(args, "--camera-zoom", zoom);
        } else if zoom < 1.0 {
            warn(
                warnings,
                "invalid-camera-zoom",
                "camera_zoom",
                "camera zoom must be at least 1.0",
            );
        }
    }
}

fn build_virtual_display(
    config: &ScrcpyConfig,
    args: &mut Vec<OsString>,
    warnings: &mut Vec<ConfigWarning>,
) {
    let width = validated_virtual_dimension(config.vd_width, 1920, "vd_width", warnings);
    let height = validated_virtual_dimension(config.vd_height, 1080, "vd_height", warnings);
    let dpi = validated_virtual_dimension(config.vd_dpi, 420, "vd_dpi", warnings);
    push_value(args, "--new-display", format!("{width}x{height}/{dpi}"));
    push_value(args, "--video-buffer", 100);

    if config.no_vd_system_decorations {
        args.push("--no-vd-system-decorations".into());
    }
    if let Some(policy) = resolve_ime_policy(config.display_ime_policy.as_deref(), warnings) {
        push_value(args, "--display-ime-policy", policy);
    }
    if config.flex_display {
        args.push("--flex-display".into());
    }
}

fn validated_virtual_dimension(
    value: Option<u32>,
    fallback: u32,
    field: &'static str,
    warnings: &mut Vec<ConfigWarning>,
) -> u32 {
    match value {
        Some(0) => {
            warn(
                warnings,
                "invalid-virtual-display",
                field,
                format!("{field} must be greater than zero; using {fallback}"),
            );
            fallback
        }
        Some(value) => value,
        None => fallback,
    }
}

fn record_is_effective(config: &ScrcpyConfig) -> bool {
    config.record
        && config.record_path.as_deref().is_some_and(|path| {
            !path.as_os_str().is_empty() && !path.to_string_lossy().trim().is_empty()
        })
}

fn build_recording(
    config: &ScrcpyConfig,
    args: &mut Vec<OsString>,
    warnings: &mut Vec<ConfigWarning>,
) {
    if !config.record {
        if config.record_path.is_some() {
            warn(
                warnings,
                "record-path-without-record",
                "record_path",
                "record_path is ignored because recording is disabled",
            );
        }
        if config.record_format.is_some() {
            warn(
                warnings,
                "record-format-without-record",
                "record_format",
                "record_format is ignored because recording is disabled",
            );
        }
        return;
    }

    let Some(path) = config.record_path.as_deref() else {
        warn(
            warnings,
            "record-path-missing",
            "record_path",
            "recording was requested without a target file; recording is disabled",
        );
        return;
    };
    if path.as_os_str().is_empty() || path.to_string_lossy().trim().is_empty() {
        warn(
            warnings,
            "record-path-missing",
            "record_path",
            "recording was requested with an empty target file; recording is disabled",
        );
        return;
    }

    let target = resolve_record_target(path, config.record_format.as_deref(), warnings);
    push_pair(args, "--record", &target.path);
    push_value(args, "--record-format", target.format);

    if config.no_window {
        args.push("--no-window".into());
    }
}

fn build_playback_flags(
    config: &ScrcpyConfig,
    args: &mut Vec<OsString>,
    warnings: &mut Vec<ConfigWarning>,
) {
    if config.no_window && !record_is_effective(config) {
        warn(
            warnings,
            "no-window-without-record",
            "no_window",
            "--no-window without recording would hide the session entirely; ignored",
        );
    }
    if config.no_video_playback {
        args.push("--no-video-playback".into());
    }
    if config.no_audio_playback {
        args.push("--no-audio-playback".into());
    }
}

fn warn_unused_fields(config: &ScrcpyConfig, warnings: &mut Vec<ConfigWarning>) {
    let mode = config.session_mode;
    if mode != SessionMode::Desktop
        && (config.vd_width.is_some()
            || config.vd_height.is_some()
            || config.vd_dpi.is_some()
            || config.flex_display
            || config.no_vd_system_decorations
            || config.display_ime_policy.is_some())
    {
        warn(
            warnings,
            "virtual-display-ignored",
            "vd_*",
            "virtual-display options only apply to desktop mode",
        );
    }
    if mode != SessionMode::Camera
        && (config.camera_id.is_some()
            || config.camera_facing.is_some()
            || config.camera_size.is_some()
            || config.camera_ar.is_some()
            || config.camera_high_speed
            || config.camera_torch
            || config.camera_zoom.is_some())
    {
        warn(
            warnings,
            "camera-option-ignored",
            "camera_*",
            "camera options only apply to camera mode",
        );
    }
}

fn warn(
    warnings: &mut Vec<ConfigWarning>,
    code: &'static str,
    field: &'static str,
    message: impl Into<String>,
) {
    warnings.push(ConfigWarning::new(code, field, message));
}

fn push_pair(args: &mut Vec<OsString>, flag: &str, value: impl AsRef<OsStr>) {
    args.push(flag.into());
    args.push(value.as_ref().to_os_string());
}

fn push_value(args: &mut Vec<OsString>, flag: &str, value: impl std::fmt::Display) {
    args.push(format!("{flag}={value}").into());
}

fn pick_allowlisted(value: Option<&str>, allowed: &'static [&'static str]) -> Option<&'static str> {
    let requested = value?.trim();
    allowed
        .iter()
        .find(|candidate| requested.eq_ignore_ascii_case(candidate))
        .copied()
}

fn resolve_video_codec(value: Option<&str>, warnings: &mut Vec<ConfigWarning>) -> &'static str {
    let Some(requested) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return "h264";
    };
    match pick_allowlisted(Some(requested), VIDEO_CODECS) {
        Some(codec) => codec,
        None => {
            warn(
                warnings,
                "invalid-video-codec",
                "video_codec",
                format!("unknown video codec {requested:?}; falling back to h264"),
            );
            "h264"
        }
    }
}

fn resolve_audio_codec(
    value: Option<&str>,
    codec_override: Option<&str>,
    warnings: &mut Vec<ConfigWarning>,
) -> Option<&'static str> {
    let requested = codec_override
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| value.map(str::trim).filter(|value| !value.is_empty()));
    let requested = requested.filter(|value| !value.eq_ignore_ascii_case("auto"))?;
    let resolved = pick_allowlisted(Some(requested), AUDIO_CODECS);
    if resolved.is_none() {
        warn(
            warnings,
            "invalid-audio-codec",
            "audio_codec",
            format!("unknown audio codec {requested:?}; using scrcpy's default"),
        );
    }
    resolved
}

fn resolve_audio_source(
    value: Option<&str>,
    warnings: &mut Vec<ConfigWarning>,
) -> Option<&'static str> {
    let requested = value?.trim();
    if requested.is_empty() {
        return None;
    }
    let resolved = pick_allowlisted(Some(requested), AUDIO_SOURCES);
    if resolved.is_none() {
        warn(
            warnings,
            "invalid-audio-source",
            "audio_source",
            format!("unknown audio source {requested:?}; using scrcpy's default"),
        );
    }
    resolved
}

fn resolve_render_fit(
    value: Option<&str>,
    warnings: &mut Vec<ConfigWarning>,
) -> Option<&'static str> {
    let requested = value?.trim();
    if requested.is_empty() {
        return None;
    }
    let resolved = pick_allowlisted(Some(requested), RENDER_FITS);
    if resolved.is_none() {
        warn(
            warnings,
            "invalid-render-fit",
            "render_fit",
            format!("unknown render fit {requested:?}; using scrcpy's default"),
        );
    }
    resolved
}

fn resolve_ime_policy(
    value: Option<&str>,
    warnings: &mut Vec<ConfigWarning>,
) -> Option<&'static str> {
    let requested = value?.trim();
    if requested.is_empty() {
        return None;
    }
    let resolved = pick_allowlisted(Some(requested), IME_POLICIES);
    if resolved.is_none() {
        warn(
            warnings,
            "invalid-ime-policy",
            "display_ime_policy",
            format!("unknown IME policy {requested:?}; using scrcpy's default"),
        );
    }
    resolved
}

fn resolve_orientation(
    value: Option<&str>,
    allowed: &'static [&'static str],
    field: &'static str,
    warnings: &mut Vec<ConfigWarning>,
) -> Option<&'static str> {
    let requested = value?.trim();
    if requested.is_empty() {
        return None;
    }
    let resolved = pick_allowlisted(Some(requested), allowed).filter(|value| *value != "0");
    if resolved.is_none() && !requested.eq_ignore_ascii_case("0") {
        warn(
            warnings,
            "invalid-orientation",
            field,
            format!("unknown orientation {requested:?}; using scrcpy's default"),
        );
    }
    resolved
}

fn resolve_gamepad(value: Option<&str>, warnings: &mut Vec<ConfigWarning>) -> Option<&'static str> {
    let requested = value?.trim();
    if requested.is_empty()
        || requested.eq_ignore_ascii_case("disabled")
        || requested.eq_ignore_ascii_case("none")
        || requested.eq_ignore_ascii_case("auto")
    {
        return None;
    }
    let resolved = pick_allowlisted(Some(requested), GAMEPAD_MODES);
    if resolved.is_none() {
        warn(
            warnings,
            "invalid-gamepad-mode",
            "gamepad",
            format!("unknown gamepad mode {requested:?}; gamepad stays disabled"),
        );
    }
    resolved
}

fn resolve_render_driver(
    value: Option<&str>,
    warnings: &mut Vec<ConfigWarning>,
) -> Option<&'static str> {
    let requested = value?.trim();
    if requested.is_empty() || requested.eq_ignore_ascii_case("auto") {
        return None;
    }
    let Some(resolved) = pick_allowlisted(Some(requested), RENDER_DRIVER_VALUES) else {
        warn(
            warnings,
            "invalid-render-driver",
            "render_driver",
            format!("unknown render driver {requested:?}; using SDL's default"),
        );
        return None;
    };
    if !is_render_driver_allowed_on_os(resolved) {
        warn(
            warnings,
            "render-driver-os-mismatch",
            "render_driver",
            format!("render driver {resolved:?} is not available on this OS"),
        );
        return None;
    }
    Some(resolved)
}

fn resolve_hwdec(value: Option<&str>, warnings: &mut Vec<ConfigWarning>) -> Option<&'static str> {
    let requested = value?.trim();
    if requested.is_empty() || requested.eq_ignore_ascii_case("auto") {
        return None;
    }
    let Some(resolved) = pick_allowlisted(Some(requested), HWDEC_VALUES) else {
        warn(
            warnings,
            "invalid-hwdec",
            "hwdec",
            format!("unknown hwdec {requested:?}; using scrcpy's default"),
        );
        return None;
    };
    if !is_hwdec_allowed_on_os(resolved) {
        warn(
            warnings,
            "hwdec-os-mismatch",
            "hwdec",
            format!("hwdec {resolved:?} is not available on this OS"),
        );
        return None;
    }
    Some(resolved)
}

fn resolve_camera_facing(value: &str) -> Option<&'static str> {
    pick_allowlisted(Some(value), &["back", "front", "external"])
}

/// Device-side MediaCodec encoder names are dotted identifiers. The allowlist
/// keeps a hand-edited config from smuggling an option through the value.
pub fn sanitize_encoder_name(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    (!trimmed.is_empty()
        && trimmed.len() <= 128
        && !trimmed.starts_with('-')
        && trimmed
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-')))
    .then_some(trimmed)
}

/// `--audio-bit-rate` / `--video-bit-rate`: `<digits>` with an optional K/M
/// suffix. `8M`, `8000000` and `128K` are valid; `8MB`, `-1` and `8 M` are not.
pub fn sanitize_bit_rate(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    let (digits, has_suffix) = match trimmed.chars().last() {
        Some(last) if last.is_ascii_alphabetic() => (&trimmed[..trimmed.len() - 1], true),
        _ => (trimmed, false),
    };
    (!digits.is_empty()
        && digits.len() <= 9
        && digits.chars().all(|ch| ch.is_ascii_digit())
        && (!has_suffix
            || trimmed
                .chars()
                .last()
                .is_some_and(|ch| ch.eq_ignore_ascii_case(&'k') || ch.eq_ignore_ascii_case(&'m'))))
    .then_some(trimmed)
}

/// `--crop=width:height:x:y`.
pub fn sanitize_crop(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    let parts: Vec<&str> = trimmed.split(':').collect();
    (parts.len() == 4
        && parts.iter().all(|part| {
            !part.is_empty() && part.len() <= 5 && part.chars().all(|ch| ch.is_ascii_digit())
        }))
    .then_some(trimmed)
}

/// A window title must be printable, non-empty and bounded.
pub fn sanitize_window_title(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    (!trimmed.is_empty()
        && trimmed.chars().count() <= 128
        && !trimmed.chars().any(char::is_control))
    .then_some(trimmed)
}

/// Builds the unique `base [token]` window title used to find a mirror window.
///
/// The token is reduced to `[A-Za-z0-9_-]` and the base is shortened so the
/// whole title fits scrcpy's 128-character bound without ever truncating the
/// token. An empty/invalid base becomes `scrcpy`.
pub fn window_title_with_token(base: &str, token: &str) -> String {
    let token: String = token
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
        .take(32)
        .collect();
    let base = crate::text::sanitize_display_name(base).unwrap_or_else(|| "scrcpy".to_string());
    if token.is_empty() {
        return crate::text::truncate_chars(&base, 128, "…");
    }
    let suffix = format!(" [{token}]");
    let budget = 128usize.saturating_sub(suffix.chars().count());
    let base = crate::text::truncate_chars(&base, budget, "…");
    format!("{base}{suffix}")
}

/// `--start-app` takes an exact package, a `?prefix` or a `+package`.
pub fn sanitize_start_app(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    let prefix_len = trimmed
        .chars()
        .take_while(|ch| *ch == '?' || *ch == '+')
        .count();
    let package = &trimmed[prefix_len..];
    (!package.is_empty()
        && !package.starts_with('-')
        && package.len() <= 200
        && prefix_len <= 2
        && package
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-')))
    .then_some(trimmed)
}

/// Explicit camera capture size (`--camera-size=WxH`).
pub fn sanitize_camera_size(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    let (width, height) = trimmed.split_once('x')?;
    (!width.is_empty()
        && !height.is_empty()
        && width.len() <= 5
        && height.len() <= 5
        && width.chars().all(|ch| ch.is_ascii_digit())
        && height.chars().all(|ch| ch.is_ascii_digit()))
    .then_some(trimmed)
}

/// `--camera-ar`: `sensor`, `W:H` or a positive decimal.
fn sanitize_camera_ar(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    if trimmed.eq_ignore_ascii_case("sensor") {
        return Some(trimmed);
    }
    if let Some((width, height)) = trimmed.split_once(':') {
        if width.is_empty()
            || height.is_empty()
            || !width.chars().all(|ch| ch.is_ascii_digit())
            || !height.chars().all(|ch| ch.is_ascii_digit())
        {
            return None;
        }
        let width: u32 = width.parse().ok()?;
        let height: u32 = height.parse().ok()?;
        return (width > 0 && height > 0).then_some(trimmed);
    }
    let ratio: f64 = trimmed.parse().ok()?;
    (ratio.is_finite() && ratio > 0.0).then_some(trimmed)
}

/// Background colour token: `#RRGGBB`, `#AARRGGBB` or a short name.
fn sanitize_background_color(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    (!trimmed.is_empty()
        && trimmed.len() <= 32
        && !trimmed.starts_with('-')
        && trimmed
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '#' | '_' | '-')))
    .then_some(trimmed)
}

/// Device names can contain `:`, spaces, path separators and arbitrary
/// punctuation. The recording filename is restricted to a conservative
/// allowlist so it can never escape the chosen directory.
pub fn sanitize_record_component(input: &str) -> String {
    let cleaned: String = input
        .chars()
        .take(64)
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "device".to_string()
    } else {
        cleaned
    }
}

/// Whether a render driver can work on this OS.
pub fn is_render_driver_allowed_on_os(driver: &str) -> bool {
    match driver {
        "metal" => cfg!(target_os = "macos"),
        "direct3d" => cfg!(target_os = "windows"),
        _ => true,
    }
}

/// Whether a hwdec backend can work on this OS.
pub fn is_hwdec_allowed_on_os(value: &str) -> bool {
    match value {
        "disabled" => true,
        "vaapi" => cfg!(target_os = "linux"),
        "d3d11va" => cfg!(target_os = "windows"),
        "videotoolbox" => cfg!(target_os = "macos"),
        _ => false,
    }
}

/// Maps the profile's maximum size to a standard camera capture size.
pub fn camera_size_for_max_size(max_size: Option<u32>) -> &'static str {
    match max_size {
        Some(3840) => "3840x2160",
        Some(2560) => "2560x1440",
        Some(1920) => "1920x1080",
        Some(1600) => "1600x900",
        Some(1280) => "1280x720",
        Some(1024) => "1024x576",
        Some(800) => "800x480",
        _ => "1920x1080",
    }
}

/// A fully resolved recording destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordTarget {
    pub path: PathBuf,
    /// One of [`RECORD_FORMATS`].
    pub format: &'static str,
}

/// Resolves `--record` and `--record-format` so the filename extension and the
/// container always agree.
///
/// When no format is requested, a known extension wins and anything else
/// becomes `.mkv`. When a format is requested, a mismatching (or missing)
/// extension is replaced by that format. Warnings are appended to `warnings`.
pub fn resolve_record_target(
    path: &Path,
    requested_format: Option<&str>,
    warnings: &mut Vec<ConfigWarning>,
) -> RecordTarget {
    let requested = requested_format
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let requested_allowed = requested.and_then(|value| {
        pick_allowlisted(Some(value), RECORD_FORMATS).or_else(|| {
            warn(
                warnings,
                "invalid-record-format",
                "record_format",
                format!("unknown recording container {value:?}; deriving it from the file name"),
            );
            None
        })
    });

    let extension = path
        .extension()
        .and_then(OsStr::to_str)
        .map(str::to_ascii_lowercase);
    let extension_allowed = extension
        .as_deref()
        .and_then(|value| pick_allowlisted(Some(value), RECORD_FORMATS));

    let format = requested_allowed.or(extension_allowed).unwrap_or_else(|| {
        if extension.as_deref().is_some_and(|value| !value.is_empty()) {
            warn(
                warnings,
                "unknown-record-extension",
                "record_path",
                "unrecognised recording extension; using .mkv",
            );
        }
        "mkv"
    });

    let path = if extension.as_deref() == Some(format) {
        path.to_path_buf()
    } else {
        if extension_allowed.is_some() && requested_allowed.is_some() {
            warn(
                warnings,
                "record-format-mismatch",
                "record_path",
                format!("file extension does not match record format; using .{format}"),
            );
        }
        path.with_extension(format)
    };

    RecordTarget { path, format }
}

/// Builds the suggested recording path. The app supplies its own timestamp so
/// the core stays clock-free and testable.
pub fn suggested_record_path(
    directory: &Path,
    serial: &str,
    timestamp: &str,
    format: Option<&str>,
) -> PathBuf {
    let format = format
        .and_then(|value| pick_allowlisted(Some(value), RECORD_FORMATS))
        .unwrap_or("mkv");
    let filename = format!(
        "scrcpy_{}_{}.{}",
        sanitize_record_component(serial),
        sanitize_record_component(timestamp),
        format
    );
    directory.join(filename)
}

/// Environment overrides for a scrcpy child process.
///
/// `ADB` and `SCRCPY_SERVER_PATH` should point at the tools that were actually
/// resolved; `SDL_RENDER_VSYNC` is emitted only when the user made an explicit
/// choice.
pub fn build_scrcpy_env(
    config: &ScrcpyConfig,
    adb_path: Option<&Path>,
    server_path: Option<&Path>,
) -> Vec<(OsString, OsString)> {
    let mut env = Vec::new();
    if let Some(adb) = adb_path {
        env.push(("ADB".into(), adb.as_os_str().to_os_string()));
    }
    if let Some(server) = server_path {
        env.push((
            "SCRCPY_SERVER_PATH".into(),
            server.as_os_str().to_os_string(),
        ));
    }
    if let Some(vsync) = config.vsync {
        env.push((
            "SDL_RENDER_VSYNC".into(),
            if vsync { "1" } else { "0" }.into(),
        ));
    }
    env
}

/// Validates a config through the builder and returns only its warnings.
pub fn validate_config(config: &ScrcpyConfig) -> Vec<ConfigWarning> {
    build_scrcpy_args(config).warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_mirror() -> ScrcpyConfig {
        ScrcpyConfig::new("ZY22MGW35T")
    }

    fn args(config: &ScrcpyConfig) -> Vec<String> {
        build_scrcpy_args(config).args_lossy()
    }

    fn warnings(config: &ScrcpyConfig) -> Vec<String> {
        build_scrcpy_args(config)
            .warnings
            .into_iter()
            .map(|warning| warning.code.to_string())
            .collect()
    }

    #[test]
    fn default_mirror_arguments_are_exact() {
        assert_eq!(
            args(&default_mirror()),
            vec!["-s", "ZY22MGW35T", "--video-codec=h264", "--stay-awake",]
        );
        assert!(warnings(&default_mirror()).is_empty());
    }

    #[test]
    fn default_camera_arguments_are_exact() {
        let mut config = default_mirror();
        config.session_mode = SessionMode::Camera;
        assert_eq!(
            args(&config),
            vec![
                "-s",
                "ZY22MGW35T",
                "--video-codec=h264",
                "--video-source=camera",
                "--camera-size=1920x1080",
            ]
        );
    }

    #[test]
    fn default_desktop_arguments_are_exact() {
        let mut config = default_mirror();
        config.session_mode = SessionMode::Desktop;
        assert_eq!(
            args(&config),
            vec![
                "-s",
                "ZY22MGW35T",
                "--video-codec=h264",
                "--stay-awake",
                "--new-display=1920x1080/420",
                "--video-buffer=100",
            ]
        );
    }

    #[test]
    fn full_mirror_configuration_is_ordered_and_exact() {
        let mut config = default_mirror();
        config.video_codec = Some("h265".into());
        config.video_bit_rate = Some("8M".into());
        config.max_fps = Some(60);
        config.max_size = Some(1920);
        config.audio_codec = Some("opus".into());
        config.audio_source = Some("mic".into());
        config.audio_bit_rate = Some("128K".into());
        config.audio_buffer_ms = Some(50);
        config.always_on_top = true;
        config.fullscreen = true;
        config.borderless = true;
        config.window_title = Some("Pixel 8".into());
        config.window_width = Some(900);
        config.window_height = Some(600);
        config.render_fit = Some("letterbox".into());
        config.crop = Some("1080:1920:0:0".into());
        config.display_id = Some(2);
        config.video_encoder = Some("c2.qti.hevc.encoder".into());
        config.no_control = true;
        config.gamepad = Some("uhid".into());
        config.record_time_limit_s = Some(30);
        config.display_orientation = Some("90".into());
        config.capture_orientation = Some("flip90".into());
        config.record_orientation = Some("270".into());
        config.angle = Some(180);
        config.keep_active = true;
        config.show_touches = true;
        config.disable_screensaver = true;
        config.screen_off_timeout_s = Some(60);
        config.power_off_on_close = true;
        config.print_fps = true;
        config.start_app = Some("+com.example".into());
        config.background_color = Some("#101010".into());
        config.ignore_video_encoder_constraints = true;

        assert_eq!(
            args(&config),
            vec![
                "-s",
                "ZY22MGW35T",
                "--video-codec=h265",
                "--video-bit-rate=8M",
                "--audio-codec=opus",
                "--audio-source=mic",
                "--audio-bit-rate=128K",
                "--audio-buffer=50",
                "--always-on-top",
                "--fullscreen",
                "--window-borderless",
                "--window-title=Pixel 8",
                "--window-width=900",
                "--window-height=600",
                "--render-fit=letterbox",
                "--crop=1080:1920:0:0",
                "--display-id=2",
                "--video-encoder=c2.qti.hevc.encoder",
                "--no-control",
                "--gamepad=uhid",
                "--time-limit=30",
                "--display-orientation=90",
                "--capture-orientation=flip90",
                "--record-orientation=270",
                "--angle=180",
                "--stay-awake",
                "--keep-active",
                "--show-touches",
                "--disable-screensaver",
                "--screen-off-timeout=60",
                "--power-off-on-close",
                "--print-fps",
                "--max-fps=60",
                "--max-size=1920",
                "--start-app=+com.example",
                "--background-color=#101010",
                "--ignore-video-encoder-constraints",
            ]
        );
    }

    #[test]
    fn video_bit_rate_accepts_plain_digits_and_suffixes() {
        for value in ["8M", "8000000", "128K", "8m", " 16M "] {
            let mut config = default_mirror();
            config.video_bit_rate = Some(value.into());
            assert!(
                build_scrcpy_args(&config).has_prefix("--video-bit-rate="),
                "{value:?} should be accepted"
            );
        }
    }

    #[test]
    fn invalid_video_bit_rate_is_reported_and_dropped() {
        for value in ["", "8MB", "-1", "8 M", "1234567890", "M"] {
            let mut config = default_mirror();
            config.video_bit_rate = Some(value.into());
            let build = build_scrcpy_args(&config);
            assert!(!build.has_prefix("--video-bit-rate="), "{value:?}");
            assert!(
                build
                    .warnings
                    .iter()
                    .any(|warning| warning.code == "invalid-video-bit-rate"),
                "{value:?}"
            );
        }
    }

    #[test]
    fn unknown_codecs_fall_back_with_warnings() {
        let mut config = default_mirror();
        config.video_codec = Some("--no-audio".into());
        config.audio_codec = Some("mp3".into());
        let build = build_scrcpy_args(&config);
        assert!(build.has_arg("--video-codec=h264"));
        assert!(!build.has_prefix("--audio-codec="));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "invalid-video-codec")
        );
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "invalid-audio-codec")
        );
    }

    #[test]
    fn audio_options_are_omitted_when_audio_is_disabled() {
        let mut config = default_mirror();
        config.audio = false;
        config.audio_codec = Some("opus".into());
        config.audio_source = Some("mic".into());
        config.audio_bit_rate = Some("128K".into());
        config.audio_buffer_ms = Some(20);
        let build = build_scrcpy_args(&config);
        assert!(build.has_arg("--no-audio"));
        assert!(!build.has_prefix("--audio-"));
        assert!(
            build
                .warnings
                .iter()
                .filter(|warning| warning.code == "audio-option-ignored")
                .count()
                >= 4
        );
    }

    #[test]
    fn audio_codec_override_wins() {
        let mut config = default_mirror();
        config.audio_codec = Some("aac".into());
        let build = build_scrcpy_args_with_audio_codec(&config, Some("flac"));
        assert!(build.has_arg("--audio-codec=flac"));
    }

    #[test]
    fn audio_dup_requires_the_playback_source() {
        let mut config = default_mirror();
        config.audio_dup = true;
        let build = build_scrcpy_args(&config);
        assert!(!build.has_arg("--audio-dup"));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "audio-dup-requires-playback")
        );

        config.audio_source = Some("playback".into());
        let build = build_scrcpy_args(&config);
        assert!(build.has_arg("--audio-source=playback"));
        assert!(build.has_arg("--audio-dup"));
        assert!(
            !build
                .warnings
                .iter()
                .any(|w| w.code == "audio-dup-requires-playback")
        );
    }

    #[test]
    fn audio_dup_is_ignored_when_audio_is_disabled() {
        let mut config = default_mirror();
        config.audio = false;
        config.audio_dup = true;
        config.audio_source = Some("playback".into());
        let build = build_scrcpy_args(&config);
        assert!(build.has_arg("--no-audio"));
        assert!(!build.has_arg("--audio-dup"));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "audio-option-ignored")
        );
    }

    #[test]
    fn auto_values_add_no_flags() {
        let mut config = default_mirror();
        config.audio_codec = Some("auto".into());
        config.render_driver = Some("auto".into());
        config.hwdec = Some("auto".into());
        config.gamepad = Some("disabled".into());
        let build = build_scrcpy_args(&config);
        assert!(!build.has_prefix("--audio-codec="));
        assert!(!build.has_prefix("--render-driver="));
        assert!(!build.has_prefix("--hwdec="));
        assert!(!build.has_prefix("--gamepad="));
        assert!(build.warnings.is_empty());
    }

    #[test]
    fn hid_flags_are_dropped_without_control() {
        let mut config = default_mirror();
        config.hid_keyboard = true;
        config.hid_mouse = true;
        config.no_control = true;
        let build = build_scrcpy_args(&config);
        assert!(!build.has_arg("--keyboard=uhid"));
        assert!(!build.has_arg("--mouse=uhid"));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "hid-with-no-control")
        );
    }

    #[test]
    fn otg_usb_branch_is_minimal() {
        let mut config = default_mirror();
        config.otg = true;
        config.hid_keyboard = true;
        assert_eq!(args(&config), vec!["-s", "ZY22MGW35T", "--otg"]);
    }

    #[test]
    fn otg_wireless_branch_disables_video_and_audio() {
        let mut config = ScrcpyConfig::new("adb-XY._adb-tls-connect._tcp");
        config.otg = true;
        config.hid_keyboard = true;
        config.hid_mouse = true;
        assert_eq!(
            args(&config),
            vec![
                "-s",
                "adb-XY._adb-tls-connect._tcp",
                "--no-video",
                "--no-audio",
                "--keyboard=uhid",
                "--mouse=uhid",
            ]
        );
    }

    #[test]
    fn otg_without_hid_is_ignored() {
        let mut config = default_mirror();
        config.otg = true;
        let build = build_scrcpy_args(&config);
        assert!(!build.has_arg("--otg"));
        assert!(build.has_arg("--video-codec=h264"));
        assert!(build.warnings.iter().any(|w| w.code == "otg-without-hid"));
    }

    #[test]
    fn otg_in_camera_mode_is_ignored() {
        let mut config = default_mirror();
        config.session_mode = SessionMode::Camera;
        config.otg = true;
        config.hid_keyboard = true;
        let build = build_scrcpy_args(&config);
        assert!(!build.has_arg("--otg"));
        assert!(build.warnings.iter().any(|w| w.code == "otg-ignored-mode"));
    }

    #[test]
    fn camera_size_mapping_matches_the_profile() {
        let mut config = default_mirror();
        config.session_mode = SessionMode::Camera;
        config.max_size = Some(1280);
        assert!(args(&config).contains(&"--camera-size=1280x720".to_string()));

        config.camera_size = Some("640x480".into());
        let build = build_scrcpy_args(&config);
        assert!(build.has_arg("--camera-size=640x480"));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "camera-max-size-ignored")
        );
    }

    #[test]
    fn camera_id_wins_over_facing() {
        let mut config = default_mirror();
        config.session_mode = SessionMode::Camera;
        config.camera_id = Some(1);
        config.camera_facing = Some("front".into());
        let build = build_scrcpy_args(&config);
        assert!(build.has_arg("--camera-id=1"));
        assert!(!build.has_prefix("--camera-facing="));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "camera-id-and-facing")
        );
    }

    #[test]
    fn camera_options_only_apply_to_camera_mode() {
        let mut config = default_mirror();
        config.camera_id = Some(1);
        config.camera_torch = true;
        let build = build_scrcpy_args(&config);
        assert!(!build.has_prefix("--camera-"));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "camera-option-ignored")
        );
    }

    #[test]
    fn camera_fps_uses_the_camera_flag() {
        let mut config = default_mirror();
        config.session_mode = SessionMode::Camera;
        config.max_fps = Some(30);
        let build = build_scrcpy_args(&config);
        assert!(build.has_arg("--camera-fps"));
        assert!(build.has_arg("30"));
        assert!(!build.has_prefix("--max-fps="));
    }

    #[test]
    fn camera_high_speed_without_fps_defaults_to_60() {
        let mut config = default_mirror();
        config.session_mode = SessionMode::Camera;
        config.camera_high_speed = true;
        let build = build_scrcpy_args(&config);
        assert!(build.has_arg("--camera-fps"));
        assert!(build.has_arg("60"));
        assert!(build.has_arg("--camera-high-speed"));
    }

    #[test]
    fn display_id_only_applies_to_mirror() {
        let mut config = default_mirror();
        config.session_mode = SessionMode::Desktop;
        config.display_id = Some(1);
        let build = build_scrcpy_args(&config);
        assert!(!build.has_prefix("--display-id="));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "display-id-ignored")
        );
    }

    #[test]
    fn virtual_display_options_are_ignored_outside_desktop() {
        let mut config = default_mirror();
        config.vd_width = Some(1280);
        config.flex_display = true;
        let build = build_scrcpy_args(&config);
        assert!(!build.has_prefix("--new-display="));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "virtual-display-ignored")
        );
    }

    #[test]
    fn desktop_uses_custom_virtual_display_dimensions() {
        let mut config = default_mirror();
        config.session_mode = SessionMode::Desktop;
        config.vd_width = Some(1280);
        config.vd_height = Some(720);
        config.vd_dpi = Some(240);
        config.no_vd_system_decorations = true;
        config.display_ime_policy = Some("hide".into());
        config.flex_display = true;
        let build = build_scrcpy_args(&config);
        assert!(build.has_arg("--new-display=1280x720/240"));
        assert!(build.has_arg("--no-vd-system-decorations"));
        assert!(build.has_arg("--display-ime-policy=hide"));
        assert!(build.has_arg("--flex-display"));
    }

    #[test]
    fn zero_virtual_dimension_falls_back() {
        let mut config = default_mirror();
        config.session_mode = SessionMode::Desktop;
        config.vd_width = Some(0);
        let build = build_scrcpy_args(&config);
        assert!(build.has_arg("--new-display=1920x1080/420"));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "invalid-virtual-display")
        );
    }

    #[test]
    fn fullscreen_skips_saved_window_position() {
        let mut config = default_mirror();
        config.window_x = Some(100);
        config.window_y = Some(-50);
        config.fullscreen = true;
        let build = build_scrcpy_args(&config);
        assert!(!build.has_prefix("--window-x="));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "window-position-fullscreen")
        );
    }

    #[test]
    fn window_position_is_passed_in_mirror_mode() {
        let mut config = default_mirror();
        config.window_x = Some(100);
        config.window_y = Some(-50);
        let args = args(&config);
        assert!(args.contains(&"--window-x=100".to_string()));
        assert!(args.contains(&"--window-y=-50".to_string()));
    }

    #[test]
    fn tiny_window_dimensions_are_dropped() {
        let mut config = default_mirror();
        config.window_width = Some(99);
        config.window_height = Some(100);
        let build = build_scrcpy_args(&config);
        assert!(!build.has_prefix("--window-width="));
        assert!(build.has_arg("--window-height=100"));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "window-size-too-small")
        );
    }

    #[test]
    fn record_flag_extension_and_format_stay_consistent() {
        let mut config = default_mirror();
        config.record = true;
        config.record_path = Some(PathBuf::from(r"C:\Users\me\Videos\clip"));
        let build = build_scrcpy_args(&config);
        assert!(build.has_arg("--record"));
        assert!(
            build
                .args
                .iter()
                .any(|arg| arg == Path::new(r"C:\Users\me\Videos\clip.mkv"))
        );
        assert!(build.has_arg("--record-format=mkv"));
        assert!(!build.has_arg("--no-window"));
    }

    #[test]
    fn record_format_rewrites_mismatching_extension() {
        let mut config = default_mirror();
        config.record = true;
        config.record_path = Some(PathBuf::from("clip.mkv"));
        config.record_format = Some("mp4".into());
        let build = build_scrcpy_args(&config);
        assert!(build.args.iter().any(|arg| arg == Path::new("clip.mp4")));
        assert!(build.has_arg("--record-format=mp4"));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "record-format-mismatch")
        );
    }

    #[test]
    fn record_without_path_is_disabled_with_warning() {
        let mut config = default_mirror();
        config.record = true;
        config.no_window = true;
        let build = build_scrcpy_args(&config);
        assert!(!build.has_arg("--record"));
        assert!(!build.has_arg("--no-window"));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "record-path-missing")
        );
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "no-window-without-record")
        );
    }

    #[test]
    fn recording_accepts_record_only_with_no_window() {
        let mut config = default_mirror();
        config.record = true;
        config.record_path = Some(PathBuf::from("clip.mkv"));
        config.no_window = true;
        config.record_no_playback = true;
        config.no_video_playback = true;
        config.no_audio_playback = true;
        let build = build_scrcpy_args(&config);
        assert!(build.has_arg("--no-window"));
        assert!(build.has_arg("--no-playback"));
        assert!(build.has_arg("--no-video-playback"));
        assert!(build.has_arg("--no-audio-playback"));
    }

    #[test]
    fn record_options_are_reported_when_recording_is_off() {
        let mut config = default_mirror();
        config.record_path = Some(PathBuf::from("clip.mkv"));
        config.record_format = Some("mkv".into());
        config.no_window = true;
        config.record_no_playback = true;
        let codes = warnings(&config);
        assert!(codes.contains(&"record-path-without-record".to_string()));
        assert!(codes.contains(&"record-format-without-record".to_string()));
        assert!(codes.contains(&"no-window-without-record".to_string()));
        assert!(codes.contains(&"no-playback-without-record".to_string()));
    }

    #[test]
    fn path_with_spaces_chinese_and_quotes_is_one_argument() {
        let mut config = default_mirror();
        config.record = true;
        let path = PathBuf::from(r#"D:\我的 视频\a "quote" & clip.mkv"#);
        config.record_path = Some(path.clone());
        let build = build_scrcpy_args(&config);
        let record_index = build.args.iter().position(|arg| arg == "--record").unwrap();
        assert_eq!(build.args[record_index + 1], path.as_os_str());
    }

    #[test]
    fn window_title_with_chinese_stays_one_argument() {
        let mut config = default_mirror();
        config.window_title = Some("我的手机 (客厅)".into());
        let build = build_scrcpy_args(&config);
        assert!(
            build
                .args
                .iter()
                .any(|arg| arg == OsStr::new("--window-title=我的手机 (客厅)"))
        );
    }

    #[test]
    fn title_with_control_characters_is_dropped() {
        let mut config = default_mirror();
        config.window_title = Some("evil\nnewline".into());
        let build = build_scrcpy_args(&config);
        assert!(!build.has_prefix("--window-title="));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "invalid-window-title")
        );
    }

    #[test]
    fn window_title_token_is_bounded_and_lookup_safe() {
        assert_eq!(
            window_title_with_token("我的手机", "pid-123_abc"),
            "我的手机 [pid-123_abc]"
        );
        assert_eq!(window_title_with_token("\n", ""), "scrcpy");
        assert_eq!(window_title_with_token("a", "!!\u{202e}"), "a");

        let title = window_title_with_token(&"x".repeat(200), &"t".repeat(80));
        assert!(title.chars().count() <= 128);
        assert!(title.ends_with("[tttttttttttttttttttttttttttttttt]"));
        assert!(!title.contains('\n'));
    }

    #[test]
    fn whitespace_only_record_path_is_rejected() {
        let mut config = default_mirror();
        config.record = true;
        config.record_path = Some(PathBuf::from("   "));
        config.no_window = true;
        let build = build_scrcpy_args(&config);
        assert!(!build.has_arg("--record"));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "record-path-missing")
        );
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "no-window-without-record")
        );
    }

    #[test]
    fn render_driver_and_hwdec_allowlists_reject_injection() {
        let mut config = default_mirror();
        config.render_driver = Some("--no-audio".into());
        config.hwdec = Some("--no-audio".into());
        let build = build_scrcpy_args(&config);
        assert!(!build.has_prefix("--render-driver="));
        assert!(!build.has_prefix("--hwdec="));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "invalid-render-driver")
        );
        assert!(build.warnings.iter().any(|w| w.code == "invalid-hwdec"));
    }

    #[test]
    fn os_specific_backends_are_validated() {
        let mut config = default_mirror();
        config.render_driver = Some("metal".into());
        config.hwdec = Some("videotoolbox".into());
        let build = build_scrcpy_args(&config);
        #[cfg(not(target_os = "macos"))]
        {
            assert!(!build.has_prefix("--render-driver="));
            assert!(!build.has_prefix("--hwdec="));
            assert!(
                build
                    .warnings
                    .iter()
                    .any(|w| w.code == "render-driver-os-mismatch")
            );
        }
        #[cfg(target_os = "macos")]
        {
            assert!(build.has_arg("--render-driver=metal"));
            assert!(build.has_arg("--hwdec=videotoolbox"));
        }
    }

    #[test]
    fn orientations_are_allowlisted_and_zero_is_omitted() {
        let mut config = default_mirror();
        config.display_orientation = Some("0".into());
        config.capture_orientation = Some("banana".into());
        config.record_orientation = Some("flip90".into());
        config.angle = Some(45);
        let build = build_scrcpy_args(&config);
        assert!(!build.has_prefix("--display-orientation="));
        assert!(!build.has_prefix("--capture-orientation="));
        assert!(!build.has_prefix("--record-orientation="));
        assert!(!build.has_prefix("--angle="));
        assert!(
            build
                .warnings
                .iter()
                .filter(|warning| warning.code == "invalid-orientation")
                .count()
                >= 2
        );
        assert!(build.warnings.iter().any(|w| w.code == "invalid-angle"));
    }

    #[test]
    fn start_app_forms_are_accepted() {
        for value in [
            "com.example.app",
            "?com.example",
            "+com.example",
            "?+com.example.app",
        ] {
            let mut config = default_mirror();
            config.start_app = Some(value.into());
            let build = build_scrcpy_args(&config);
            assert!(
                build.has_prefix("--start-app="),
                "{value:?} should be accepted"
            );
        }
    }

    #[test]
    fn start_app_rejects_flags_and_bad_packages() {
        let long_package = "a".repeat(201);
        for value in [
            "",
            "-x",
            "com/example",
            "com.example app",
            "???pkg",
            long_package.as_str(),
        ] {
            let mut config = default_mirror();
            config.start_app = Some(value.into());
            let build = build_scrcpy_args(&config);
            assert!(!build.has_prefix("--start-app="), "{value:?}");
            assert!(build.warnings.iter().any(|w| w.code == "invalid-start-app"));
        }
    }

    #[test]
    fn crop_and_camera_size_validators() {
        assert!(sanitize_crop("1080:1920:0:0").is_some());
        assert!(sanitize_crop("1080:1920:0").is_none());
        assert!(sanitize_crop("1080:1920:0:abc").is_none());
        assert!(sanitize_camera_size("1920x1080").is_some());
        assert!(sanitize_camera_size("1920X1080").is_none());
        assert!(sanitize_camera_size("0x0").is_some());
    }

    #[test]
    fn turn_off_screen_requires_control() {
        let mut config = default_mirror();
        config.turn_screen_off = true;
        let build = build_scrcpy_args(&config);
        assert!(build.has_arg("--turn-screen-off"));
        assert!(build.has_arg("--no-power-on"));

        config.no_control = true;
        let build = build_scrcpy_args(&config);
        assert!(!build.has_arg("--turn-screen-off"));
        assert!(
            build
                .warnings
                .iter()
                .any(|w| w.code == "turn-off-with-no-control")
        );
    }

    #[test]
    fn env_overrides_are_exact() {
        let mut config = default_mirror();
        config.vsync = Some(false);
        let env = build_scrcpy_env(
            &config,
            Some(Path::new(r"C:\tools\adb.exe")),
            Some(Path::new(r"C:\tools\scrcpy-server")),
        );
        assert_eq!(
            env,
            vec![
                ("ADB".into(), OsString::from(r"C:\tools\adb.exe")),
                (
                    "SCRCPY_SERVER_PATH".into(),
                    OsString::from(r"C:\tools\scrcpy-server")
                ),
                ("SDL_RENDER_VSYNC".into(), OsString::from("0")),
            ]
        );
        assert!(build_scrcpy_env(&config, None, None)[0].1 == "0");
    }

    #[test]
    fn empty_device_omits_s() {
        let config = ScrcpyConfig::default();
        assert!(!args(&config).contains(&"-s".to_string()));
    }

    #[test]
    fn suggested_record_path_is_sanitized() {
        let path = suggested_record_path(
            Path::new(r"C:\Videos"),
            "adb-X._adb-tls-connect._tcp",
            "20261210_120000",
            Some("mp4"),
        );
        assert_eq!(
            path,
            PathBuf::from(r"C:\Videos\scrcpy_adb-X._adb-tls-connect._tcp_20261210_120000.mp4")
        );
        let bad = suggested_record_path(Path::new("."), "a/b:c", "stamp/../x", None);
        assert_eq!(
            bad.file_name().unwrap().to_string_lossy(),
            "scrcpy_a_b_c_stamp_.._x.mkv"
        );
    }

    #[test]
    fn validate_config_delegates_to_the_builder() {
        let mut config = default_mirror();
        config.capture_orientation = Some("bad".into());
        assert!(
            validate_config(&config)
                .iter()
                .any(|warning| warning.code == "invalid-orientation")
        );
    }
}
