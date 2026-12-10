//! Launch configuration model.
//!
//! `ScrcpyConfig` is deliberately a plain serde type: the UI edits it, the
//! core validates it, and [`crate::scrcpy::args`] is the only module that turns
//! it into process arguments. Optional values mean "use scrcpy's default"; the
//! builder never guesses a value without a matching flag.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Which scrcpy video source the session uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SessionMode {
    /// Mirror the device display (the default).
    #[default]
    Mirror,
    /// Mirror the device camera.
    Camera,
    /// Create and mirror a virtual display ("desktop" mode).
    Desktop,
}

impl SessionMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mirror => "mirror",
            Self::Camera => "camera",
            Self::Desktop => "desktop",
        }
    }

    /// Case-insensitive parser for config/UI values.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "mirror" => Some(Self::Mirror),
            "camera" => Some(Self::Camera),
            "desktop" => Some(Self::Desktop),
            _ => None,
        }
    }
}

impl std::str::FromStr for SessionMode {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).ok_or(())
    }
}

/// Everything needed to launch one scrcpy session.
///
/// The default profile matches the design document: audio on, control on,
/// device kept awake. `Default` is what a new session starts with; the app may
/// then overlay persisted user preferences.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScrcpyConfig {
    /// Device serial; empty means "let scrcpy pick the only device".
    pub device: String,
    pub session_mode: SessionMode,

    // Video source and encoding.
    /// `h264` (default), `h265`, `av1`, `vp8` or `vp9`; invalid values fall
    /// back to `h264` with a warning.
    pub video_codec: Option<String>,
    /// Video bit rate such as `8M`, `8000000` or `128K`.
    pub video_bit_rate: Option<String>,
    /// `--max-fps` (camera mode uses `--camera-fps`).
    pub max_fps: Option<u32>,
    /// `--max-size` in pixels; `None` or `0` keeps the native size.
    pub max_size: Option<u32>,
    /// Device-side MediaCodec encoder name (`--video-encoder`).
    pub video_encoder: Option<String>,
    /// `--crop=width:height:x:y`.
    pub crop: Option<String>,

    // Audio.
    pub audio: bool,
    pub audio_codec: Option<String>,
    pub audio_source: Option<String>,
    pub audio_bit_rate: Option<String>,
    pub audio_buffer_ms: Option<u32>,
    /// `--audio-dup`: duplicate playback audio on the device. Only valid with
    /// `--audio-source=playback`.
    pub audio_dup: bool,

    // Window.
    pub always_on_top: bool,
    pub fullscreen: bool,
    pub borderless: bool,
    pub window_title: Option<String>,
    pub window_width: Option<u32>,
    pub window_height: Option<u32>,
    pub window_x: Option<i32>,
    pub window_y: Option<i32>,
    pub render_driver: Option<String>,
    pub hwdec: Option<String>,
    pub render_fit: Option<String>,
    /// Re-assert SDL renderer VSync; `None` leaves `SDL_RENDER_VSYNC` unset.
    pub vsync: Option<bool>,

    // Device behaviour.
    pub stay_awake: bool,
    /// `--turn-screen-off` plus `--no-power-on` (requires control).
    pub turn_screen_off: bool,
    pub keep_active: bool,
    /// Read-only mirroring (`--no-control`).
    pub no_control: bool,
    pub show_touches: bool,
    pub disable_screensaver: bool,
    pub screen_off_timeout_s: Option<u32>,
    pub power_off_on_close: bool,
    pub print_fps: bool,
    pub hid_keyboard: bool,
    pub hid_mouse: bool,
    /// Pure OTG mode; only meaningful together with a HID keyboard/mouse.
    pub otg: bool,
    /// `uhid` or `aoa`; `None` keeps scrcpy's default.
    pub gamepad: Option<String>,

    // Recording.
    pub record: bool,
    /// Exact target file. The app builds this from its Videos directory, the
    /// device serial and its own clock; the core only fixes the extension.
    pub record_path: Option<PathBuf>,
    pub record_format: Option<String>,
    pub record_time_limit_s: Option<u32>,
    /// `--no-playback` (both audio and video playback).
    pub record_no_playback: bool,
    pub no_window: bool,
    pub no_video_playback: bool,
    pub no_audio_playback: bool,

    // Camera mode.
    pub camera_facing: Option<String>,
    pub camera_id: Option<u32>,
    /// Explicit `--camera-size=WxH`.
    pub camera_size: Option<String>,
    /// `--camera-ar`.
    pub camera_ar: Option<String>,
    pub camera_high_speed: bool,
    pub camera_torch: bool,
    /// `--camera-zoom`; values at or below 1.005 are treated as "not set".
    pub camera_zoom: Option<f32>,

    // Display selection and virtual display.
    pub display_id: Option<u32>,
    pub display_orientation: Option<String>,
    pub capture_orientation: Option<String>,
    pub record_orientation: Option<String>,
    /// `--angle`, only 0/90/180/270.
    pub angle: Option<u32>,
    pub vd_width: Option<u32>,
    pub vd_height: Option<u32>,
    pub vd_dpi: Option<u32>,
    pub no_vd_system_decorations: bool,
    pub display_ime_policy: Option<String>,
    pub flex_display: bool,

    // Misc.
    /// `--start-app`: `package`, `?prefix` or `+package`.
    pub start_app: Option<String>,
    pub background_color: Option<String>,
    pub ignore_video_encoder_constraints: bool,
}

