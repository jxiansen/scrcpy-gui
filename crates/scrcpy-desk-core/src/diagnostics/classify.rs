//! Raw scrcpy/adb error text to a category, code and actionable user step.
//!
//! The four categories are the ones from the design document's error layering:
//!
//! - **Tool**: adb/scrcpy/server missing, version mismatch, checksum/archive.
//! - **Connection**: no device, unauthorized, offline, permissions, port.
//! - **Launch**: server push, encoder/video stream, audio codec.
//! - **Runtime**: the device left or the renderer failed after startup.
//!
//! Classification is fixture-driven and deliberately conservative: an
//! unrecognised string becomes `Unknown` with the raw excerpt and an "open the
//! log" action rather than a misleading guess.

use serde::{Deserialize, Serialize};

use crate::text::truncate_chars;

/// The error layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCategory {
    Tool,
    Connection,
    Launch,
    Runtime,
    Unknown,
}

impl ErrorCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tool => "tool",
            Self::Connection => "connection",
            Self::Launch => "launch",
            Self::Runtime => "runtime",
            Self::Unknown => "unknown",
        }
    }

    pub fn i18n_key(self) -> &'static str {
        match self {
            Self::Tool => "error.category.tool",
            Self::Connection => "error.category.connection",
            Self::Launch => "error.category.launch",
            Self::Runtime => "error.category.runtime",
            Self::Unknown => "error.category.unknown",
        }
    }
}

/// A stable machine code for the specific failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    NoDevices,
    Unauthorized,
    Offline,
    NoPermissions,
    PermissionDenied,
    MultipleDevices,
    UsbDebuggingSecurity,
    AddressInUse,
    AdbNotFound,
    ScrcpyNotFound,
    AdbVersionMismatch,
    AdbServerFailed,
    ServerMissing,
    ServerInstallFailed,
    VideoEncoderFailed,
    VideoStreamFailed,
    AudioCodecFailed,
    LaunchFailed,
    DeviceDisconnected,
    RendererFailed,
    ChecksumMismatch,
    Archive,
    Unknown,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoDevices => "no_devices",
            Self::Unauthorized => "unauthorized",
            Self::Offline => "offline",
            Self::NoPermissions => "no_permissions",
            Self::PermissionDenied => "permission_denied",
            Self::MultipleDevices => "multiple_devices",
            Self::UsbDebuggingSecurity => "usb_debugging_security",
            Self::AddressInUse => "address_in_use",
            Self::AdbNotFound => "adb_not_found",
            Self::ScrcpyNotFound => "scrcpy_not_found",
            Self::AdbVersionMismatch => "adb_version_mismatch",
            Self::AdbServerFailed => "adb_server_failed",
            Self::ServerMissing => "server_missing",
            Self::ServerInstallFailed => "server_install_failed",
            Self::VideoEncoderFailed => "video_encoder_failed",
            Self::VideoStreamFailed => "video_stream_failed",
            Self::AudioCodecFailed => "audio_codec_failed",
            Self::LaunchFailed => "launch_failed",
            Self::DeviceDisconnected => "device_disconnected",
            Self::RendererFailed => "renderer_failed",
            Self::ChecksumMismatch => "checksum_mismatch",
            Self::Archive => "archive",
            Self::Unknown => "unknown",
        }
    }

    pub fn category(self) -> ErrorCategory {
        match self {
            Self::AdbNotFound
            | Self::ScrcpyNotFound
            | Self::AdbVersionMismatch
            | Self::AdbServerFailed
            | Self::ServerMissing
            | Self::ChecksumMismatch
            | Self::Archive => ErrorCategory::Tool,
            Self::NoDevices
            | Self::Unauthorized
            | Self::Offline
            | Self::NoPermissions
            | Self::PermissionDenied
            | Self::MultipleDevices
            | Self::UsbDebuggingSecurity
            | Self::AddressInUse => ErrorCategory::Connection,
            Self::ServerInstallFailed
            | Self::VideoEncoderFailed
            | Self::VideoStreamFailed
            | Self::AudioCodecFailed
            | Self::LaunchFailed => ErrorCategory::Launch,
            Self::DeviceDisconnected | Self::RendererFailed => ErrorCategory::Runtime,
            Self::Unknown => ErrorCategory::Unknown,
        }
    }

    /// Short English summary; the UI renders a localised string by `as_str`.
    pub fn summary(self) -> &'static str {
        match self {
            Self::NoDevices => "No Android device is connected or authorised.",
            Self::Unauthorized => "The phone has not accepted this computer's debugging key.",
            Self::Offline => "The device is listed but adb cannot talk to it.",
            Self::NoPermissions => "The USB device node is not accessible to this user.",
            Self::PermissionDenied => "A permission was denied.",
            Self::MultipleDevices => "More than one device is connected and no serial was chosen.",
            Self::UsbDebuggingSecurity => "USB debugging (Security settings) is incompatible.",
            Self::AddressInUse => "The adb port is already in use.",
            Self::AdbNotFound => "The adb executable could not be found.",
            Self::ScrcpyNotFound => "The scrcpy executable could not be found.",
            Self::AdbVersionMismatch => "The adb client and server versions do not match.",
            Self::AdbServerFailed => "The adb server could not be started.",
            Self::ServerMissing => "scrcpy-server is missing from the scrcpy installation.",
            Self::ServerInstallFailed => "scrcpy-server could not be installed on the device.",
            Self::VideoEncoderFailed => "The device failed to initialise a video encoder.",
            Self::VideoStreamFailed => "The video stream could not be opened.",
            Self::AudioCodecFailed => "The device failed to initialise an audio encoder.",
            Self::LaunchFailed => "scrcpy could not start.",
            Self::DeviceDisconnected => "The device disconnected during the session.",
            Self::RendererFailed => "The host video renderer could not start.",
            Self::ChecksumMismatch => "The downloaded archive failed checksum verification.",
            Self::Archive => "The downloaded archive could not be extracted.",
            Self::Unknown => "Unrecognised scrcpy/adb error.",
        }
    }
}

