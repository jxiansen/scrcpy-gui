//! scrcpy-facing pure logic: arguments, environment, logs, exit codes and
//! version/help probes.

pub mod args;
pub mod exit;
pub mod logs;
pub mod probe;

pub use args::{
    ANGLE_VALUES, AUDIO_CODECS, AUDIO_SOURCES, ArgBuild, GAMEPAD_MODES, HWDEC_VALUES, IME_POLICIES,
    ORIENTATION_VALUES, RECORD_FORMATS, RECORD_ORIENTATION_VALUES, RENDER_DRIVER_VALUES,
    RENDER_FITS, RecordTarget, VIDEO_CODECS, build_scrcpy_args, build_scrcpy_args_with_audio_codec,
    build_scrcpy_env, camera_size_for_max_size, is_hwdec_allowed_on_os,
    is_render_driver_allowed_on_os, resolve_record_target, sanitize_bit_rate, sanitize_camera_size,
    sanitize_crop, sanitize_encoder_name, sanitize_record_component, sanitize_start_app,
    sanitize_window_title, suggested_record_path, validate_config, window_title_with_token,
};
pub use exit::{ExitMeaning, ExitOutcome, classify_exit_code, exit_code};
pub use logs::{LogLevel, LogLine, MAX_LOG_LINE_CHARS, parse_log_line, parse_log_lines};
pub use probe::{
    ScrcpyVersion, parse_dependencies, parse_help_flags, parse_scrcpy_version, supports_flag,
};