impl Default for ScrcpyConfig {
    fn default() -> Self {
        Self {
            device: String::new(),
            session_mode: SessionMode::Mirror,
            video_codec: None,
            video_bit_rate: None,
            max_fps: None,
            max_size: None,
            video_encoder: None,
            crop: None,
            audio: true,
            audio_codec: None,
            audio_source: None,
            audio_bit_rate: None,
            audio_buffer_ms: None,
            audio_dup: false,
            always_on_top: false,
            fullscreen: false,
            borderless: false,
            window_title: None,
            window_width: None,
            window_height: None,
            window_x: None,
            window_y: None,
            render_driver: None,
            hwdec: None,
            render_fit: None,
            vsync: None,
            stay_awake: true,
            turn_screen_off: false,
            keep_active: false,
            no_control: false,
            show_touches: false,
            disable_screensaver: false,
            screen_off_timeout_s: None,
            power_off_on_close: false,
            print_fps: false,
            hid_keyboard: false,
            hid_mouse: false,
            otg: false,
            gamepad: None,
            record: false,
            record_path: None,
            record_format: None,
            record_time_limit_s: None,
            record_no_playback: false,
            no_window: false,
            no_video_playback: false,
            no_audio_playback: false,
            camera_facing: None,
            camera_id: None,
            camera_size: None,
            camera_ar: None,
            camera_high_speed: false,
            camera_torch: false,
            camera_zoom: None,
            display_id: None,
            display_orientation: None,
            capture_orientation: None,
            record_orientation: None,
            angle: None,
            vd_width: None,
            vd_height: None,
            vd_dpi: None,
            no_vd_system_decorations: false,
            display_ime_policy: None,
            flex_display: false,
            start_app: None,
            background_color: None,
            ignore_video_encoder_constraints: false,
        }
    }
}

impl ScrcpyConfig {
    /// A default mirror profile for `serial`.
    pub fn new(serial: impl Into<String>) -> Self {
        Self {
            device: serial.into(),
            ..Self::default()
        }
    }

    /// Whether a process for this config is expected to expose a mirror window.
    pub fn has_mirror_window(&self) -> bool {
        !self.no_window
    }
}

/// A non-fatal problem found while turning a config into arguments.
///
/// The app can show these as inline hints; the builder always produces a valid
/// argument list by dropping or normalising the conflicting field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConfigWarning {
    /// Stable machine code (`camera-id-and-facing`, ...).
    pub code: &'static str,
    /// Config field that was ignored or normalised.
    pub field: &'static str,
    /// English developer-facing detail; the UI localises by `code`.
    pub message: String,
}

impl ConfigWarning {
    pub fn new(code: &'static str, field: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            field,
            message: message.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_profile_matches_the_design_defaults() {
        let config = ScrcpyConfig::default();
        assert_eq!(config.session_mode, SessionMode::Mirror);
        assert!(config.audio);
        assert!(config.stay_awake);
        assert!(!config.no_control);
        assert!(config.device.is_empty());
    }

    #[test]
    fn missing_serde_fields_use_defaults() {
        let config: ScrcpyConfig = serde_json::from_str(r#"{"device":"SERIAL"}"#).unwrap();
        assert_eq!(config.device, "SERIAL");
        assert!(config.audio);
        assert!(config.stay_awake);
        assert_eq!(config.session_mode, SessionMode::Mirror);
    }

    #[test]
    fn unknown_serde_fields_are_ignored() {
        let config: ScrcpyConfig =
            serde_json::from_str(r#"{"device":"SERIAL","future_field":true}"#).unwrap();
        assert_eq!(config.device, "SERIAL");
    }

    #[test]
    fn config_round_trips_through_json() {
        let mut config = ScrcpyConfig::new("192.168.1.50:5555");
        config.session_mode = SessionMode::Camera;
        config.record = true;
        config.record_path = Some(PathBuf::from(r"C:\Users\me\Videos\clip.mkv"));
        config.window_title = Some("我的手机".to_string());
        let encoded = serde_json::to_string(&config).unwrap();
        let decoded: ScrcpyConfig = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, config);
    }

    #[test]
    fn session_mode_parses_case_insensitively() {
        assert_eq!(SessionMode::parse("Camera"), Some(SessionMode::Camera));
        assert_eq!(SessionMode::parse(" DESKTOP "), Some(SessionMode::Desktop));
        assert_eq!(SessionMode::parse("otg"), None);
        assert_eq!(SessionMode::default().as_str(), "mirror");
    }

    #[test]
    fn unknown_session_mode_fails_to_deserialize() {
        let result = serde_json::from_str::<ScrcpyConfig>(r#"{"session_mode":"hologram"}"#);
        assert!(result.is_err());
    }

    #[test]
    fn mirror_window_prediction() {
        let mut config = ScrcpyConfig::new("SERIAL");
        assert!(config.has_mirror_window());
        config.fullscreen = true;
        assert!(config.has_mirror_window());
        config.no_window = true;
        assert!(!config.has_mirror_window());
    }
}