/// The concrete next step offered to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserAction {
    EnableUsbDebugging,
    AcceptDebuggingPrompt,
    ReplaceCable,
    RestartAdb,
    KeepOneDevice,
    CheckUdevRules,
    InstallTools,
    ChangeVideoEncoder,
    DisableAudio,
    FreePort,
    UpdatePlatformTools,
    DisableSecurityDebugging,
    CheckDeviceConnection,
    Retry,
    OpenLogs,
}

impl UserAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EnableUsbDebugging => "enable_usb_debugging",
            Self::AcceptDebuggingPrompt => "accept_debugging_prompt",
            Self::ReplaceCable => "replace_cable",
            Self::RestartAdb => "restart_adb",
            Self::KeepOneDevice => "keep_one_device",
            Self::CheckUdevRules => "check_udev_rules",
            Self::InstallTools => "install_tools",
            Self::ChangeVideoEncoder => "change_video_encoder",
            Self::DisableAudio => "disable_audio",
            Self::FreePort => "free_port",
            Self::UpdatePlatformTools => "update_platform_tools",
            Self::DisableSecurityDebugging => "disable_security_debugging",
            Self::CheckDeviceConnection => "check_device_connection",
            Self::Retry => "retry",
            Self::OpenLogs => "open_logs",
        }
    }

    /// Stable i18n key for the button/text.
    pub fn i18n_key(self) -> &'static str {
        match self {
            Self::EnableUsbDebugging => "error.action.enable_usb_debugging",
            Self::AcceptDebuggingPrompt => "error.action.accept_debugging_prompt",
            Self::ReplaceCable => "error.action.replace_cable",
            Self::RestartAdb => "error.action.restart_adb",
            Self::KeepOneDevice => "error.action.keep_one_device",
            Self::CheckUdevRules => "error.action.check_udev_rules",
            Self::InstallTools => "error.action.install_tools",
            Self::ChangeVideoEncoder => "error.action.change_video_encoder",
            Self::DisableAudio => "error.action.disable_audio",
            Self::FreePort => "error.action.free_port",
            Self::UpdatePlatformTools => "error.action.update_platform_tools",
            Self::DisableSecurityDebugging => "error.action.disable_security_debugging",
            Self::CheckDeviceConnection => "error.action.check_device_connection",
            Self::Retry => "error.action.retry",
            Self::OpenLogs => "error.action.open_logs",
        }
    }

    /// English fallback hint; UI should prefer the i18n key.
    pub fn hint(self) -> &'static str {
        match self {
            Self::EnableUsbDebugging => {
                "Enable Developer options > USB debugging on the phone, then reconnect."
            }
            Self::AcceptDebuggingPrompt => {
                "Unlock the phone and tap Allow on the USB debugging prompt."
            }
            Self::ReplaceCable => "Try another USB cable or port, and unlock the phone.",
            Self::RestartAdb => "Restart the adb server, then try again.",
            Self::KeepOneDevice => "Connect one device, or choose a specific serial.",
            Self::CheckUdevRules => {
                "Install the Android udev rules and add your user to the plugdev group."
            }
            Self::InstallTools => "Install or repair scrcpy and Android platform-tools.",
            Self::ChangeVideoEncoder => {
                "Choose another video encoder or lower the resolution/bit rate."
            }
            Self::DisableAudio => "Retry with audio disabled or choose another audio codec.",
            Self::FreePort => "Close the process using the adb port, or restart adb.",
            Self::UpdatePlatformTools => {
                "Update Android platform-tools so adb client and server match."
            }
            Self::DisableSecurityDebugging => {
                "Turn off “USB debugging (Security settings)” and keep plain USB debugging."
            }
            Self::CheckDeviceConnection => {
                "Reconnect the phone; wireless debugging may need to be paired again."
            }
            Self::Retry => "Try again.",
            Self::OpenLogs => "Open the console, copy a report, and check the full log.",
        }
    }
}

/// A classified error with the raw excerpt kept for the report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassifiedError {
    pub category: ErrorCategory,
    pub code: ErrorCode,
    pub action: UserAction,
    /// The matched lowercase pattern, empty for the fallback.
    pub matched: String,
    /// Sanitised, bounded excerpt of the input (max 240 chars).
    pub excerpt: String,
}

impl ClassifiedError {
    pub fn is_known(&self) -> bool {
        self.code != ErrorCode::Unknown
    }

    /// Stable i18n key for the error title.
    pub fn message_key(&self) -> String {
        format!("error.{}.title", self.code.as_str())
    }

    /// Full English fallback text combining summary and action hint.
    pub fn english_message(&self) -> String {
        format!("{} {}", self.code.summary(), self.action.hint())
    }
}

struct Rule {
    patterns: &'static [&'static str],
    code: ErrorCode,
    action: UserAction,
}

/// Ordered most-specific-first. `device offline` must beat a generic
/// connection message, and `failed to install scrcpy-server` must beat
/// `scrcpy-server`.
const RULES: &[Rule] = &[
    Rule {
        patterns: &["no permissions"],
        code: ErrorCode::NoPermissions,
        action: UserAction::CheckUdevRules,
    },
    Rule {
        patterns: &[
            "usb debugging (security settings)",
            "security settings is enabled",
        ],
        code: ErrorCode::UsbDebuggingSecurity,
        action: UserAction::DisableSecurityDebugging,
    },
    Rule {
        patterns: &["unauthorized"],
        code: ErrorCode::Unauthorized,
        action: UserAction::AcceptDebuggingPrompt,
    },
    Rule {
        patterns: &["more than one device", "more than one emulator"],
        code: ErrorCode::MultipleDevices,
        action: UserAction::KeepOneDevice,
    },
    Rule {
        patterns: &[
            "no devices",
            "no devices/emulators found",
            "no devices found",
            "no emulators found",
            "no devices or emulators",
            "device not found",
            "device '",
        ],
        code: ErrorCode::NoDevices,
        action: UserAction::ReplaceCable,
    },
    Rule {
        patterns: &[
            "device offline",
            "device is offline",
            "error: offline",
            "offline",
        ],
        code: ErrorCode::Offline,
        action: UserAction::ReplaceCable,
    },
    Rule {
        patterns: &[
            "adb server version",
            "adb server version doesn't match",
            "client and server versions",
        ],
        code: ErrorCode::AdbVersionMismatch,
        action: UserAction::UpdatePlatformTools,
    },
    Rule {
        patterns: &["address already in use"],
        code: ErrorCode::AddressInUse,
        action: UserAction::FreePort,
    },
    Rule {
        patterns: &[
            "could not find scrcpy-server",
            "scrcpy-server not found",
            "unable to find scrcpy-server",
        ],
        code: ErrorCode::ServerMissing,
        action: UserAction::InstallTools,
    },
    Rule {
        patterns: &[
            "failed to install scrcpy-server",
            "failed to push scrcpy-server",
            "could not install scrcpy-server",
        ],
        code: ErrorCode::ServerInstallFailed,
        action: UserAction::RestartAdb,
    },
    Rule {
        patterns: &[
            "failed to initialize video encoder",
            "could not create video encoder",
            "failed to create video encoder",
            "video encoder failed",
        ],
        code: ErrorCode::VideoEncoderFailed,
        action: UserAction::ChangeVideoEncoder,
    },
    Rule {
        patterns: &[
            "could not open video stream",
            "failed to open video stream",
            "video stream failed",
        ],
        code: ErrorCode::VideoStreamFailed,
        action: UserAction::ChangeVideoEncoder,
    },
    Rule {
        patterns: &[
            "audio codec not supported",
            "could not create default audio encoder",
            "failed to initialize audio",
            "audio encoder failed",
        ],
        code: ErrorCode::AudioCodecFailed,
        action: UserAction::DisableAudio,
    },
    Rule {
        patterns: &[
            "device disconnected",
            "connection reset",
            "broken pipe",
            "transport closed",
            "failed to read from device",
        ],
        code: ErrorCode::DeviceDisconnected,
        action: UserAction::CheckDeviceConnection,
    },
    Rule {
        patterns: &[
            "failed to initialize video output",
            "could not initialize video output",
            "could not initialize sdl",
            "renderer failed",
            "failed to create renderer",
        ],
        code: ErrorCode::RendererFailed,
        action: UserAction::Retry,
    },
    Rule {
        patterns: &[
            "adb: not found",
            "adb executable not found",
            "failed to find adb",
            "unable to locate adb",
        ],
        code: ErrorCode::AdbNotFound,
        action: UserAction::InstallTools,
    },
    Rule {
        patterns: &[
            "scrcpy: not found",
            "scrcpy executable not found",
            "failed to find scrcpy",
        ],
        code: ErrorCode::ScrcpyNotFound,
        action: UserAction::InstallTools,
    },
    Rule {
        patterns: &[
            "failed to start adb server",
            "cannot connect to daemon",
            "could not start adb server",
        ],
        code: ErrorCode::AdbServerFailed,
        action: UserAction::RestartAdb,
    },
    Rule {
        patterns: &["checksum mismatch", "sha256 mismatch", "hash mismatch"],
        code: ErrorCode::ChecksumMismatch,
        action: UserAction::Retry,
    },
    Rule {
        patterns: &["zip error", "failed to extract", "archive error"],
        code: ErrorCode::Archive,
        action: UserAction::Retry,
    },
    Rule {
        patterns: &["permission denied", "operation not permitted"],
        code: ErrorCode::PermissionDenied,
        action: UserAction::CheckUdevRules,
    },
    Rule {
        patterns: &[
            "failed to start scrcpy",
            "could not start scrcpy",
            "unable to start scrcpy",
        ],
        code: ErrorCode::LaunchFailed,
        action: UserAction::Retry,
    },
];

/// Classifies raw text from adb/scrcpy stderr/stdout or an installer error.
pub fn classify_error(text: &str) -> ClassifiedError {
    let lower = text.to_ascii_lowercase();
    for rule in RULES {
        if let Some(pattern) = rule
            .patterns
            .iter()
            .find(|pattern| lower.contains(*pattern))
        {
            return ClassifiedError {
                category: rule.code.category(),
                code: rule.code,
                action: rule.action,
                matched: (*pattern).to_string(),
                excerpt: excerpt(text),
            };
        }
    }
    if lower.contains("device") && lower.contains("not found") {
        return ClassifiedError {
            category: ErrorCategory::Connection,
            code: ErrorCode::NoDevices,
            action: UserAction::ReplaceCable,
            matched: "device ... not found".to_string(),
            excerpt: excerpt(text),
        };
    }
    ClassifiedError {
        category: ErrorCategory::Unknown,
        code: ErrorCode::Unknown,
        action: UserAction::OpenLogs,
        matched: String::new(),
        excerpt: excerpt(text),
    }
}

/// Classifies the text and falls back to the exit code when nothing matched.
///
/// A startup exit (1) with unrecognised output is still a launch failure; the
/// code is unknown, but the layer is right.
pub fn classify_launch_failure(text: &str, exit_code: Option<i32>) -> ClassifiedError {
    let mut classified = classify_error(text);
    if classified.is_known() {
        return classified;
    }
    match exit_code {
        Some(1) => {
            classified.category = ErrorCategory::Launch;
            classified.code = ErrorCode::LaunchFailed;
            classified.action = UserAction::Retry;
        }
        Some(2) => {
            classified.category = ErrorCategory::Runtime;
            classified.code = ErrorCode::DeviceDisconnected;
            classified.action = UserAction::CheckDeviceConnection;
        }
        _ => {}
    }
    classified
}

fn excerpt(text: &str) -> String {
    let cleaned = crate::text::to_single_line(&crate::text::strip_bidi_controls(
        &crate::text::strip_ansi(text),
    ));
    if cleaned.is_empty() {
        String::new()
    } else {
        truncate_chars(&cleaned, 240, "…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(text: &str) -> ClassifiedError {
        classify_error(text)
    }

    #[test]
    fn no_devices_fixture() {
        let error = fixture("adb: no devices/emulators found");
        assert_eq!(error.code, ErrorCode::NoDevices);
        assert_eq!(error.category, ErrorCategory::Connection);
        assert_eq!(error.action, UserAction::ReplaceCable);
        assert!(error.is_known());

        let quoted = fixture("error: device 'ZY22MGW35T' not found");
        assert_eq!(quoted.code, ErrorCode::NoDevices);
        assert_eq!(quoted.category, ErrorCategory::Connection);
    }

    #[test]
    fn unauthorized_fixture() {
        let error =
            fixture("error: device unauthorized.\nThis adb server's $ADB_VENDOR_KEYS is not set");
        assert_eq!(error.code, ErrorCode::Unauthorized);
        assert_eq!(error.action, UserAction::AcceptDebuggingPrompt);
        assert!(error.english_message().contains("Allow"));
    }

    #[test]
    fn offline_fixture() {
        let error = fixture("error: device offline");
        assert_eq!(error.code, ErrorCode::Offline);
        assert_eq!(error.category, ErrorCategory::Connection);
        assert_eq!(error.action, UserAction::ReplaceCable);
    }

    #[test]
    fn no_permissions_fixture() {
        let error = fixture(
            "????????????\tno permissions (user in plugdev group; are your udev rules wrong?); see [http://developer.android.com/tools/device.html]",
        );
        assert_eq!(error.code, ErrorCode::NoPermissions);
        assert_eq!(error.category, ErrorCategory::Connection);
        assert_eq!(error.action, UserAction::CheckUdevRules);
    }

    #[test]
    fn multiple_devices_fixture() {
        let error = fixture("adb: more than one device/emulator");
        assert_eq!(error.code, ErrorCode::MultipleDevices);
        assert_eq!(error.action, UserAction::KeepOneDevice);
    }

    #[test]
    fn server_install_and_missing_are_distinct() {
        let install = fixture("ERROR: Failed to install scrcpy-server");
        assert_eq!(install.code, ErrorCode::ServerInstallFailed);
        assert_eq!(install.category, ErrorCategory::Launch);
        assert_eq!(install.action, UserAction::RestartAdb);

        let missing = fixture("ERROR: Could not find scrcpy-server");
        assert_eq!(missing.code, ErrorCode::ServerMissing);
        assert_eq!(missing.category, ErrorCategory::Tool);
        assert_eq!(missing.action, UserAction::InstallTools);
    }

    #[test]
    fn video_stream_and_encoder_fixtures() {
        let stream = fixture("ERROR: Could not open video stream");
        assert_eq!(stream.code, ErrorCode::VideoStreamFailed);
        assert_eq!(stream.category, ErrorCategory::Launch);
        assert_eq!(stream.action, UserAction::ChangeVideoEncoder);

        let encoder = fixture("ERROR: Failed to initialize video encoder");
        assert_eq!(encoder.code, ErrorCode::VideoEncoderFailed);
        assert_eq!(encoder.action, UserAction::ChangeVideoEncoder);
    }

    #[test]
    fn audio_codec_fixture() {
        let error = fixture("ERROR: Could not create default audio encoder for opus");
        assert_eq!(error.code, ErrorCode::AudioCodecFailed);
        assert_eq!(error.category, ErrorCategory::Launch);
        assert_eq!(error.action, UserAction::DisableAudio);
    }

    #[test]
    fn address_in_use_fixture() {
        let error = fixture("adb server failed: Address already in use");
        assert_eq!(error.code, ErrorCode::AddressInUse);
        assert_eq!(error.action, UserAction::FreePort);
    }

    #[test]
    fn adb_version_mismatch_fixture() {
        let error = fixture(
            "adb server version (41) doesn't match this client (36); killing...\n* daemon started successfully",
        );
        assert_eq!(error.code, ErrorCode::AdbVersionMismatch);
        assert_eq!(error.category, ErrorCategory::Tool);
        assert_eq!(error.action, UserAction::UpdatePlatformTools);
    }

    #[test]
    fn usb_debugging_security_fixture() {
        let error = fixture(
            "java.lang.SecurityException: Injecting input events requires the caller to have the INJECT_EVENTS permission; USB debugging (Security settings) is enabled",
        );
        assert_eq!(error.code, ErrorCode::UsbDebuggingSecurity);
        assert_eq!(error.category, ErrorCategory::Connection);
        assert_eq!(error.action, UserAction::DisableSecurityDebugging);
    }

    #[test]
    fn disconnected_runtime_fixture() {
        let error = fixture("ERROR: Device disconnected");
        assert_eq!(error.code, ErrorCode::DeviceDisconnected);
        assert_eq!(error.category, ErrorCategory::Runtime);
        assert_eq!(error.action, UserAction::CheckDeviceConnection);
    }

    #[test]
    fn tool_and_installer_fixtures() {
        assert_eq!(
            fixture("failed to find adb in PATH").code,
            ErrorCode::AdbNotFound
        );
        assert_eq!(
            fixture("checksum mismatch: expected a, got b").code,
            ErrorCode::ChecksumMismatch
        );
        assert_eq!(
            fixture("zip error: unexpected end of file").code,
            ErrorCode::Archive
        );
        assert_eq!(
            fixture("could not initialize video output").code,
            ErrorCode::RendererFailed
        );
    }

    #[test]
    fn unknown_text_falls_back_to_open_logs() {
        let error = fixture("something new happened");
        assert_eq!(error.code, ErrorCode::Unknown);
        assert_eq!(error.category, ErrorCategory::Unknown);
        assert_eq!(error.action, UserAction::OpenLogs);
        assert!(!error.is_known());
        assert!(error.matched.is_empty());
        assert_eq!(error.excerpt, "something new happened");
    }

    #[test]
    fn empty_text_is_unknown_and_empty_excerpt() {
        let error = fixture("");
        assert_eq!(error.code, ErrorCode::Unknown);
        assert!(error.excerpt.is_empty());
    }

    #[test]
    fn launch_failure_uses_exit_code_when_text_is_unknown() {
        let error = classify_launch_failure("mystery", Some(1));
        assert_eq!(error.code, ErrorCode::LaunchFailed);
        assert_eq!(error.category, ErrorCategory::Launch);
        assert_eq!(error.action, UserAction::Retry);

        let disconnected = classify_launch_failure("mystery", Some(2));
        assert_eq!(disconnected.code, ErrorCode::DeviceDisconnected);
        assert_eq!(disconnected.category, ErrorCategory::Runtime);
    }

    #[test]
    fn known_text_is_not_overridden_by_exit_code() {
        let error = classify_launch_failure("device unauthorized", Some(1));
        assert_eq!(error.code, ErrorCode::Unauthorized);
    }

    #[test]
    fn excerpt_is_bounded_and_single_line() {
        let raw = format!("weird\n{}", "x".repeat(1000));
        let error = fixture(&raw);
        assert!(error.excerpt.chars().count() <= 240);
        assert!(!error.excerpt.contains('\n'));
    }

    #[test]
    fn every_code_has_a_category_and_key() {
        for code in [
            ErrorCode::NoDevices,
            ErrorCode::Unauthorized,
            ErrorCode::Offline,
            ErrorCode::NoPermissions,
            ErrorCode::PermissionDenied,
            ErrorCode::MultipleDevices,
            ErrorCode::UsbDebuggingSecurity,
            ErrorCode::AddressInUse,
            ErrorCode::AdbNotFound,
            ErrorCode::ScrcpyNotFound,
            ErrorCode::AdbVersionMismatch,
            ErrorCode::AdbServerFailed,
            ErrorCode::ServerMissing,
            ErrorCode::ServerInstallFailed,
            ErrorCode::VideoEncoderFailed,
            ErrorCode::VideoStreamFailed,
            ErrorCode::AudioCodecFailed,
            ErrorCode::LaunchFailed,
            ErrorCode::DeviceDisconnected,
            ErrorCode::RendererFailed,
            ErrorCode::ChecksumMismatch,
            ErrorCode::Archive,
            ErrorCode::Unknown,
        ] {
            assert!(!code.as_str().is_empty());
            assert!(!code.summary().is_empty());
            assert!(!code.category().i18n_key().is_empty());
        }
    }
}
