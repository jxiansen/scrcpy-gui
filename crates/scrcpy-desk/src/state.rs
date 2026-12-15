//! The domain state and its pure reducer (scheme §4.1).
//!
//! Everything here is UI-framework free on purpose: `DeskState` can be built,
//! mutated by [`apply`] and asserted in unit tests without a window, a backend
//! or a clock the test cannot control. The one clock touch is explicit —
//! callers pass `now` in, the state only stores start instants and derives
//! elapsed time from them.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cpui::Appearance;
use scrcpy_desk_core::adb::{PairStatus, validate_endpoint};
use serde::{Deserialize, Serialize};

use crate::backend::Command;
use crate::i18n::{self, Locale, Msg};
use crate::theme::ThemeChoice;

/// Stable per-device identity: the adb serial.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceKey(pub String);

/// How the device is attached.
///
/// The demo data only has USB devices; the other variants are produced by the
/// real adb snapshot (`mdns`/emulator rules in the domain core).
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection {
    Usb,
    Wifi,
    Emulator,
}

impl Connection {
    pub fn label(self) -> &'static str {
        match self {
            Connection::Usb => "USB",
            Connection::Wifi => "Wi-Fi",
            Connection::Emulator => "Emulator",
        }
    }
}

/// Authorization / presence as reported by adb, independent of any session.
///
/// Only `Ready` appears in the demo fixtures; the real device snapshot maps
/// `adb devices -l` states onto all three.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Ready,
    Unauthorized,
    Offline,
}

/// What the device list row shows, derived from [`Health`] and the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceStatus {
    Running,
    Starting,
    Stopping,
    Ready,
    Unauthorized,
    Offline,
    Failed,
}

/// Per-device session phase. A device without a session is idle/ready.
#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Starting {
        since: Instant,
    },
    Running {
        started_at: Instant,
        recording: bool,
    },
    Stopping {
        since: Instant,
    },
    Failed {
        message: String,
    },
}

/// The generation-guarded session of one device.
///
/// Every request increments the device's `generation`; an event whose
/// generation no longer matches is stale and dropped by [`apply`] (scheme
/// §4.3, problem 2).
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub phase: Phase,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub key: DeviceKey,
    pub name: String,
    pub manufacturer: String,
    pub android: String,
    pub connection: Connection,
    pub serial: String,
    pub health: Health,
    /// The last generation handed out for this device.
    pub generation: u64,
    pub session: Option<Session>,
    /// The draft the live session was started with, frozen at StartRequested
    /// so the session card summarizes what is actually running, not later
    /// draft edits. `None` when no session has been started.
    pub session_draft: Option<Draft>,
    /// When a recording toggle was requested. A toggle restarts the session,
    /// so the button stays busy until the supervisor confirms the relaunch
    /// (or the session ends).
    pub recording_pending_since: Option<Instant>,
    /// When a screenshot was requested; cleared by its saved/failed event.
    pub screenshot_pending_since: Option<Instant>,
}

impl Device {
    pub fn new(
        key: impl Into<String>,
        name: impl Into<String>,
        manufacturer: impl Into<String>,
        android: impl Into<String>,
        connection: Connection,
    ) -> Device {
        let key = key.into();
        Device {
            serial: key.clone(),
            key: DeviceKey(key),
            name: name.into(),
            manufacturer: manufacturer.into(),
            android: android.into(),
            connection,
            health: Health::Ready,
            generation: 0,
            session: None,
            session_draft: None,
            recording_pending_since: None,
            screenshot_pending_since: None,
        }
    }

    /// The row/status badge state.
    pub fn status(&self) -> DeviceStatus {
        match &self.session {
            Some(session) => match session.phase {
                Phase::Starting { .. } => DeviceStatus::Starting,
                Phase::Running { .. } => DeviceStatus::Running,
                Phase::Stopping { .. } => DeviceStatus::Stopping,
                Phase::Failed { .. } => DeviceStatus::Failed,
            },
            None => match self.health {
                Health::Ready => DeviceStatus::Ready,
                Health::Unauthorized => DeviceStatus::Unauthorized,
                Health::Offline => DeviceStatus::Offline,
            },
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(
            self.session,
            Some(Session {
                phase: Phase::Running { .. }
            })
        )
    }

    pub fn is_recording(&self) -> bool {
        matches!(
            self.session,
            Some(Session {
                phase: Phase::Running {
                    recording: true,
                    ..
                }
            })
        )
    }

    /// Whether a start may be sent: nothing is in flight and the device is
    /// present and authorized. A failed session is retryable.
    pub fn can_start(&self) -> bool {
        self.health == Health::Ready
            && matches!(
                self.session,
                None | Some(Session {
                    phase: Phase::Failed { .. }
                })
            )
    }

    /// Whether a session is in flight (starting, running or stopping): the
    /// launch draft no longer describes it.
    pub fn is_live(&self) -> bool {
        matches!(
            self.session,
            Some(Session {
                phase: Phase::Starting { .. } | Phase::Running { .. } | Phase::Stopping { .. }
            })
        )
    }

    /// Whether a stop may be sent: a live session exists and is not already
    /// stopping. A failed session has no process left to stop.
    pub fn can_stop(&self) -> bool {
        matches!(
            self.session,
            Some(Session {
                phase: Phase::Starting { .. } | Phase::Running { .. }
            })
        )
    }

    /// Elapsed run time, derived from the stored start instant and `now`.
    pub fn elapsed(&self, now: Instant) -> Option<Duration> {
        match &self.session {
            Some(Session {
                phase: Phase::Running { started_at, .. },
            }) => Some(now.saturating_duration_since(*started_at)),
            _ => None,
        }
    }

    pub fn failure(&self) -> Option<&str> {
        match &self.session {
            Some(Session {
                phase: Phase::Failed { message },
            }) => Some(message),
            _ => None,
        }
    }
}

/// The route shown in the main content area. All routes are views, no dialogs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Route {
    #[default]
    Device,
    Advanced,
    Settings,
    Themes,
    Diagnostics,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

impl LogLevel {
    pub fn label(self) -> &'static str {
        match self {
            LogLevel::Debug => "DEBUG",
            LogLevel::Info => "INFO",
            LogLevel::Warn => "WARN",
            LogLevel::Error => "ERROR",
        }
    }

    /// INFO and below are informational, WARN and ERROR are above it.
    pub fn rank(self) -> u8 {
        match self {
            LogLevel::Debug => 0,
            LogLevel::Info => 1,
            LogLevel::Warn => 2,
            LogLevel::Error => 3,
        }
    }
}

/// The console level filter (scheme §3.2: `[全部 ▾]`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LogFilter {
    #[default]
    All,
    Debug,
    Info,
    Warn,
    Error,
}

impl LogFilter {
    pub fn accepts(self, level: LogLevel) -> bool {
        match self {
            LogFilter::All | LogFilter::Debug => true,
            LogFilter::Info => level.rank() >= LogLevel::Info.rank(),
            LogFilter::Warn => level.rank() >= LogLevel::Warn.rank(),
            LogFilter::Error => level.rank() >= LogLevel::Error.rank(),
        }
    }
}

/// One console line. `seq` is assigned by [`apply`], `Arc<str>` keeps clones
/// out of the per-frame path.
#[derive(Clone, Debug, PartialEq)]
pub struct LogLine {
    pub seq: u64,
    pub at: String,
    pub level: LogLevel,
    pub source: &'static str,
    pub text: Arc<str>,
}

impl LogLine {
    pub fn new(
        at: impl Into<String>,
        level: LogLevel,
        source: &'static str,
        text: impl Into<Arc<str>>,
    ) -> LogLine {
        LogLine {
            seq: 0,
            at: at.into(),
            level,
            source,
            text: text.into(),
        }
    }
}

/// What the next start launches (scheme §6 Phase 3).
///
/// The core models this differently: [`LaunchMode::Mirror`],
/// [`LaunchMode::Camera`] and [`LaunchMode::VirtualDisplay`] are its
/// `SessionMode` (mirror/camera/desktop), while OTG is the separate
/// `ScrcpyConfig::otg` flag, so the UI keeps its own four-way choice and
/// `config_from_draft` maps it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LaunchMode {
    #[default]
    Mirror,
    Camera,
    VirtualDisplay,
    Otg,
}

impl LaunchMode {
    pub const ALL: [LaunchMode; 4] = [
        LaunchMode::Mirror,
        LaunchMode::Camera,
        LaunchMode::VirtualDisplay,
        LaunchMode::Otg,
    ];

    pub fn label(self, locale: Locale) -> &'static str {
        match self {
            LaunchMode::Mirror => i18n::t(locale, Msg::ModeMirror),
            LaunchMode::Camera => i18n::t(locale, Msg::ModeCamera),
            LaunchMode::VirtualDisplay => i18n::t(locale, Msg::ModeVirtualDisplay),
            LaunchMode::Otg => i18n::t(locale, Msg::ModeOtg),
        }
    }

    /// The start button's label: what this mode actually launches.
    pub fn start_label(self, locale: Locale) -> &'static str {
        match self {
            LaunchMode::Mirror => i18n::t(locale, Msg::Start),
            LaunchMode::Camera => i18n::t(locale, Msg::StartCamera),
            LaunchMode::VirtualDisplay => i18n::t(locale, Msg::StartVirtualDisplay),
            LaunchMode::Otg => i18n::t(locale, Msg::StartOtg),
        }
    }

    /// One line under the mode picker; `None` for OTG, whose alert already
    /// says what the mode does.
    pub fn hint(self, locale: Locale) -> Option<&'static str> {
        match self {
            LaunchMode::Mirror => Some(i18n::t(locale, Msg::ModeMirrorHint)),
            LaunchMode::Camera => Some(i18n::t(locale, Msg::ModeCameraHint)),
            LaunchMode::VirtualDisplay => Some(i18n::t(locale, Msg::ModeVirtualDisplayHint)),
            LaunchMode::Otg => None,
        }
    }
}

/// The camera facing filter; `Default` sends no `--camera-facing` at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CameraFacing {
    /// scrcpy's own default (the back camera on most phones).
    #[default]
    Default,
    Back,
    Front,
    External,
}

impl CameraFacing {
    pub const ALL: [CameraFacing; 4] = [
        CameraFacing::Default,
        CameraFacing::Back,
        CameraFacing::Front,
        CameraFacing::External,
    ];

    pub fn label(self, locale: Locale) -> &'static str {
        match self {
            CameraFacing::Default => i18n::t(locale, Msg::FacingDefault),
            CameraFacing::Back => i18n::t(locale, Msg::FacingBack),
            CameraFacing::Front => i18n::t(locale, Msg::FacingFront),
            CameraFacing::External => i18n::t(locale, Msg::FacingExternal),
        }
    }

    /// The `--camera-facing` value, or `None` to keep scrcpy's default.
    pub fn value(self) -> Option<&'static str> {
        match self {
            CameraFacing::Default => None,
            CameraFacing::Back => Some("back"),
            CameraFacing::Front => Some("front"),
            CameraFacing::External => Some("external"),
        }
    }

    /// Reads a facing token from a `--list-cameras` line.
    pub fn from_listing(facing: &str) -> Option<CameraFacing> {
        match facing.trim().to_ascii_lowercase().as_str() {
            "back" => Some(CameraFacing::Back),
            "front" => Some(CameraFacing::Front),
            "external" => Some(CameraFacing::External),
            _ => None,
        }
    }
}

/// Capture sizes offered before (or without) a device camera listing.
pub const CAMERA_SIZE_PRESETS: [&str; 3] = ["1920x1080", "1280x720", "640x480"];

/// The virtual display resolution the next start asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisplaySize {
    /// Let the core use its own default (1920x1080).
    #[default]
    Auto,
    Landscape1080p,
    Landscape720p,
    Portrait1080p,
    Wide1440p,
}

impl DisplaySize {
    pub const ALL: [DisplaySize; 5] = [
        DisplaySize::Auto,
        DisplaySize::Landscape1080p,
        DisplaySize::Landscape720p,
        DisplaySize::Portrait1080p,
        DisplaySize::Wide1440p,
    ];

    pub fn label(self, locale: Locale) -> &'static str {
        match self {
            DisplaySize::Auto => i18n::t(locale, Msg::SizeAuto),
            DisplaySize::Landscape1080p => "1920x1080",
            DisplaySize::Landscape720p => "1280x720",
            DisplaySize::Portrait1080p => "1080x1920",
            DisplaySize::Wide1440p => "2560x1440",
        }
    }

    /// `--new-display` width and height; `None` keeps the core's default.
    pub fn dimensions(self) -> Option<(u32, u32)> {
        match self {
            DisplaySize::Auto => None,
            DisplaySize::Landscape1080p => Some((1920, 1080)),
            DisplaySize::Landscape720p => Some((1280, 720)),
            DisplaySize::Portrait1080p => Some((1080, 1920)),
            DisplaySize::Wide1440p => Some((2560, 1440)),
        }
    }
}

/// One camera of `scrcpy --list-cameras`, as the picker shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CameraOption {
    pub id: u32,
    /// `back`, `front`, `external`, or whatever the device printed.
    pub facing: String,
    /// A capture size such as `4096x3072`; may be empty.
    pub size: String,
}

/// The camera listing of the selected device (scheme §6 Phase 3).
///
/// One request per device selection: [`CameraCatalog::needs_listing`] is false
/// once [`CameraCatalog::mark_requested`] ran for the selected key, whether or
/// not the result arrived. A device that cannot be listed keeps the static
/// presets in the view.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CameraCatalog {
    /// The device the listing belongs to.
    pub device: Option<DeviceKey>,
    /// A listing was requested for `device`; never repeated automatically.
    pub attempted: bool,
    /// A result arrived (possibly empty).
    pub listed: bool,
    /// Cameras reported by `scrcpy --list-cameras`.
    pub cameras: Vec<CameraOption>,
}

impl CameraCatalog {
    /// Whether `key` still needs its one listing request.
    pub fn needs_listing(&self, key: &DeviceKey) -> bool {
        !(self.attempted && self.device.as_ref() == Some(key))
    }

    /// Marks the request as sent so no frame loop can repeat it.
    pub fn mark_requested(&mut self, key: &DeviceKey) {
        self.device = Some(key.clone());
        self.attempted = true;
        self.listed = false;
        self.cameras.clear();
    }

    /// Applies a listing. The caller drops results for another device.
    pub fn apply_listing(&mut self, key: &DeviceKey, cameras: Vec<CameraOption>) {
        self.device = Some(key.clone());
        self.attempted = true;
        self.listed = true;
        self.cameras = cameras;
    }

    /// The distinct capture sizes the listing reported, in order.
    pub fn sizes(&self) -> Vec<&str> {
        let mut sizes: Vec<&str> = Vec::new();
        for camera in &self.cameras {
            let size = camera.size.trim();
            if !size.is_empty() && !sizes.contains(&size) {
                sizes.push(size);
            }
        }
        sizes
    }
}

/// Draft launch settings. Like the scheme's `draft` fields: what the next
/// start will use, not what the running session uses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    pub preset: Preset,
    pub max_size: MaxSize,
    pub fps: Fps,
    pub bitrate: Bitrate,
    pub codec: Codec,
    pub audio: AudioMode,
    /// The last quality chosen while audio was on, so turning audio back on
    /// restores it instead of silently returning to the default.
    pub audio_quality: AudioMode,
    pub keep_awake: bool,
    pub turn_screen_off: bool,
    pub read_only: bool,
    pub always_on_top: bool,
    pub fullscreen: bool,
    pub record: bool,
    pub record_path: String,
    /// Mirror, camera, virtual display or OTG (scheme §6 Phase 3).
    pub mode: LaunchMode,
    pub camera_facing: CameraFacing,
    /// Empty keeps scrcpy's own size (derived from [`Draft::max_size`]).
    pub camera_size: String,
    /// Empty keeps the default camera; text is parsed in the mapping.
    pub camera_id: String,
    pub camera_high_speed: bool,
    pub camera_torch: bool,
    /// Empty keeps 1x; text is parsed in the mapping (`camera_zoom_value`).
    pub camera_zoom: String,
    pub new_display_size: DisplaySize,
    pub flex_display: bool,
    /// Empty starts the virtual display's own launcher.
    pub start_app: String,
    pub system_decorations: bool,
}

impl Default for Draft {
    fn default() -> Self {
        Draft {
            preset: Preset::Default,
            max_size: MaxSize::Native,
            fps: Fps::Fps60,
            bitrate: Bitrate::Mbps8,
            codec: Codec::H264,
            audio: AudioMode::Opus128,
            audio_quality: AudioMode::Opus128,
            keep_awake: true,
            turn_screen_off: false,
            read_only: false,
            always_on_top: true,
            fullscreen: false,
            record: false,
            record_path: String::from(r"C:\Users\Public\Videos\scrcpy"),
            mode: LaunchMode::Mirror,
            camera_facing: CameraFacing::Default,
            camera_size: String::new(),
            camera_id: String::new(),
            camera_high_speed: false,
            camera_torch: false,
            camera_zoom: String::new(),
            new_display_size: DisplaySize::Auto,
            flex_display: false,
            start_app: String::new(),
            system_decorations: true,
        }
    }
}

impl Draft {
    /// The "配置" summary line of the session card.
    pub fn config_line(&self, locale: Locale) -> String {
        format!(
            "{} · {} · {} · {} · {}",
            self.preset.label(locale),
            self.max_size.label(locale),
            self.bitrate.label(),
            self.fps.label(),
            self.codec.label()
        )
    }

    /// The "音频" summary line.
    pub fn audio_line(&self, locale: Locale) -> String {
        match self.audio {
            AudioMode::Off => i18n::t(locale, Msg::AudioOff).to_owned(),
            mode => format!("{} · {}", i18n::t(locale, Msg::AudioOn), mode.label()),
        }
    }

    /// Whether audio is captured at all.
    pub fn audio_enabled(&self) -> bool {
        self.audio != AudioMode::Off
    }

    /// Turns audio on or off, remembering the quality for when it comes back.
    pub fn set_audio_enabled(&mut self, enabled: bool) {
        if enabled {
            self.audio = match self.audio_quality {
                AudioMode::Off => AudioMode::Opus128,
                quality => quality,
            };
        } else {
            if self.audio != AudioMode::Off {
                self.audio_quality = self.audio;
            }
            self.audio = AudioMode::Off;
        }
    }

    /// Chooses the audio quality and turns audio on with it.
    pub fn set_audio_quality(&mut self, quality: AudioMode) {
        if quality != AudioMode::Off {
            self.audio_quality = quality;
            self.audio = quality;
        }
    }

    /// The "行为" summary line.
    pub fn behavior_line(&self, locale: Locale) -> String {
        let mut parts: Vec<&'static str> = Vec::new();
        if self.keep_awake {
            parts.push(i18n::t(locale, Msg::KeepAwake));
        }
        if self.always_on_top {
            parts.push(i18n::t(locale, Msg::AlwaysOnTop));
        }
        if self.read_only {
            parts.push(i18n::t(locale, Msg::ReadOnly));
        }
        if self.turn_screen_off {
            parts.push(i18n::t(locale, Msg::TurnScreenOff));
        }
        if parts.is_empty() {
            i18n::t(locale, Msg::NoBehaviorOptions).to_owned()
        } else {
            parts.join(" · ")
        }
    }

    /// The explicit camera size, trimmed; empty means "keep scrcpy's own".
    pub fn camera_size_value(&self) -> Option<String> {
        let size = self.camera_size.trim();
        (!size.is_empty()).then(|| size.to_string())
    }

    /// The camera id the core expects; non-numeric text means "default camera".
    /// Whether the text is a valid id is the core's business, not the UI's.
    pub fn camera_id_value(&self) -> Option<u32> {
        self.camera_id.trim().parse().ok()
    }

    /// The app to start on the virtual display; empty starts the launcher.
    pub fn start_app_value(&self) -> Option<String> {
        let app = self.start_app.trim();
        (!app.is_empty()).then(|| app.to_string())
    }

    /// The camera zoom the core expects; empty/unparsable keeps 1x, and
    /// values at or below 1.005 are scrcpy's own "not set" (core args).
    pub fn camera_zoom_value(&self) -> Option<f32> {
        self.camera_zoom
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|zoom| *zoom > 1.005)
    }

    /// Applies a preset's picture bundle. Presets never touch audio: the old
    /// "low latency" bundle differed from Default only by audio bitrate,
    /// which does not change latency, so it is now a high-quality bundle and
    /// audio keeps whatever the user chose. `Custom` changes nothing by
    /// itself; manual picture edits land there (see the device view).
    pub fn apply_preset(&mut self) {
        match self.preset {
            Preset::Default => {
                self.max_size = MaxSize::Native;
                self.fps = Fps::Fps60;
                self.bitrate = Bitrate::Mbps8;
                self.codec = Codec::H264;
            }
            Preset::Smooth => {
                self.max_size = MaxSize::P720;
                self.fps = Fps::Fps60;
                self.bitrate = Bitrate::Mbps4;
                self.codec = Codec::H264;
            }
            Preset::HighQuality => {
                self.max_size = MaxSize::Native;
                self.fps = Fps::Fps60;
                self.bitrate = Bitrate::Mbps16;
                self.codec = Codec::H264;
            }
            Preset::Custom => {}
        }
    }

    /// Whether flexible resizing is in effect. scrcpy refuses
    /// `-x/--flex-display` together with `-n/--no-control`, so read-only wins
    /// and the flex switch is shown unavailable while it is on.
    pub fn flex_display_effective(&self) -> bool {
        self.flex_display && !self.read_only
    }

    /// The recording target as the supervisor resolves it: a folder becomes
    /// `scrcpy_<serial>_<stamp>.mkv`, a path with an extension is kept.
    pub fn record_target_note(&self, locale: Locale, serial: &str) -> String {
        let raw = self.record_path.trim();
        let file = std::path::Path::new(raw);
        match file.extension().is_some() {
            true => i18n::record_file_kept(locale, raw),
            false => i18n::record_file_generated(locale, serial),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preset {
    Default,
    Smooth,
    HighQuality,
    Custom,
}

impl Preset {
    pub const ALL: [Preset; 4] = [
        Preset::Default,
        Preset::Smooth,
        Preset::HighQuality,
        Preset::Custom,
    ];

    pub fn label(self, locale: Locale) -> &'static str {
        match self {
            Preset::Default => i18n::t(locale, Msg::PresetDefault),
            Preset::Smooth => i18n::t(locale, Msg::PresetSmooth),
            Preset::HighQuality => i18n::t(locale, Msg::PresetHighQuality),
            Preset::Custom => i18n::t(locale, Msg::PresetCustom),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaxSize {
    Native,
    P1080,
    P720,
    P480,
}

impl MaxSize {
    pub const ALL: [MaxSize; 4] = [
        MaxSize::Native,
        MaxSize::P1080,
        MaxSize::P720,
        MaxSize::P480,
    ];

    pub fn label(self, locale: Locale) -> &'static str {
        match self {
            MaxSize::Native => i18n::t(locale, Msg::SizeNative),
            MaxSize::P1080 => "1080p",
            MaxSize::P720 => "720p",
            MaxSize::P480 => "480p",
        }
    }

    pub fn value(self) -> Option<u32> {
        match self {
            MaxSize::Native => None,
            MaxSize::P1080 => Some(1080),
            MaxSize::P720 => Some(720),
            MaxSize::P480 => Some(480),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fps {
    Fps60,
    Fps30,
    Fps24,
}

impl Fps {
    pub const ALL: [Fps; 3] = [Fps::Fps60, Fps::Fps30, Fps::Fps24];

    pub fn label(self) -> &'static str {
        match self {
            Fps::Fps60 => "60 fps",
            Fps::Fps30 => "30 fps",
            Fps::Fps24 => "24 fps",
        }
    }

    pub fn value(self) -> u32 {
        match self {
            Fps::Fps60 => 60,
            Fps::Fps30 => 30,
            Fps::Fps24 => 24,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bitrate {
    Mbps4,
    Mbps8,
    Mbps16,
    Mbps24,
}

impl Bitrate {
    pub const ALL: [Bitrate; 4] = [
        Bitrate::Mbps4,
        Bitrate::Mbps8,
        Bitrate::Mbps16,
        Bitrate::Mbps24,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Bitrate::Mbps4 => "4 Mbps",
            Bitrate::Mbps8 => "8 Mbps",
            Bitrate::Mbps16 => "16 Mbps",
            Bitrate::Mbps24 => "24 Mbps",
        }
    }

    pub fn value(self) -> u32 {
        match self {
            Bitrate::Mbps4 => 4_000_000,
            Bitrate::Mbps8 => 8_000_000,
            Bitrate::Mbps16 => 16_000_000,
            Bitrate::Mbps24 => 24_000_000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Codec {
    H264,
    H265,
    Av1,
}

impl Codec {
    pub const ALL: [Codec; 3] = [Codec::H264, Codec::H265, Codec::Av1];

    pub fn label(self) -> &'static str {
        match self {
            Codec::H264 => "H.264",
            Codec::H265 => "H.265",
            Codec::Av1 => "AV1",
        }
    }

    pub fn value(self) -> &'static str {
        match self {
            Codec::H264 => "h264",
            Codec::H265 => "h265",
            Codec::Av1 => "av1",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioMode {
    Opus128,
    Opus64,
    Off,
}

impl AudioMode {
    pub const ALL: [AudioMode; 3] = [AudioMode::Opus128, AudioMode::Opus64, AudioMode::Off];

    pub fn label(self) -> &'static str {
        match self {
            AudioMode::Opus128 => "Opus 128 kbps",
            AudioMode::Opus64 => "Opus 64 kbps",
            AudioMode::Off => "Off",
        }
    }
}

/// A saved wireless endpoint (scheme §3.4: label, address, auto-reconnect).
///
/// The address is re-validated on the way in, so a hand-edited `config.toml`
/// or an mDNS row can never put an option-looking string on screen or into
/// `adb connect` argv.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WirelessEndpoint {
    /// `host:port` (bracketed IPv6 allowed).
    pub endpoint: String,
    /// Human label; the address itself when no better name is known.
    pub label: String,
    pub auto_reconnect: bool,
}

impl WirelessEndpoint {
    /// A validated endpoint, or `None` when the address is not `host:port`.
    pub fn new(endpoint: &str, label: &str, auto_reconnect: bool) -> Option<WirelessEndpoint> {
        let endpoint = validate_endpoint(endpoint).ok()?.to_string();
        let label = label.trim();
        Some(WirelessEndpoint {
            label: match label.is_empty() {
                true => endpoint.clone(),
                false => label.to_string(),
            },
            endpoint,
            auto_reconnect,
        })
    }

    /// The address to show. Re-validated on every frame so even a state built
    /// by a test or a future migration cannot print a non-endpoint.
    pub fn shown_endpoint(&self) -> &str {
        validate_endpoint(&self.endpoint).unwrap_or("<invalid endpoint>")
    }
}

/// What the sidebar says about one saved wireless endpoint (scheme §3.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WirelessLink {
    /// Saved, never probed since launch.
    #[default]
    Unknown,
    Connected,
    Connecting,
    Disconnected,
    /// The supervisor's reconnect loop, attempt `attempt` of five.
    Reconnecting {
        attempt: u8,
    },
}

/// Attempts per outage before the supervisor's reconnect loop stops
/// (scheme §3.4). Shared so the sidebar's "n/5" cannot drift from the policy.
pub const RECONNECT_MAX_ATTEMPTS: u8 = 5;

impl WirelessLink {
    /// The sidebar/dialog label.
    pub fn label(self, locale: Locale) -> String {
        match self {
            WirelessLink::Connected => i18n::t(locale, Msg::WirelessConnected).to_owned(),
            WirelessLink::Connecting => i18n::t(locale, Msg::WirelessConnecting).to_owned(),
            WirelessLink::Reconnecting { attempt } => {
                i18n::wireless_reconnecting(locale, attempt, RECONNECT_MAX_ATTEMPTS)
            }
            WirelessLink::Unknown | WirelessLink::Disconnected => {
                i18n::t(locale, Msg::WirelessDisconnected).to_owned()
            }
        }
    }
}

/// The six-digit pairing code, kept in memory only (scheme §3.4).
///
/// The code never reaches argv, a log line, the diagnostics report or
/// `config.toml`: [`Debug`] prints `<redacted>` and there is deliberately no
/// `Display`, so a `{:?}` of the state or of a command cannot leak it. The
/// dialog's submit is the only way it enters [`crate::backend::Command::Pair`],
/// and the supervisor writes it to `adb`'s stdin alone.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct PairCode(String);

impl PairCode {
    /// Tests build a code directly; the dialog fills [`PairCode::input_mut`].
    #[cfg(test)]
    pub fn new(code: impl Into<String>) -> PairCode {
        PairCode(code.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The dialog's text buffer. Callers validate it before using it.
    pub fn input_mut(&mut self) -> &mut String {
        &mut self.0
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Trims surrounding whitespace; adb receives only the six digits.
    pub fn normalize(&mut self) {
        let trimmed = self.0.trim();
        if trimmed.len() != self.0.len() {
            self.0 = trimmed.to_string();
        }
    }
}

/// Never print the pairing code, not even from a panic message.
impl fmt::Debug for PairCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PairCode(<redacted>)")
    }
}

/// The last pairing result, shown in the dialog until the next attempt.
#[derive(Clone, Debug, PartialEq)]
pub struct PairNote {
    pub endpoint: String,
    pub status: PairStatus,
    pub message: String,
}

/// The pairing dialog's form and result (scheme §3.4).
///
/// The code lives here while the user types it; [`PairingDraft::submit`] is the
/// only exit, and every completion clears it.
#[derive(Clone, Debug, Default)]
pub struct PairingDraft {
    /// The pairing address, prefilled from the first mDNS pairing service.
    pub endpoint: String,
    /// The debug address for a manual `adb connect` (already-paired phone);
    /// kept apart from the pairing address so the two ports are never mixed.
    pub connect_endpoint: String,
    pub code: PairCode,
    /// A pair command is in flight: the dialog's buttons are disabled.
    pub busy: bool,
    /// The endpoint of the attempt in flight; a `PairFinished` for any other
    /// address is stale and dropped.
    pub pending: Option<String>,
    pub result: Option<PairNote>,
    /// The connect endpoint the supervisor resolved after pairing.
    pub target: Option<String>,
    /// The supervisor finished looking for the connect endpoint.
    pub target_checked: bool,
}

impl PairingDraft {
    /// Prepares the form when the dialog opens: clears an unused code, and
    /// fills the address from the first mDNS candidate when it is empty or
    /// invalid.
    ///
    /// The last result is kept: the supervisor may still be resolving the
    /// debug endpoint, and `WirelessTarget` needs that result to save it.
    pub fn prepare(&mut self, pairing_candidates: &[String], connect_candidates: &[String]) {
        if !self.busy {
            self.code.clear();
        }
        if validate_endpoint(&self.endpoint).is_err() {
            self.endpoint = pairing_candidates
                .iter()
                .find(|candidate| validate_endpoint(candidate).is_ok())
                .cloned()
                .unwrap_or_default();
        }
        if validate_endpoint(&self.connect_endpoint).is_err() {
            self.connect_endpoint = connect_candidates
                .iter()
                .find(|candidate| validate_endpoint(candidate).is_ok())
                .cloned()
                .unwrap_or_default();
        }
    }

    /// Whether the form can be submitted: a valid endpoint and six digits.
    pub fn is_valid(&self) -> bool {
        validate_endpoint(&self.endpoint).is_ok()
            && scrcpy_desk_core::adb::PairRequest::new(&self.endpoint, self.code.as_str()).is_ok()
    }

    /// Validates, marks the attempt in flight and returns the command. The
    /// code is moved into the command by clone and cleared when it finishes.
    pub fn submit(&mut self) -> Option<Command> {
        if self.busy || !self.is_valid() {
            return None;
        }
        let request =
            scrcpy_desk_core::adb::PairRequest::new(&self.endpoint, self.code.as_str()).ok()?;
        self.endpoint = request.endpoint().to_string();
        self.code.normalize();
        self.busy = true;
        self.pending = Some(self.endpoint.clone());
        self.result = None;
        self.target = None;
        self.target_checked = false;
        Some(Command::Pair {
            endpoint: self.endpoint.clone(),
            code: self.code.clone(),
        })
    }
}

/// The host part of a validated `host:port` endpoint, without IPv6 brackets.
///
/// mDNS pairs a pairing service with the connect service of the same phone by
/// this host (scheme §3.4).
pub fn endpoint_host(endpoint: &str) -> &str {
    let endpoint = endpoint.trim();
    if let Some(rest) = endpoint.strip_prefix('[') {
        return rest.split_once(']').map_or(rest, |(host, _)| host);
    }
    endpoint.rsplit_once(':').map_or(endpoint, |(host, _)| host)
}

/// Tool versions shown in the chrome and Diagnostics.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolStatus {
    pub scrcpy: String,
    pub adb: String,
    pub ready: bool,
    pub adb_running: bool,
}

impl ToolStatus {
    /// Whether adb was found at all. A screenshot only needs adb, so "tools
    /// ready" (scrcpy *and* adb) is too strict a gate for it.
    pub fn adb_found(&self) -> bool {
        self.adb != crate::tools::NOT_FOUND
    }
}

/// What closing the last window does (scheme §4.4/§4.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CloseBehavior {
    /// Close the app; sessions are stopped by the shutdown guard.
    #[default]
    Quit,
    /// Keep running in the tray with no window; `Show` reopens it.
    Tray,
}

/// An action chosen from the system tray menu (scheme §4.4).
///
/// The tray thread posts [`AppEvent::Tray`] and wakes CPUI; `DeskApp::update`
/// turns it into a window/backend action. The pure reducer never sees one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Refresh,
    StopAll,
    Quit,
}

/// App-level settings that are not per-session.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub appearance: Appearance,
    /// 选中的主题，按外观分开保存；`None` 用该外观的默认主题。
    pub theme: ThemeChoice,
    pub locale: Locale,
    pub scrcpy_path: String,
    pub adb_path: String,
    pub record_dir: String,
    pub close_behavior: CloseBehavior,
    pub hotkey_enabled: bool,
    /// Use the system title bar instead of the app's own; takes effect on the
    /// next launch because CPUI creates decorations with the window.
    pub native_title_bar: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            appearance: Appearance::System,
            theme: ThemeChoice::default(),
            // The scheme is written with Chinese copy; English is one select away.
            locale: Locale::ZhCn,
            scrcpy_path: String::from(r"C:\tools\scrcpy\scrcpy.exe"),
            adb_path: String::from(r"C:\tools\scrcpy\adb.exe"),
            record_dir: String::from(r"C:\Users\Public\Videos\scrcpy"),
            close_behavior: CloseBehavior::Quit,
            hotkey_enabled: true,
            native_title_bar: false,
        }
    }
}

/// Everything the app owns as domain state (scheme §4.1).
#[derive(Clone, Debug)]
pub struct DeskState {
    pub devices: Vec<Device>,
    pub selected: Option<DeviceKey>,
    pub wireless: Vec<WirelessEndpoint>,
    /// Runtime link state per saved endpoint, keyed by address. Never persisted.
    pub wireless_links: HashMap<String, WirelessLink>,
    /// `_adb-tls-pairing` endpoints from the last mDNS poll (dialog prefill).
    pub pairing_candidates: Vec<String>,
    /// `_adb-tls-connect` endpoints from the last mDNS poll (reconnect hints).
    pub connect_candidates: Vec<String>,
    pub pairing: PairingDraft,
    pub logs: Vec<LogLine>,
    pub route: Route,
    pub console_open: bool,
    /// The console pane's height in logical pixels while it is open; the
    /// split clamps it to what the window leaves (scheme §3.2).
    pub console_height: f32,
    pub console_filter: LogFilter,
    pub console_follow: bool,
    pub console_query: String,
    pub draft: Draft,
    pub settings: Settings,
    pub tools: ToolStatus,
    /// One-shot feedback waiting for the next frame: the view drains it
    /// into toasts, so nothing here needs a clock (scheme §3.4).
    pub notices: Vec<Notice>,
    /// The file of the last saved screenshot, so its toast can still reveal
    /// the folder after the notice has been drained.
    pub last_screenshot: Option<String>,
    /// A wireless endpoint whose "forget" is waiting for confirmation.
    pub forget_confirm: Option<String>,
    /// The camera listing behind the camera-mode picker (scheme §6 Phase 3).
    pub cameras: CameraCatalog,
    /// Last manual update-check result (Diagnostics); `None` = never checked.
    pub update_status: Option<UpdateStatus>,
    /// An update check is in flight: the button stays disabled until the
    /// result lands, so clicks cannot pile up concurrent fetches.
    pub update_checking: bool,
    /// When the last manual refresh was requested; cleared by the next
    /// device snapshot (or by [`DeskState::refresh_in_flight`] going stale).
    pub refreshing_since: Option<Instant>,
    /// A first click on "Restart ADB" while sessions run arms this; the
    /// second click is the confirmation (the shared adb server stops for
    /// every client, running sessions included).
    pub restart_adb_confirm: bool,
    /// Same two-step pattern for clearing the console logs.
    pub clear_logs_confirm: bool,
    /// The window-close confirmation is showing: with sessions running, a
    /// close asks first instead of killing them on a double click.
    pub quit_confirm_open: bool,
    /// The user chose "Stop and quit" in that dialog; the next close request
    /// really quits.
    pub quit_confirmed: bool,
    /// Whether the pairing dialog was shown on the last frame; a pairing
    /// result that lands while it is closed becomes a toast instead of
    /// vanishing behind an Escape.
    pub pairing_dialog_open: bool,
    /// The launch-settings groups collapsed by default (progressive
    /// disclosure); session-only view state, never persisted.
    pub behavior_open: bool,
    pub recording_open: bool,
    /// The camera mode's expert options (ID, high-speed, torch, zoom) are
    /// folded away until asked for; session-only view state, never persisted.
    pub camera_advanced_open: bool,
    /// A first click on "Reset to defaults" arms this; the second click is
    /// the confirmation, because the tuned draft cannot be undone.
    pub reset_confirm: bool,
    /// The manual tool path and folder fields inside Settings, folded away
    /// while the automatically discovered tools are healthy.
    pub tools_manual_open: bool,
    /// The command palette overlay: open flag, query and highlighted row.
    pub palette_open: bool,
    pub palette_query: String,
    pub palette_index: usize,
    /// One-line tool-download progress for the status bar, while the
    /// pinned scrcpy download runs; cleared once the tools report ready.
    pub tools_download: Option<String>,
    /// The endpoint "forget" removed last, so its toast can offer Undo.
    pub last_forgotten: Option<WirelessEndpoint>,
    next_log_seq: u64,
}

impl DeskState {
    /// Demo fixtures: two devices, one already running for 14:32, a few log
    /// lines. Replaced by the real backend's first device list.
    pub fn demo(now: Instant) -> DeskState {
        let mut running = Device::new(
            "PIXEL8PRO",
            "Pixel 8 Pro",
            "Google",
            "Android 15",
            Connection::Usb,
        );
        running.generation = 1;
        running.session = Some(Session {
            phase: Phase::Running {
                started_at: now
                    .checked_sub(Duration::from_secs(14 * 60 + 32))
                    .unwrap_or(now),
                recording: false,
            },
        });
        let ready = Device::new(
            "PX7DEMO01",
            "Pixel 7",
            "Google",
            "Android 14",
            Connection::Usb,
        );

        let logs = vec![
            LogLine::new(
                "14:32:01",
                LogLevel::Info,
                "scrcpy",
                "Device: Pixel 8 Pro (Android 15)",
            ),
            LogLine::new("14:32:01", LogLevel::Info, "scrcpy", "Renderer: direct3d11"),
            LogLine::new(
                "14:32:01",
                LogLevel::Info,
                "scrcpy",
                "Texture: 1008x2244, 60 fps",
            ),
            LogLine::new("14:32:02", LogLevel::Debug, "adb", "adb devices -l settled"),
            LogLine::new(
                "14:32:02",
                LogLevel::Info,
                "desk",
                "Session PIXEL8PRO running (generation 1)",
            ),
            LogLine::new(
                "14:32:03",
                LogLevel::Warn,
                "adb",
                "Pixel 7 listed without a session",
            ),
        ];

        let mut state = DeskState {
            devices: vec![running, ready],
            selected: Some(DeviceKey("PIXEL8PRO".into())),
            wireless: vec![
                WirelessEndpoint::new("192.168.1.42:39555", "Pixel 8", true)
                    .expect("the demo endpoint is valid"),
            ],
            wireless_links: HashMap::new(),
            pairing_candidates: Vec::new(),
            connect_candidates: Vec::new(),
            pairing: PairingDraft::default(),
            logs,
            route: Route::Device,
            console_open: false,
            console_height: CONSOLE_HEIGHT,
            console_filter: LogFilter::All,
            console_follow: true,
            console_query: String::new(),
            draft: Draft::default(),
            settings: Settings::default(),
            tools: ToolStatus {
                scrcpy: String::from("5.0.1"),
                adb: String::from("37.0.1"),
                ready: true,
                adb_running: true,
            },
            notices: Vec::new(),
            last_screenshot: None,
            forget_confirm: None,
            cameras: CameraCatalog::default(),
            update_status: None,
            update_checking: false,
            refreshing_since: None,
            restart_adb_confirm: false,
            clear_logs_confirm: false,
            quit_confirm_open: false,
            quit_confirmed: false,
            pairing_dialog_open: false,
            behavior_open: false,
            recording_open: false,
            camera_advanced_open: false,
            reset_confirm: false,
            tools_manual_open: false,
            palette_open: false,
            palette_query: String::new(),
            palette_index: 0,
            tools_download: None,
            last_forgotten: None,
            next_log_seq: 0,
        };
        for line in &mut state.logs {
            state.next_log_seq += 1;
            line.seq = state.next_log_seq;
        }
        state
    }

    /// The real backend's starting point: no fixtures, no fake tools.
    ///
    /// `demo` stays the fake backend's fixture; the supervisor fills this
    /// state from the first adb poll instead of lying about a running device.
    pub fn blank() -> DeskState {
        DeskState {
            devices: Vec::new(),
            selected: None,
            wireless: Vec::new(),
            wireless_links: HashMap::new(),
            pairing_candidates: Vec::new(),
            connect_candidates: Vec::new(),
            pairing: PairingDraft::default(),
            logs: Vec::new(),
            route: Route::Device,
            console_open: false,
            console_height: CONSOLE_HEIGHT,
            console_filter: LogFilter::All,
            console_follow: true,
            console_query: String::new(),
            draft: Draft::default(),
            settings: Settings::default(),
            tools: ToolStatus {
                scrcpy: String::from("not found"),
                adb: String::from("not found"),
                ready: false,
                adb_running: false,
            },
            notices: Vec::new(),
            last_screenshot: None,
            forget_confirm: None,
            cameras: CameraCatalog::default(),
            update_status: None,
            update_checking: false,
            refreshing_since: None,
            restart_adb_confirm: false,
            clear_logs_confirm: false,
            quit_confirm_open: false,
            quit_confirmed: false,
            pairing_dialog_open: false,
            behavior_open: false,
            recording_open: false,
            camera_advanced_open: false,
            reset_confirm: false,
            tools_manual_open: false,
            palette_open: false,
            palette_query: String::new(),
            palette_index: 0,
            tools_download: None,
            last_forgotten: None,
            next_log_seq: 0,
        }
    }

    pub fn device(&self, key: &DeviceKey) -> Option<&Device> {
        self.devices.iter().find(|device| &device.key == key)
    }

    pub fn device_mut(&mut self, key: &DeviceKey) -> Option<&mut Device> {
        self.devices.iter_mut().find(|device| &device.key == key)
    }

    pub fn running_count(&self) -> usize {
        self.devices
            .iter()
            .filter(|device| device.is_running())
            .count()
    }

    /// Indices into `logs` of the lines the console shows.
    /// Empties the console. Sequence numbers keep rising, so lines logged
    /// afterwards still order after the ones that were cleared.
    pub fn clear_logs(&mut self) {
        self.logs.clear();
        self.clear_logs_confirm = false;
    }

    pub fn visible_logs(&self) -> Vec<usize> {
        let needle = self.console_query.trim().to_lowercase();
        self.logs
            .iter()
            .enumerate()
            .filter(|(_, line)| self.console_filter.accepts(line.level))
            .filter(|(_, line)| {
                needle.is_empty()
                    || line.text.to_lowercase().contains(&needle)
                    || line.source.to_lowercase().contains(&needle)
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// The whole console text, for `Copy`.
    pub fn console_text(&self) -> String {
        self.visible_logs()
            .into_iter()
            .map(|index| {
                let line = &self.logs[index];
                format!(
                    "{} {:<5} {:<7} {}",
                    line.at,
                    line.level.label(),
                    line.source,
                    line.text
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The diagnostics report text, for `Copy report`.
    pub fn report(&self, now: Instant, backend: &str) -> String {
        let mut out = format!(
            "Scrcpy Desk {} ({backend})\nscrcpy {} · adb {}\n",
            env!("CARGO_PKG_VERSION"),
            self.tools.scrcpy,
            self.tools.adb
        );
        out.push_str(&format!("devices: {}\n", self.devices.len()));
        for device in &self.devices {
            out.push_str(&format!(
                "- {} | {} | {} | {} | ",
                device.name,
                device.serial,
                device.connection.label(),
                device.android
            ));
            match device.session.as_ref().map(|session| &session.phase) {
                Some(Phase::Running { recording, .. }) => {
                    out.push_str(&format!(
                        "running {} recording={recording}",
                        format_hms(device.elapsed(now).unwrap_or_default())
                    ));
                }
                Some(Phase::Starting { .. }) => out.push_str("starting"),
                Some(Phase::Stopping { .. }) => out.push_str("stopping"),
                Some(Phase::Failed { message }) => out.push_str(&format!("failed: {message}")),
                None => out.push_str("idle"),
            }
            out.push('\n');
        }
        out
    }

    // ---- Commands issued by the UI -------------------------------------

    /// Request a start and optimistically move to `Starting`. Returns the
    /// command to hand to the backend, or `None` when the button is stale.
    pub fn request_start(&mut self, key: &DeviceKey, now: Instant) -> Option<Command> {
        let device = self.device(key)?;
        if !device.can_start() {
            return None;
        }
        let generation = device.generation + 1;
        apply(
            self,
            AppEvent::StartRequested {
                key: key.clone(),
                generation,
                at: now,
            },
        );
        Some(Command::Start {
            key: key.clone(),
            generation,
            draft: self.draft.clone(),
        })
    }

    /// Request a stop; the session moves to `Stopping` immediately.
    pub fn request_stop(&mut self, key: &DeviceKey, now: Instant) -> Option<Command> {
        let device = self.device(key)?;
        if !device.can_stop() {
            return None;
        }
        let generation = device.generation + 1;
        apply(
            self,
            AppEvent::StopRequested {
                key: key.clone(),
                generation,
                at: now,
            },
        );
        Some(Command::Stop {
            key: key.clone(),
            generation,
        })
    }

    /// Ask the backend to switch recording, for a running session only.
    /// Optimistic like start/stop: the button flips on this frame instead
    /// of waiting out the recording restart's observation window, and the
    /// supervisor's `Recording` event later repeats the same value, which
    /// the reducer accepts idempotently (a stop in between bumps the
    /// generation and makes the late event stale).
    ///
    /// The toggle restarts the session, so the device stays marked busy until
    /// that confirmation lands: the button says so instead of pretending the
    /// mirror window never blinked.
    pub fn request_recording(&mut self, key: &DeviceKey, now: Instant) -> Option<Command> {
        let (generation, on) = {
            let device = self.device(key)?;
            if !device.is_running() {
                return None;
            }
            (device.generation, !device.is_recording())
        };
        if self.recording_pending(key, now) {
            return None;
        }
        apply(
            self,
            AppEvent::Recording {
                key: key.clone(),
                generation,
                on,
            },
        );
        // Set after the optimistic event, so that one does not read as the
        // supervisor's confirmation and clear the mark again.
        self.device_mut(key)?.recording_pending_since = Some(now);
        Some(Command::SetRecording {
            key: key.clone(),
            generation,
            on,
            path: self.draft.record_path.clone(),
        })
    }

    /// Whether a recording toggle is still restarting the session. A
    /// confirmation that never arrives (a request the supervisor dropped as
    /// stale) must not wedge the button, so the wait goes stale on its own.
    pub fn recording_pending(&mut self, key: &DeviceKey, now: Instant) -> bool {
        let Some(device) = self.device_mut(key) else {
            return false;
        };
        match device.recording_pending_since {
            Some(since) if now.saturating_duration_since(since) <= PENDING_STALE => true,
            Some(_) => {
                device.recording_pending_since = None;
                false
            }
            None => false,
        }
    }

    /// Ask for one screenshot of a ready device, at most one in flight: a
    /// second click while the first capture runs is a no-op instead of a
    /// second file.
    pub fn request_screenshot(&mut self, key: &DeviceKey, now: Instant) -> Option<Command> {
        if self.device(key)?.health != Health::Ready || self.screenshot_pending(key, now) {
            return None;
        }
        self.device_mut(key)?.screenshot_pending_since = Some(now);
        Some(Command::Screenshot { key: key.clone() })
    }

    /// Whether a screenshot of `key` is still being captured.
    pub fn screenshot_pending(&mut self, key: &DeviceKey, now: Instant) -> bool {
        let Some(device) = self.device_mut(key) else {
            return false;
        };
        match device.screenshot_pending_since {
            Some(since) if now.saturating_duration_since(since) <= PENDING_STALE => true,
            Some(_) => {
                device.screenshot_pending_since = None;
                false
            }
            None => false,
        }
    }

    /// Clears a failed session so the row reads as ready again. A failed
    /// session has no process left to stop, and nothing else retires it.
    pub fn dismiss_failure(&mut self, key: &DeviceKey) -> bool {
        let Some(device) = self.device_mut(key) else {
            return false;
        };
        if device.failure().is_none() {
            return false;
        }
        device.session = None;
        device.recording_pending_since = None;
        device.screenshot_pending_since = None;
        true
    }

    /// Puts the launch settings back to their defaults. The recording folder
    /// still comes from Settings, which owns it.
    pub fn reset_draft(&mut self) {
        self.draft = Draft {
            record_path: self.settings.record_dir.clone(),
            ..Draft::default()
        };
        self.reset_confirm = false;
    }

    /// Ask for a device-list refresh, at most one in flight: repeat clicks
    /// return `None` while the previous request has not landed yet.
    pub fn request_refresh(&mut self, now: Instant) -> Option<Command> {
        if self.refresh_in_flight(now) {
            return None;
        }
        self.refreshing_since = Some(now);
        Some(Command::Refresh)
    }

    /// Whether a refresh is still outstanding. A snapshot that never
    /// arrives (no adb, demo backend) must not wedge the button forever,
    /// so an unanswered request goes stale after a few seconds.
    pub fn refresh_in_flight(&mut self, now: Instant) -> bool {
        match self.refreshing_since {
            Some(since) if now.duration_since(since) <= Duration::from_secs(3) => true,
            Some(_) => {
                self.refreshing_since = None;
                false
            }
            None => false,
        }
    }

    /// Start one manual update check; a second click while one runs is a
    /// no-op instead of a second concurrent fetch.
    pub fn request_update_check(&mut self) -> Option<Command> {
        if self.update_checking {
            return None;
        }
        self.update_checking = true;
        Some(Command::CheckUpdate)
    }

    /// Restarting adb kills the shared server every client rides on. With
    /// sessions running, the first click only arms the confirmation (the
    /// button turns into its own confirm label); with none running it goes
    /// straight through.
    pub fn request_restart_adb(&mut self) -> Option<Command> {
        if self.running_count() > 0 && !self.restart_adb_confirm {
            self.restart_adb_confirm = true;
            return None;
        }
        self.restart_adb_confirm = false;
        Some(Command::RestartAdb)
    }

    /// The link state of a saved endpoint; `Unknown` when it was never probed.
    pub fn wireless_link(&self, endpoint: &str) -> WirelessLink {
        self.wireless_links
            .get(endpoint)
            .copied()
            .unwrap_or_default()
    }

    /// Clicking a saved endpoint: validate the address, show "Connecting" and
    /// hand `adb connect` to the supervisor (scheme §3.4).
    pub fn request_wireless_connect(&mut self, endpoint: &str) -> Option<Command> {
        if !self.wireless.iter().any(|saved| saved.endpoint == endpoint) {
            return None;
        }
        let endpoint = validate_endpoint(endpoint).ok()?.to_string();
        self.forget_confirm = None;
        self.wireless_links
            .insert(endpoint.clone(), WirelessLink::Connecting);
        Some(Command::WirelessConnect { endpoint })
    }

    /// Manual `adb connect` of an already-paired phone (scheme §3.4): saves
    /// the endpoint first, so the reconnect loop and the rail can own it from
    /// here on. An invalid address changes nothing.
    pub fn request_manual_connect(&mut self, endpoint: &str) -> Option<Command> {
        let endpoint = validate_endpoint(endpoint).ok()?.to_string();
        if !self.wireless.iter().any(|saved| saved.endpoint == endpoint) {
            let saved = WirelessEndpoint::new(&endpoint, endpoint_host(&endpoint), true)?;
            self.wireless.push(saved);
        }
        self.forget_confirm = None;
        self.wireless_links
            .insert(endpoint.clone(), WirelessLink::Connecting);
        Some(Command::WirelessConnect { endpoint })
    }

    /// Disconnect one saved endpoint without forgetting it.
    pub fn request_wireless_disconnect(&mut self, endpoint: &str) -> Option<Command> {
        if !self.wireless.iter().any(|saved| saved.endpoint == endpoint) {
            return None;
        }
        let endpoint = validate_endpoint(endpoint).ok()?.to_string();
        if self.forget_confirm.as_deref() == Some(endpoint.as_str()) {
            self.forget_confirm = None;
        }
        self.wireless_links
            .insert(endpoint.clone(), WirelessLink::Disconnected);
        Some(Command::WirelessDisconnect { endpoint })
    }

    /// "Forget": remove a saved endpoint. The app pushes the new snapshot to
    /// the supervisor on its next update (scheme §3.4). The removed entry
    /// is kept for the toast's Undo window; a fresh manual connect of the
    /// same endpoint overwrites the slot harmlessly.
    pub fn forget_wireless(&mut self, endpoint: &str) {
        if let Some(saved) = self.wireless.iter().find(|s| s.endpoint == endpoint) {
            self.last_forgotten = Some(saved.clone());
        }
        self.wireless.retain(|saved| saved.endpoint != endpoint);
        self.wireless_links.remove(endpoint);
        if self.forget_confirm.as_deref() == Some(endpoint) {
            self.forget_confirm = None;
        }
        push_notice(
            self,
            Notice::WirelessForgotten {
                endpoint: endpoint.to_string(),
            },
        );
    }

    /// Undo the last forget: puts the saved endpoint (auto-reconnect
    /// switch included) back; the supervisor picks it up from the next
    /// synced snapshot. Returns `false` when nothing is left to undo.
    pub fn restore_forgotten_wireless(&mut self) -> bool {
        let Some(saved) = self.last_forgotten.take() else {
            return false;
        };
        if self.wireless.iter().any(|s| s.endpoint == saved.endpoint) {
            return false;
        }
        self.wireless.push(saved);
        true
    }

    /// The per-endpoint auto-reconnect switch (scheme §3.4).
    ///
    /// Goes through the reducer so a test or a future menu can flip the same
    /// flag the way the rail does; an endpoint that is not saved is ignored.
    pub fn toggle_wireless_reconnect(&mut self, endpoint: &str) {
        apply(
            self,
            AppEvent::ToggleAutoReconnect {
                endpoint: endpoint.to_string(),
            },
        );
    }
}

/// Result of a manual app-update check (Diagnostics page).
#[derive(Clone, Debug, PartialEq)]
pub enum UpdateStatus {
    /// A newer release exists on the configured update channel.
    Available { version: String, url: String },
    /// The running version is the newest available.
    UpToDate { version: String },
    /// No channel configured, network failure, or unparsable response.
    /// `reason` is a short machine-readable code, not user prose.
    Unavailable { reason: String },
}

/// How long a requested recording toggle or screenshot may stay unconfirmed
/// before the UI stops waiting for an answer that is not coming.
const PENDING_STALE: Duration = Duration::from_secs(15);

/// The console pane's default height in logical pixels: a 36 px header, a
/// rule and eight 20 px log rows (scheme §3.2).
pub const CONSOLE_HEIGHT: f32 = 206.0;
/// The smallest the console pane may be dragged, header included.
pub const CONSOLE_MIN_HEIGHT: f32 = 96.0;
/// The largest the console pane may be dragged.
pub const CONSOLE_MAX_HEIGHT: f32 = 420.0;
/// The main column keeps at least this much height, whatever the console is
/// dragged to: a starved form is worse than a shorter log.
pub const MAIN_MIN_HEIGHT: f32 = 320.0;

/// One-shot feedback for the UI. The reducer queues it; `view::toast` turns
/// it into a toast on the next frame and clears the queue.
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    /// A screenshot was written; `path` is the file.
    ScreenshotSaved { path: String },
    /// A screenshot could not be taken or written.
    ScreenshotFailed { message: String },
    /// A session failed to start or stop. The device page already shows it
    /// for the selected device; the toast covers the others.
    SessionFailed { key: DeviceKey, message: String },
    /// A plain one-shot message the app builds itself (already localised by
    /// the caller): hotkey declines, the armed window-quit warning, …
    Message {
        title: String,
        description: String,
        danger: bool,
    },
    /// A saved wireless endpoint was forgotten; the toast offers Undo for
    /// as long as it lives (the forgotten copy sits in `last_forgotten`).
    WirelessForgotten { endpoint: String },
    /// A pairing attempt finished while its dialog was closed (Escape or
    /// scrim), so the result would otherwise never reach the user.
    PairingFinished {
        endpoint: String,
        status: PairStatus,
    },
}

/// Events the app reduces. Every session-changing event carries the
/// generation it belongs to; stale ones are ignored.
///
/// `Devices`, `DeviceSnapshot`, `Tools`, `StartFailed` and `StopFailed` are
/// posted by the real backend (first device snapshot, poll refresh, discovery
/// result and a failed spawn/stop); the demo fixture starts already populated,
/// so they are exercised by tests and by the supervisor.
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub enum AppEvent {
    /// Replaces the device list (first snapshot or a refresh).
    Devices(Vec<Device>),
    /// Adds or replaces one device, keeping its session if the caller kept it.
    UpsertDevice(Box<Device>),
    /// A metadata refresh from the adb poller.
    ///
    /// Unlike [`AppEvent::Devices`] this keeps the UI's `generation` and
    /// session projection for known serials (scheme §4.3, problem 2) and keeps
    /// a device with a live session even when adb stops listing it. Idle
    /// devices that vanished are dropped.
    DeviceSnapshot(Vec<Device>),
    /// A manual update check finished (Diagnostics).
    UpdateChecked(UpdateStatus),
    /// One line of pinned-tool download progress for the status bar
    /// (`downloading <file>: N MB`); the log keeps the same lines.
    DownloadProgress {
        text: String,
    },
    /// The last `adb mdns services` result, posted only when the set changes
    /// (scheme §3.4). The pairing dialog prefills from `pairing`; the
    /// supervisor matches a paired phone by host in `connect`.
    MdnsServices {
        pairing: Vec<String>,
        connect: Vec<String>,
    },
    /// A finished `adb pair` attempt. The pairing code is deliberately absent:
    /// the supervisor classifies adb's output and never echoes the code.
    PairFinished {
        endpoint: String,
        status: PairStatus,
        message: String,
    },
    /// The debug endpoint resolved after a successful pairing; `None` when the
    /// 15 s wait found none (scheme §3.4).
    WirelessTarget {
        endpoint: String,
        target: Option<String>,
    },
    /// The live link state of one saved endpoint.
    WirelessLink {
        endpoint: String,
        link: WirelessLink,
    },
    /// Flip the saved `auto_reconnect` flag of one endpoint (scheme §3.4).
    ///
    /// The app's settings sync observes `DeskState::wireless`, so the new value
    /// is both persisted and pushed to the supervisor's reconnect loop without
    /// a second command. An unknown endpoint is ignored.
    ToggleAutoReconnect {
        endpoint: String,
    },
    /// `scrcpy --list-cameras` for one device (scheme §6 Phase 3). An empty
    /// list means the device could not be listed; the view keeps its presets.
    CamerasListed {
        key: DeviceKey,
        cameras: Vec<CameraOption>,
    },
    /// A screenshot finished; `path` is the file that was written.
    ScreenshotSaved {
        key: DeviceKey,
        path: String,
    },
    /// A screenshot could not be taken or written.
    ScreenshotFailed {
        key: DeviceKey,
        message: String,
    },
    /// `adb kill-server` + `start-server` finished; `detail` is the failing
    /// step's line and empty on success.
    AdbRestarted {
        ok: bool,
        detail: String,
    },
    /// Tool discovery / version result for the chrome and Diagnostics.
    Tools(ToolStatus),
    Select(DeviceKey),
    Route(Route),
    StartRequested {
        key: DeviceKey,
        generation: u64,
        at: Instant,
    },
    Started {
        key: DeviceKey,
        generation: u64,
        at: Instant,
    },
    StartFailed {
        key: DeviceKey,
        generation: u64,
        message: String,
    },
    /// The stop path gave up (the process survived termination); mirrors the
    /// core's `SessionEventKind::StopFailed`.
    StopFailed {
        key: DeviceKey,
        generation: u64,
        message: String,
    },
    StopRequested {
        key: DeviceKey,
        generation: u64,
        at: Instant,
    },
    Stopped {
        key: DeviceKey,
        generation: u64,
    },
    Recording {
        key: DeviceKey,
        generation: u64,
        on: bool,
    },
    Log(LogLine),
    /// The tray menu or a tray click (scheme §4.4). Posted by `platform.rs`
    /// through the tray event handler, never by the backend; `DeskApp::update`
    /// handles it because only it has an `AppControl`.
    Tray(TrayAction),
    /// The global recenter accelerator fired. Same path as [`AppEvent::Tray`].
    HotkeyRecenter,
    /// A second process asked this one to show its window (scheme §4.4).
    SecondInstance,
}

/// Keeps only valid, unique `host:port` addresses in their original order.
///
/// mDNS rows and persisted endpoints both pass through here, so the dialog, the
/// sidebar and the supervisor only ever see strings `adb` would accept.
fn validated_endpoints(endpoints: Vec<String>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for endpoint in endpoints {
        let Ok(endpoint) = validate_endpoint(&endpoint) else {
            continue;
        };
        if !kept.iter().any(|seen| seen == endpoint) {
            kept.push(endpoint.to_string());
        }
    }
    kept
}

/// Changes the selection and drops the camera listing that belonged to the
/// previous device (scheme §6 Phase 3).
fn select_device(state: &mut DeskState, key: Option<DeviceKey>) {
    if state.selected != key {
        state.selected = key;
        state.cameras = CameraCatalog::default();
    }
}

/// The selection a replaced device list falls back to when the current one
/// no longer exists: the first ready device, else the first listed, else
/// `None` for an empty list. Shared by every list-replacing event so a
/// non-empty list never sits unselected behind an empty state.
fn fallback_selection(devices: &[Device]) -> Option<DeviceKey> {
    devices
        .iter()
        .find(|device| device.health == Health::Ready)
        .or_else(|| devices.first())
        .map(|device| device.key.clone())
}

/// Queues one toast for the next frame, keeping the queue short: a window
/// that is not painting must not accumulate feedback forever.
pub(crate) fn push_notice(state: &mut DeskState, notice: Notice) {
    const PENDING: usize = 8;
    if state.notices.len() >= PENDING {
        state.notices.remove(0);
    }
    state.notices.push(notice);
}

/// The one reducer: state + event -> state. No I/O, no clock, no UI.
pub fn apply(state: &mut DeskState, event: AppEvent) {
    match event {
        AppEvent::Devices(devices) => {
            state.refreshing_since = None;
            state.devices = devices;
            let keep = state
                .selected
                .as_ref()
                .is_some_and(|key| state.devices.iter().any(|device| &device.key == key));
            if !keep {
                let next = fallback_selection(&state.devices);
                select_device(state, next);
            }
        }
        AppEvent::UpsertDevice(device) => match state.device_mut(&device.key) {
            Some(existing) => *existing = *device,
            None => {
                if state.selected.is_none() {
                    state.selected = Some(device.key.clone());
                }
                state.devices.push(*device);
            }
        },
        AppEvent::DeviceSnapshot(devices) => {
            let mut merged: Vec<Device> = Vec::with_capacity(devices.len());
            for mut incoming in devices {
                if let Some(existing) = state.devices.iter().find(|known| known.key == incoming.key)
                {
                    // A poll carries metadata only: the UI owns the generation
                    // and the phase projection. Resetting either would let a
                    // stale event through or blank a running row.
                    incoming.generation = existing.generation;
                    incoming.session = existing.session.clone();
                    incoming.session_draft = existing.session_draft.clone();
                    incoming.recording_pending_since = existing.recording_pending_since;
                    incoming.screenshot_pending_since = existing.screenshot_pending_since;
                }
                merged.push(incoming);
            }
            // A running session outlives the device leaving `adb devices`
            // (unplugged, wireless drop); keep its row so it can be stopped.
            for existing in &state.devices {
                if existing.session.is_some()
                    && !merged.iter().any(|known| known.key == existing.key)
                {
                    merged.push(existing.clone());
                }
            }
            state.devices = merged;
            state.refreshing_since = None;
            let keep = state
                .selected
                .as_ref()
                .is_some_and(|key| state.devices.iter().any(|device| &device.key == key));
            if !keep {
                let next = fallback_selection(&state.devices);
                select_device(state, next);
            }
            // A saved endpoint that adb lists as ready is connected, whatever
            // the last connect attempt said (a phone can come back by itself).
            let connected: Vec<String> = state
                .wireless
                .iter()
                .filter(|saved| {
                    state.devices.iter().any(|device| {
                        device.serial == saved.endpoint && device.health == Health::Ready
                    })
                })
                .map(|saved| saved.endpoint.clone())
                .collect();
            for endpoint in connected {
                if state.wireless_links.get(&endpoint) != Some(&WirelessLink::Connected) {
                    state
                        .wireless_links
                        .insert(endpoint, WirelessLink::Connected);
                }
            }
        }
        AppEvent::MdnsServices { pairing, connect } => {
            state.pairing_candidates = validated_endpoints(pairing);
            state.connect_candidates = validated_endpoints(connect);
        }
        AppEvent::PairFinished {
            endpoint,
            status,
            message,
        } => {
            let pairing = &mut state.pairing;
            // Only the attempt in flight may finish; a duplicate is stale.
            if pairing.pending.as_deref() != Some(endpoint.as_str()) {
                return;
            }
            pairing.pending = None;
            pairing.busy = false;
            pairing.code.clear();
            if !status.is_success() {
                pairing.target = None;
                pairing.target_checked = false;
            }
            pairing.result = Some(PairNote {
                endpoint: endpoint.clone(),
                status,
                message,
            });
            // The dialog shows the result in place; if the user already
            // Escape-closed it, the toast is the only way the outcome
            // still reaches them.
            if !state.pairing_dialog_open {
                push_notice(state, Notice::PairingFinished { endpoint, status });
            }
        }
        AppEvent::WirelessTarget { endpoint, target } => {
            if state
                .pairing
                .result
                .as_ref()
                .is_none_or(|note| note.endpoint != endpoint)
            {
                return;
            }
            state.pairing.target_checked = true;
            state.pairing.target = target.as_deref().and_then(|target| {
                let saved = WirelessEndpoint::new(target, endpoint_host(target), true)?;
                if !state
                    .wireless
                    .iter()
                    .any(|known| known.endpoint == saved.endpoint)
                {
                    state
                        .wireless_links
                        .insert(saved.endpoint.clone(), WirelessLink::Connecting);
                    state.wireless.push(saved);
                }
                Some(target.to_string())
            });
        }
        AppEvent::WirelessLink { endpoint, link } => {
            let Ok(endpoint) = validate_endpoint(&endpoint) else {
                return;
            };
            if state
                .wireless
                .iter()
                .any(|saved| saved.endpoint == endpoint)
            {
                state.wireless_links.insert(endpoint.to_string(), link);
            }
        }
        AppEvent::ToggleAutoReconnect { endpoint } => {
            let Ok(endpoint) = validate_endpoint(&endpoint) else {
                return;
            };
            if let Some(saved) = state
                .wireless
                .iter_mut()
                .find(|saved| saved.endpoint == endpoint)
            {
                saved.auto_reconnect = !saved.auto_reconnect;
            }
        }
        AppEvent::Tools(tools) => {
            state.tools = tools;
            if state.tools.ready {
                state.tools_download = None;
            }
        }
        AppEvent::AdbRestarted { ok, detail } => {
            // The restart has no other visible effect: the device list comes
            // back by itself, so the outcome needs a toast of its own.
            let locale = state.settings.locale;
            let title = match ok {
                true => Msg::ToastAdbRestarted,
                false => Msg::ToastAdbRestartFailed,
            };
            push_notice(
                state,
                Notice::Message {
                    title: i18n::t(locale, title).to_string(),
                    description: match ok {
                        true => String::new(),
                        false => detail,
                    },
                    danger: !ok,
                },
            );
        }
        AppEvent::Select(key) => {
            if state.devices.iter().any(|device| device.key == key) {
                select_device(state, Some(key));
                state.route = Route::Device;
            }
        }
        AppEvent::CamerasListed { key, cameras } => {
            // Only the selected device's listing may land: a result for a
            // device the user already left is stale, because the switch
            // cleared the catalog it belonged to.
            if state.selected.as_ref() == Some(&key) {
                state.cameras.apply_listing(&key, cameras);
            }
        }
        AppEvent::Route(route) => state.route = route,
        AppEvent::StartRequested {
            key,
            generation,
            at,
        } => {
            // Freeze the draft being started: the session card summarizes
            // this snapshot, while the form below stays editable for the
            // next start (RestartApply reconciles the two).
            let frozen = state.draft.clone();
            let Some(device) = state.device_mut(&key) else {
                return;
            };
            if generation <= device.generation || !device.can_start() {
                return;
            }
            device.generation = generation;
            device.session_draft = Some(frozen);
            device.recording_pending_since = None;
            device.session = Some(Session {
                phase: Phase::Starting { since: at },
            });
        }
        AppEvent::Started {
            key,
            generation,
            at,
        } => {
            let Some(device) = state.device_mut(&key) else {
                return;
            };
            if generation != device.generation
                || !matches!(
                    device.session,
                    Some(Session {
                        phase: Phase::Starting { .. }
                    })
                )
            {
                return;
            }
            device.session = Some(Session {
                phase: Phase::Running {
                    started_at: at,
                    recording: false,
                },
            });
            device.recording_pending_since = None;
        }
        AppEvent::ScreenshotSaved { key, path } => {
            if let Some(device) = state.device_mut(&key) {
                device.screenshot_pending_since = None;
            }
            state.last_screenshot = Some(path.clone());
            push_notice(state, Notice::ScreenshotSaved { path });
        }
        AppEvent::ScreenshotFailed { key, message } => {
            if let Some(device) = state.device_mut(&key) {
                device.screenshot_pending_since = None;
            }
            push_notice(state, Notice::ScreenshotFailed { message });
        }
        AppEvent::StartFailed {
            key,
            generation,
            message,
        } => {
            let Some(device) = state.device_mut(&key) else {
                return;
            };
            if generation != device.generation
                || !matches!(
                    device.session,
                    Some(Session {
                        phase: Phase::Starting { .. }
                    })
                )
            {
                return;
            }
            device.session = Some(Session {
                phase: Phase::Failed {
                    message: message.clone(),
                },
            });
            device.recording_pending_since = None;
            push_notice(state, Notice::SessionFailed { key, message });
        }
        AppEvent::StopFailed {
            key,
            generation,
            message,
        } => {
            let Some(device) = state.device_mut(&key) else {
                return;
            };
            if generation != device.generation
                || !matches!(
                    device.session,
                    Some(Session {
                        phase: Phase::Stopping { .. }
                    })
                )
            {
                return;
            }
            // A failed stop keeps the generation and shows the error; the row
            // is retryable like a failed start.
            device.session = Some(Session {
                phase: Phase::Failed {
                    message: message.clone(),
                },
            });
            device.recording_pending_since = None;
            push_notice(state, Notice::SessionFailed { key, message });
        }
        AppEvent::StopRequested {
            key,
            generation,
            at,
        } => {
            let Some(device) = state.device_mut(&key) else {
                return;
            };
            if !device.can_stop() || generation <= device.generation {
                return;
            }
            device.generation = generation;
            device.recording_pending_since = None;
            device.session = Some(Session {
                phase: Phase::Stopping { since: at },
            });
        }
        AppEvent::Stopped { key, generation } => {
            let Some(device) = state.device_mut(&key) else {
                return;
            };
            if generation != device.generation {
                return;
            }
            // Idempotent: a late duplicate is a no-op.
            device.session = None;
            device.recording_pending_since = None;
            if state.running_count() == 0 {
                // Nothing left to protect: both confirmations lapse.
                state.quit_confirm_open = false;
                state.restart_adb_confirm = false;
            }
        }
        AppEvent::Recording {
            key,
            generation,
            on,
        } => {
            let confirmed = {
                let Some(device) = state.device_mut(&key) else {
                    return;
                };
                if generation != device.generation {
                    return;
                }
                if let Some(Session {
                    phase: Phase::Running { recording, .. },
                }) = &mut device.session
                {
                    *recording = on;
                }
                // A mark here means the request is still out, so this event is
                // the supervisor's confirmation, not the optimistic one.
                device.recording_pending_since.take().is_some()
            };
            if confirmed {
                let locale = state.settings.locale;
                let title = match on {
                    true => Msg::ToastRecordingStarted,
                    false => Msg::ToastRecordingStopped,
                };
                push_notice(
                    state,
                    Notice::Message {
                        title: i18n::t(locale, title).to_string(),
                        description: String::new(),
                        danger: false,
                    },
                );
            }
        }
        AppEvent::UpdateChecked(status) => {
            state.update_checking = false;
            state.update_status = Some(status);
        }
        AppEvent::DownloadProgress { text } => {
            state.tools_download = Some(text);
        }
        AppEvent::Log(line) => {
            let mut line = line;
            state.next_log_seq += 1;
            line.seq = state.next_log_seq;
            state.logs.push(line);
            // Keep the console bounded; the scheme keeps the last 200 lines,
            // this skeleton keeps more so filtering has something to chew on.
            const MAX_LOGS: usize = 500;
            if state.logs.len() > MAX_LOGS {
                let excess = state.logs.len() - MAX_LOGS;
                state.logs.drain(..excess);
            }
        }
        // Lifecycle actions need `AppControl` (open/focus/quit) or the backend,
        // neither of which belongs in the pure reducer; `DeskApp::update`
        // consumes them before they could reach `apply`.
        AppEvent::Tray(_) | AppEvent::HotkeyRecenter | AppEvent::SecondInstance => {}
    }
}

/// `hh:mm:ss` for the device header.
pub fn format_hms(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds / 60) % 60,
        seconds % 60
    )
}

/// `mm:ss` (or `hh:mm:ss` past an hour) for the compact device row.
pub fn format_mmss(elapsed: Duration) -> String {
    if elapsed.as_secs() >= 3600 {
        format_hms(elapsed)
    } else {
        let seconds = elapsed.as_secs();
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> DeviceKey {
        DeviceKey("PIXEL8PRO".into())
    }

    fn fixture() -> DeskState {
        DeskState::demo(Instant::now())
    }

    fn start(state: &mut DeskState, key: &DeviceKey, now: Instant) -> u64 {
        state
            .request_start(key, now)
            .expect("a start command for a ready device");
        state.device(key).expect("device").generation
    }

    /// A stale `Started` from the previous generation must not revive a
    /// session that the user already stopped (scheme §4.3, problem 2).
    #[test]
    fn stale_generation_events_are_dropped() {
        let now = Instant::now();
        let mut state = fixture();
        // The idle device: the demo's Pixel 8 Pro is already running.
        let key = DeviceKey("PX7DEMO01".into());

        let first = start(&mut state, &key, now);
        let stop = state.request_stop(&key, now).expect("stop command");
        let second = match stop {
            Command::Stop { generation, .. } => generation,
            other => panic!("expected stop, got {other:?}"),
        };
        assert!(second > first);
        assert_eq!(state.device(&key).unwrap().status(), DeviceStatus::Stopping);

        // Late event from the first start: dropped.
        apply(
            &mut state,
            AppEvent::Started {
                key: key.clone(),
                generation: first,
                at: now,
            },
        );
        assert_eq!(state.device(&key).unwrap().status(), DeviceStatus::Stopping);

        // The current generation's stop event is accepted.
        apply(
            &mut state,
            AppEvent::Stopped {
                key: key.clone(),
                generation: second,
            },
        );
        assert_eq!(state.device(&key).unwrap().status(), DeviceStatus::Ready);
        assert!(state.device(&key).unwrap().session.is_none());

        // A duplicate late stop is harmless.
        apply(
            &mut state,
            AppEvent::Stopped {
                key: key.clone(),
                generation: second,
            },
        );
        assert!(state.device(&key).unwrap().session.is_none());
    }

    /// Starting and confirming moves Ready -> Starting -> Running, and the
    /// elapsed time is derived from the stored start instant.
    #[test]
    fn start_and_started_move_to_running() {
        let now = Instant::now();
        let mut state = fixture();
        // The demo device is already running; use the idle one.
        let key = DeviceKey("PX7DEMO01".into());
        let generation = start(&mut state, &key, now);
        assert_eq!(state.device(&key).unwrap().status(), DeviceStatus::Starting);

        apply(
            &mut state,
            AppEvent::Started {
                key: key.clone(),
                generation,
                at: now,
            },
        );
        let device = state.device(&key).unwrap();
        assert_eq!(device.status(), DeviceStatus::Running);
        assert_eq!(
            device.elapsed(now + Duration::from_secs(90)),
            Some(Duration::from_secs(90))
        );
    }

    /// A failed start keeps the generation, shows the error and allows a retry.
    #[test]
    fn failed_start_is_recoverable() {
        let now = Instant::now();
        let mut state = fixture();
        let key = DeviceKey("PX7DEMO01".into());
        let generation = start(&mut state, &key, now);

        apply(
            &mut state,
            AppEvent::StartFailed {
                key: key.clone(),
                generation,
                message: String::from("server push failed"),
            },
        );
        let device = state.device(&key).unwrap();
        assert_eq!(device.status(), DeviceStatus::Failed);
        assert_eq!(device.failure(), Some("server push failed"));
        assert!(device.can_start(), "a failed session is retryable");
    }

    /// Stop while running goes through Stopping and only then back to Ready.
    #[test]
    fn stop_moves_running_through_stopping_to_ready() {
        let mut state = fixture();
        let key = key();
        assert!(state.device(&key).unwrap().is_running());

        let command = state
            .request_stop(&key, Instant::now())
            .expect("stop command");
        let generation = match command {
            Command::Stop { generation, .. } => generation,
            other => panic!("expected stop, got {other:?}"),
        };
        assert_eq!(state.device(&key).unwrap().status(), DeviceStatus::Stopping);

        apply(
            &mut state,
            AppEvent::Stopped {
                key: key.clone(),
                generation,
            },
        );
        assert_eq!(state.device(&key).unwrap().status(), DeviceStatus::Ready);
    }

    /// Selecting a device switches the view to it; unknown keys are ignored.
    #[test]
    fn selection_switches_device_and_ignores_unknown_keys() {
        let mut state = fixture();
        state.route = Route::Settings;
        apply(&mut state, AppEvent::Select(DeviceKey("PX7DEMO01".into())));
        assert_eq!(state.selected, Some(DeviceKey("PX7DEMO01".into())));
        assert_eq!(state.route, Route::Device);

        apply(&mut state, AppEvent::Select(DeviceKey("nope".into())));
        assert_eq!(state.selected, Some(DeviceKey("PX7DEMO01".into())));
    }

    /// Recording can only change on the current generation of a running session.
    #[test]
    fn recording_only_applies_to_the_running_generation() {
        let mut state = fixture();
        let key = key();
        let generation = state.device(&key).unwrap().generation;

        apply(
            &mut state,
            AppEvent::Recording {
                key: key.clone(),
                generation: generation + 1,
                on: true,
            },
        );
        assert!(!state.device(&key).unwrap().is_recording());

        apply(
            &mut state,
            AppEvent::Recording {
                key: key.clone(),
                generation,
                on: true,
            },
        );
        assert!(state.device(&key).unwrap().is_recording());
    }

    /// A poll refresh keeps the UI's generation and session for a known serial
    /// and drops idle devices that vanished.
    #[test]
    fn a_device_snapshot_keeps_generation_and_running_session() {
        let mut state = fixture();
        let key = key();
        let generation = state.device(&key).unwrap().generation;

        let mut refreshed = Device::new(
            "PIXEL8PRO",
            "Pixel 8 Pro",
            "Google",
            "Android 16",
            Connection::Usb,
        );
        refreshed.health = Health::Ready;
        apply(&mut state, AppEvent::DeviceSnapshot(vec![refreshed]));

        let device = state.device(&key).unwrap();
        assert_eq!(device.generation, generation);
        assert!(device.is_running());
        assert_eq!(device.android, "Android 16");
        assert_eq!(state.devices.len(), 1, "the idle demo device is gone");
    }

    /// A running session survives the device disappearing from adb.
    #[test]
    fn a_running_session_survives_an_empty_snapshot() {
        let mut state = fixture();
        apply(&mut state, AppEvent::DeviceSnapshot(Vec::new()));
        assert_eq!(state.devices.len(), 1);
        assert!(state.device(&key()).unwrap().is_running());
        assert_eq!(state.selected, Some(key()));
    }

    /// Regression: a replaced list with devices but no (valid) selection
    /// auto-selects instead of sitting on the empty state — the screenshot
    /// showed a found phone beside "no phone found". `Devices` and
    /// `DeviceSnapshot` share the fallback.
    #[test]
    fn a_replaced_list_auto_selects_the_first_ready_device() {
        let offline = {
            let mut device = Device::new(
                "OFFLINE1",
                "Offline Phone",
                "Example",
                "Android 14",
                Connection::Usb,
            );
            device.health = Health::Offline;
            device
        };
        let ready = Device::new(
            "ACE2PRO",
            "Ace 2 Pro",
            "OnePlus",
            "Android 14",
            Connection::Usb,
        );
        let ready_key = ready.key.clone();

        // Nothing selected yet: the screenshot's starting point.
        let mut state = DeskState::blank();
        apply(
            &mut state,
            AppEvent::Devices(vec![offline.clone(), ready.clone()]),
        );
        assert_eq!(state.selected, Some(ready_key.clone()));
        assert!(state.device(&ready_key).is_some());

        // A stale persisted selection is replaced the same way.
        let mut stale = DeskState::blank();
        stale.selected = Some(DeviceKey("GONE".into()));
        apply(
            &mut stale,
            AppEvent::DeviceSnapshot(vec![offline.clone(), ready.clone()]),
        );
        assert_eq!(stale.selected, Some(ready_key.clone()));

        // No ready device: fall back to the first listed, never to None
        // while the list is non-empty.
        let mut none_ready = DeskState::blank();
        apply(&mut none_ready, AppEvent::Devices(vec![offline.clone()]));
        assert_eq!(
            none_ready.selected,
            Some(DeviceKey("OFFLINE1".into())),
            "offline-only list still selects its only row"
        );

        // An empty replacement clears the selection (and only then may the
        // empty state say no phone was found).
        let mut emptied = fixture();
        apply(&mut emptied, AppEvent::Devices(Vec::new()));
        assert!(emptied.devices.is_empty());
        assert_eq!(emptied.selected, None);
    }

    /// Tool discovery updates the chrome/Diagnostics badge.
    #[test]
    fn tool_status_replaces_the_demo_versions() {
        let mut state = fixture();
        apply(
            &mut state,
            AppEvent::Tools(ToolStatus {
                scrcpy: String::from("3.3.1"),
                adb: String::from("37.0.1"),
                ready: true,
                adb_running: false,
            }),
        );
        assert_eq!(state.tools.scrcpy, "3.3.1");
        assert_eq!(state.tools.adb, "37.0.1");
        assert!(state.tools.ready);
        assert!(!state.tools.adb_running);
    }

    /// The real backend's start state has no fixtures and no fake tools.
    #[test]
    fn blank_state_has_no_demo_fixtures() {
        let state = DeskState::blank();
        assert!(state.devices.is_empty());
        assert!(state.selected.is_none());
        assert!(state.logs.is_empty());
        assert!(!state.tools.ready);
    }

    /// Logs get a monotonically increasing `seq` from the reducer.
    #[test]
    fn log_seq_is_assigned_by_the_reducer() {
        let mut state = fixture();
        let before = state.logs.last().unwrap().seq;
        apply(
            &mut state,
            AppEvent::Log(LogLine::new("14:33:00", LogLevel::Info, "desk", "hello")),
        );
        let line = state.logs.last().unwrap();
        assert_eq!(line.seq, before + 1);
    }

    /// The console filter and text search narrow the log list.
    #[test]
    fn console_filters_by_level_and_text() {
        let mut state = fixture();
        state.console_filter = LogFilter::Warn;
        let visible = state.visible_logs();
        assert!(visible.iter().all(|&i| state.logs[i].level.rank() >= 2));

        state.console_filter = LogFilter::All;
        state.console_query = String::from("renderer");
        let visible = state.visible_logs();
        assert_eq!(visible.len(), 1);
        assert!(state.logs[visible[0]].text.contains("Renderer"));
    }

    #[test]
    fn clock_formats_seconds_minutes_and_hours() {
        assert_eq!(format_hms(Duration::from_secs(872)), "00:14:32");
        assert_eq!(format_mmss(Duration::from_secs(872)), "14:32");
        assert_eq!(format_mmss(Duration::from_secs(3_723)), "01:02:03");
    }

    #[test]
    fn report_names_the_backend_and_the_devices() {
        let now = Instant::now();
        let state = DeskState::demo(now);
        let report = state.report(now, "Demo backend");
        assert!(report.contains("Demo backend"));
        assert!(report.contains("Pixel 8 Pro"));
        assert!(report.contains("running 00:14:32"));
    }

    /// The demo fixture is the wireframe: one running device at 14:32.
    #[test]
    fn demo_fixture_matches_the_wireframe() {
        let now = Instant::now();
        let state = DeskState::demo(now);
        assert_eq!(state.devices.len(), 2);
        let running = state.devices.iter().find(|d| d.is_running()).unwrap();
        assert_eq!(running.name, "Pixel 8 Pro");
        assert_eq!(format_mmss(running.elapsed(now).unwrap()), "14:32");
        assert_eq!(state.running_count(), 1);
        assert!(state.logs.len() >= 5);
    }

    /// The draft summary lines mirror the scheme's "本次会话" block.
    #[test]
    fn draft_summary_uses_the_draft_fields() {
        let locale = Locale::En;
        let mut draft = Draft::default();
        assert_eq!(
            draft.config_line(locale),
            "Default · No limit · 8 Mbps · 60 fps · H.264"
        );
        assert_eq!(draft.audio_line(locale), "On · Opus 128 kbps");
        assert_eq!(draft.behavior_line(locale), "Keep awake · Always on top");

        draft.keep_awake = false;
        draft.always_on_top = false;
        assert_eq!(draft.behavior_line(locale), "scrcpy defaults");
    }

    /// A saved endpoint that adb lists is connected; an offline row is not.
    #[test]
    fn a_snapshot_marks_a_saved_endpoint_connected() {
        let mut state = fixture();
        let endpoint = state.wireless[0].endpoint.clone();
        let mut device = Device::new(
            endpoint.clone(),
            "Pixel 8",
            "Google",
            "Android 15",
            Connection::Wifi,
        );
        device.health = Health::Offline;
        apply(&mut state, AppEvent::DeviceSnapshot(vec![device.clone()]));
        assert_eq!(state.wireless_link(&endpoint), WirelessLink::Unknown);

        device.health = Health::Ready;
        apply(&mut state, AppEvent::DeviceSnapshot(vec![device]));
        assert_eq!(state.wireless_link(&endpoint), WirelessLink::Connected);
    }

    /// The submit path validates both fields and moves the code into the
    /// command; a second submit while busy is refused.
    #[test]
    fn pairing_submit_requires_a_valid_endpoint_and_six_digits() {
        let mut pairing = PairingDraft::default();
        assert!(pairing.submit().is_none());

        pairing.endpoint = String::from("192.168.1.42:37123");
        pairing.code.input_mut().push_str("12345");
        assert!(pairing.submit().is_none());
        assert!(!pairing.busy);

        pairing.code.input_mut().clear();
        pairing.code.input_mut().push_str(" 123456 ");
        let command = pairing.submit().expect("a valid request");
        assert!(pairing.busy);
        assert_eq!(pairing.pending.as_deref(), Some("192.168.1.42:37123"));
        match command {
            Command::Pair { endpoint, code } => {
                assert_eq!(endpoint, "192.168.1.42:37123");
                assert_eq!(code.as_str(), "123456", "the code is trimmed");
                assert!(!format!("{code:?}").contains("123456"));
            }
            other => panic!("expected a pair command, got {other:?}"),
        }
        assert!(pairing.submit().is_none(), "busy refuses a second submit");
    }

    /// The reducer finishes only the attempt in flight, clears the code and
    /// keeps the result for the dialog.
    #[test]
    fn pairing_finished_clears_the_code_and_records_the_result() {
        let mut state = DeskState::blank();
        state.pairing.endpoint = String::from("192.168.1.42:37123");
        state.pairing.code.input_mut().push_str("123456");
        assert!(state.pairing.submit().is_some());

        apply(
            &mut state,
            AppEvent::PairFinished {
                endpoint: String::from("192.168.1.42:37123"),
                status: PairStatus::WrongCode,
                message: String::from("Failed: Wrong password"),
            },
        );
        assert!(!state.pairing.busy);
        assert!(state.pairing.pending.is_none());
        assert_eq!(state.pairing.code.as_str(), "");
        let note = state.pairing.result.as_ref().expect("a result");
        assert_eq!(note.status, PairStatus::WrongCode);
        assert_eq!(note.endpoint, "192.168.1.42:37123");

        // A late duplicate cannot change the finished result.
        apply(
            &mut state,
            AppEvent::PairFinished {
                endpoint: String::from("192.168.1.42:37123"),
                status: PairStatus::Paired,
                message: String::from("late"),
            },
        );
        assert_eq!(
            state.pairing.result.as_ref().map(|note| note.status),
            Some(PairStatus::WrongCode)
        );
    }

    /// A finish for another address is stale and leaves the attempt in flight.
    #[test]
    fn pairing_ignores_a_finish_for_another_endpoint() {
        let mut state = DeskState::blank();
        state.pairing.endpoint = String::from("192.168.1.42:37123");
        state.pairing.code.input_mut().push_str("123456");
        assert!(state.pairing.submit().is_some());

        apply(
            &mut state,
            AppEvent::PairFinished {
                endpoint: String::from("10.0.0.2:37123"),
                status: PairStatus::Paired,
                message: String::new(),
            },
        );
        assert!(state.pairing.busy);
        assert_eq!(state.pairing.pending.as_deref(), Some("192.168.1.42:37123"));
        assert!(state.pairing.result.is_none());
    }

    /// Closing and reopening the dialog while a pair command is in flight must
    /// not forget the attempt: its result still has a `pending` to match.
    #[test]
    fn reopening_the_dialog_keeps_an_attempt_in_flight() {
        let mut state = DeskState::blank();
        state.pairing.endpoint = String::from("192.168.1.42:37123");
        state.pairing.code.input_mut().push_str("123456");
        assert!(state.pairing.submit().is_some());

        let candidates = vec![String::from("10.0.0.2:37123")];
        state.pairing.prepare(&candidates, &[]);
        assert!(state.pairing.busy);
        assert_eq!(state.pairing.pending.as_deref(), Some("192.168.1.42:37123"));
        assert_eq!(
            state.pairing.endpoint, "192.168.1.42:37123",
            "the in-flight target stays"
        );

        apply(
            &mut state,
            AppEvent::PairFinished {
                endpoint: String::from("192.168.1.42:37123"),
                status: PairStatus::Paired,
                message: String::new(),
            },
        );
        state.pairing.prepare(&candidates, &[]);
        assert!(!state.pairing.busy);
        assert!(state.pairing.result.is_some(), "the last result is kept");
        assert_eq!(state.pairing.code.as_str(), "");
        assert_eq!(
            state.pairing.endpoint, "192.168.1.42:37123",
            "a valid field is kept"
        );

        // The target that arrives after the reopen still finds its result and
        // is saved, so closing the dialog cannot lose a paired phone.
        apply(
            &mut state,
            AppEvent::WirelessTarget {
                endpoint: String::from("192.168.1.42:37123"),
                target: Some(String::from("192.168.1.42:39555")),
            },
        );
        assert_eq!(state.wireless.len(), 1);
        assert_eq!(state.pairing.target.as_deref(), Some("192.168.1.42:39555"));
    }

    /// The resolved debug endpoint becomes a saved row exactly once.
    #[test]
    fn the_wireless_target_is_saved_once_after_pairing() {
        let mut state = DeskState::blank();
        state.pairing.endpoint = String::from("192.168.1.42:37123");
        state.pairing.code.input_mut().push_str("123456");
        assert!(state.pairing.submit().is_some());
        apply(
            &mut state,
            AppEvent::PairFinished {
                endpoint: String::from("192.168.1.42:37123"),
                status: PairStatus::Paired,
                message: String::new(),
            },
        );
        apply(
            &mut state,
            AppEvent::WirelessTarget {
                endpoint: String::from("192.168.1.42:37123"),
                target: Some(String::from("192.168.1.42:39555")),
            },
        );
        assert_eq!(state.wireless.len(), 1);
        assert_eq!(state.wireless[0].endpoint, "192.168.1.42:39555");
        assert!(state.wireless[0].auto_reconnect);
        assert_eq!(
            state.wireless_link("192.168.1.42:39555"),
            WirelessLink::Connecting
        );
        assert_eq!(state.pairing.target.as_deref(), Some("192.168.1.42:39555"));
        assert!(state.pairing.target_checked);

        apply(
            &mut state,
            AppEvent::WirelessTarget {
                endpoint: String::from("192.168.1.42:37123"),
                target: Some(String::from("192.168.1.42:39555")),
            },
        );
        assert_eq!(state.wireless.len(), 1, "no duplicate row");
    }

    /// A failed connect search marks the check done and saves nothing.
    #[test]
    fn a_missing_wireless_target_is_reported_without_a_row() {
        let mut state = DeskState::blank();
        state.pairing.endpoint = String::from("192.168.1.42:37123");
        state.pairing.code.input_mut().push_str("123456");
        assert!(state.pairing.submit().is_some());
        apply(
            &mut state,
            AppEvent::PairFinished {
                endpoint: String::from("192.168.1.42:37123"),
                status: PairStatus::Paired,
                message: String::new(),
            },
        );
        apply(
            &mut state,
            AppEvent::WirelessTarget {
                endpoint: String::from("192.168.1.42:37123"),
                target: None,
            },
        );
        assert!(state.wireless.is_empty());
        assert!(state.pairing.target.is_none());
        assert!(state.pairing.target_checked);
    }

    /// Sidebar actions: connect only saved endpoints, forget removes the row.
    #[test]
    fn wireless_actions_touch_only_saved_endpoints() {
        let mut state = fixture();
        let endpoint = state.wireless[0].endpoint.clone();
        assert!(state.request_wireless_connect("10.9.9.9:5555").is_none());

        let command = state
            .request_wireless_connect(&endpoint)
            .expect("a connect command");
        assert!(matches!(command, Command::WirelessConnect { .. }));
        assert_eq!(state.wireless_link(&endpoint), WirelessLink::Connecting);

        apply(
            &mut state,
            AppEvent::WirelessLink {
                endpoint: String::from("10.9.9.9:5555"),
                link: WirelessLink::Connected,
            },
        );
        assert!(!state.wireless_links.contains_key("10.9.9.9:5555"));

        state.forget_wireless(&endpoint);
        assert!(state.wireless.is_empty());
        assert!(state.wireless_links.is_empty());
    }

    /// The auto-reconnect switch flips only the saved row that owns it, and an
    /// unknown or invalid endpoint is ignored (scheme §3.4).
    #[test]
    fn the_auto_reconnect_toggle_flips_only_saved_endpoints() {
        let mut state = fixture();
        let endpoint = state.wireless[0].endpoint.clone();
        assert!(state.wireless[0].auto_reconnect);

        state.toggle_wireless_reconnect(&endpoint);
        assert!(!state.wireless[0].auto_reconnect, "the switch goes off");

        apply(
            &mut state,
            AppEvent::ToggleAutoReconnect {
                endpoint: endpoint.clone(),
            },
        );
        assert!(state.wireless[0].auto_reconnect, "and back on");

        state.toggle_wireless_reconnect("10.9.9.9:5555");
        state.toggle_wireless_reconnect("-s");
        assert_eq!(state.wireless.len(), 1);
        assert!(
            state.wireless[0].auto_reconnect,
            "an unknown or invalid endpoint changes nothing"
        );
    }

    /// Forgetting removes the saved row and its runtime link state; the
    /// supervisor's disconnect is issued by the rail, not by this pure step.
    #[test]
    fn forgetting_an_endpoint_drops_its_link_state() {
        let mut state = fixture();
        let endpoint = state.wireless[0].endpoint.clone();
        state
            .wireless_links
            .insert(endpoint.clone(), WirelessLink::Connected);

        state.forget_wireless(&endpoint);
        assert!(state.wireless.is_empty());
        assert!(!state.wireless_links.contains_key(&endpoint));
    }

    /// mDNS candidates are validated and deduplicated before they reach the
    /// dialog or the reconnect hints.
    #[test]
    fn mdns_candidates_keep_only_valid_unique_endpoints() {
        let mut state = DeskState::blank();
        apply(
            &mut state,
            AppEvent::MdnsServices {
                pairing: vec![
                    String::from("192.168.1.42:37123"),
                    String::from("-s"),
                    String::from("192.168.1.42:37123"),
                ],
                connect: vec![String::from("192.168.1.42:39555")],
            },
        );
        assert_eq!(
            state.pairing_candidates,
            ["192.168.1.42:37123"],
            "only valid, unique pairing rows"
        );
        assert_eq!(state.connect_candidates, ["192.168.1.42:39555"]);
    }

    #[test]
    fn endpoint_host_strips_the_port_and_ipv6_brackets() {
        assert_eq!(endpoint_host("192.168.1.42:37123"), "192.168.1.42");
        assert_eq!(endpoint_host("phone.local:5555"), "phone.local");
        assert_eq!(endpoint_host("[fe80::1]:39555"), "fe80::1");
        assert_eq!(endpoint_host("no-port"), "no-port");
        assert_eq!(endpoint_host(""), "");
    }

    /// The code is memory-only: neither a Debug dump nor the diagnostics
    /// report may contain it.
    #[test]
    fn the_pairing_code_never_reaches_the_report_or_debug() {
        let mut state = DeskState::blank();
        state.pairing.endpoint = String::from("192.168.1.42:37123");
        state.pairing.code.input_mut().push_str("123456");

        let debug = format!("{state:?}");
        assert!(!debug.contains("123456"), "{debug}");
        assert!(debug.contains("redacted"), "{debug}");

        let report = state.report(Instant::now(), "Demo backend");
        assert!(!report.contains("123456"), "{report}");
    }

    /// A fresh draft mirrors and leaves every mode-specific field at "scrcpy
    /// default" (scheme §6 Phase 3).
    #[test]
    fn the_draft_starts_in_mirror_mode_with_engine_defaults() {
        let draft = Draft::default();
        assert_eq!(draft.mode, LaunchMode::Mirror);
        assert_eq!(draft.camera_facing, CameraFacing::Default);
        assert_eq!(draft.camera_facing.value(), None);
        assert_eq!(draft.camera_size, "");
        assert_eq!(draft.camera_size_value(), None);
        assert_eq!(draft.camera_id, "");
        assert_eq!(draft.camera_id_value(), None);
        assert!(!draft.camera_high_speed);
        assert_eq!(draft.new_display_size, DisplaySize::Auto);
        assert_eq!(draft.new_display_size.dimensions(), None);
        assert!(!draft.flex_display);
        assert_eq!(draft.start_app, "");
        assert_eq!(draft.start_app_value(), None);
        assert!(draft.system_decorations);
        // The four mode labels exist in both catalogs (the catalog test pins
        // the copy; this pins the picker's options).
        assert_eq!(LaunchMode::ALL.len(), 4);
        assert_eq!(CameraFacing::ALL.len(), 4);
        assert_eq!(DisplaySize::ALL.len(), 5);
    }

    /// Only a numeric camera id reaches the core; anything else means "the
    /// default camera". Flexible resizing needs control.
    #[test]
    fn draft_helpers_keep_engine_defaults_for_unusable_text() {
        let draft = Draft {
            camera_id: String::from(" 2 "),
            ..Default::default()
        };
        assert_eq!(draft.camera_id_value(), Some(2));
        let draft = Draft {
            camera_id: String::from("back"),
            ..Default::default()
        };
        assert_eq!(draft.camera_id_value(), None);
        let draft = Draft {
            camera_size: String::from("  1920x1080 "),
            start_app: String::from(" com.example.app "),
            ..Default::default()
        };
        assert_eq!(draft.camera_size_value().as_deref(), Some("1920x1080"));
        assert_eq!(draft.start_app_value().as_deref(), Some("com.example.app"));

        let draft = Draft {
            flex_display: true,
            ..Default::default()
        };
        assert!(draft.flex_display_effective());
        let draft = Draft {
            flex_display: true,
            read_only: true,
            ..Default::default()
        };
        assert!(
            !draft.flex_display_effective(),
            "scrcpy refuses --flex-display with --no-control"
        );
    }

    /// The session card reads the draft frozen at StartRequested, so edits
    /// made while running do not rewrite what the session started with.
    #[test]
    fn session_draft_freezes_at_start_requested() {
        let mut state = fixture();
        let key = DeviceKey("PX7DEMO01".into());
        state.draft.preset = Preset::Smooth;
        let now = Instant::now();
        state
            .request_start(&key, now)
            .expect("a start command for a ready device");
        state.draft.preset = Preset::HighQuality;
        let device = state.device(&key).expect("device");
        assert_eq!(
            device.session_draft.as_ref().map(|draft| draft.preset),
            Some(Preset::Smooth)
        );
    }

    /// A listing lands only for the selected device, and switching devices
    /// clears it: the next camera screen asks exactly once more.
    #[test]
    fn the_camera_catalog_follows_the_selected_device() {
        let mut state = fixture();
        let first = key();
        let second = DeviceKey("PX7DEMO01".into());

        assert!(state.cameras.needs_listing(&first));
        state.cameras.mark_requested(&first);
        assert!(!state.cameras.needs_listing(&first));
        assert!(state.cameras.needs_listing(&second));
        assert!(!state.cameras.listed, "no result yet");

        apply(
            &mut state,
            AppEvent::CamerasListed {
                key: first.clone(),
                cameras: vec![CameraOption {
                    id: 0,
                    facing: String::from("back"),
                    size: String::from("4096x3072"),
                }],
            },
        );
        assert!(state.cameras.listed);
        assert_eq!(state.cameras.device.as_ref(), Some(&first));
        assert_eq!(state.cameras.sizes(), ["4096x3072"]);

        // Switching devices resets the catalog; a late answer from the first
        // device is stale and cannot overwrite the new selection's list.
        apply(&mut state, AppEvent::Select(second.clone()));
        assert!(state.cameras.cameras.is_empty());
        assert!(!state.cameras.attempted);
        assert!(state.cameras.needs_listing(&second));
        apply(
            &mut state,
            AppEvent::CamerasListed {
                key: first,
                cameras: vec![CameraOption {
                    id: 1,
                    facing: String::from("front"),
                    size: String::from("1920x1080"),
                }],
            },
        );
        assert!(state.cameras.cameras.is_empty(), "stale listing dropped");
        assert!(state.cameras.needs_listing(&second));
    }

    /// A listed device that reports no camera still ends the wait: the view
    /// shows the preset note instead of asking again.
    #[test]
    fn an_empty_listing_is_an_answer() {
        let mut state = fixture();
        let device = key();
        state.cameras.mark_requested(&device);
        apply(
            &mut state,
            AppEvent::CamerasListed {
                key: device.clone(),
                cameras: Vec::new(),
            },
        );
        assert!(state.cameras.listed);
        assert!(state.cameras.cameras.is_empty());
        assert!(!state.cameras.needs_listing(&device));
    }

    /// Feedback is queued for the next frame and never grows without bound
    /// (scheme §3.4): a window that is not painting must not leak notices.
    #[test]
    fn screenshot_feedback_is_queued_and_capped() {
        let mut state = fixture();
        let device = key();
        apply(
            &mut state,
            AppEvent::ScreenshotSaved {
                key: device.clone(),
                path: String::from(r"C:\Users\me\Pictures\shot.png"),
            },
        );
        assert_eq!(
            state.notices,
            vec![Notice::ScreenshotSaved {
                path: String::from(r"C:\Users\me\Pictures\shot.png"),
            }]
        );

        apply(
            &mut state,
            AppEvent::ScreenshotFailed {
                key: device,
                message: String::from("adb: device offline"),
            },
        );
        assert!(matches!(
            state.notices.last(),
            Some(Notice::ScreenshotFailed { .. })
        ));

        for _ in 0..32 {
            apply(
                &mut state,
                AppEvent::ScreenshotFailed {
                    key: key(),
                    message: String::from("again"),
                },
            );
        }
        assert!(
            state.notices.len() <= 8,
            "the queue stays short, got {}",
            state.notices.len()
        );
    }

    /// A failed session is reported once, so a background device's failure is
    /// visible without watching the console.
    #[test]
    fn a_failed_session_queues_one_notice() {
        let now = Instant::now();
        let mut state = fixture();
        let idle = DeviceKey("PX7DEMO01".into());
        let generation = start(&mut state, &idle, now);
        apply(
            &mut state,
            AppEvent::StartFailed {
                key: idle.clone(),
                generation,
                message: String::from("server push failed"),
            },
        );
        assert_eq!(
            state.notices,
            vec![Notice::SessionFailed {
                key: idle,
                message: String::from("server push failed"),
            }]
        );
    }

    /// Every mode says what its start button launches.
    #[test]
    fn each_mode_has_its_own_start_label() {
        let labels: Vec<&str> = LaunchMode::ALL
            .iter()
            .map(|mode| mode.start_label(Locale::En))
            .collect();
        assert_eq!(labels.len(), 4);
        let unique: std::collections::BTreeSet<&str> = labels.iter().copied().collect();
        assert_eq!(unique.len(), 4, "labels must differ: {labels:?}");
        assert_eq!(LaunchMode::Mirror.start_label(Locale::ZhCn), "开始镜像");
        assert_eq!(LaunchMode::Otg.hint(Locale::En), None);
        assert!(LaunchMode::Camera.hint(Locale::En).is_some());
    }

    /// Presets bundle the picture only; audio keeps the user's choice.
    #[test]
    fn presets_only_change_the_picture() {
        let mut draft = Draft::default();
        draft.set_audio_quality(AudioMode::Opus64);

        draft.preset = Preset::Smooth;
        draft.apply_preset();
        assert_eq!(draft.max_size, MaxSize::P720);
        assert_eq!(draft.bitrate, Bitrate::Mbps4);
        assert_eq!(
            draft.audio,
            AudioMode::Opus64,
            "a preset must not touch audio"
        );

        draft.preset = Preset::HighQuality;
        draft.apply_preset();
        assert_eq!(draft.max_size, MaxSize::Native);
        assert_eq!(draft.bitrate, Bitrate::Mbps16);
        assert_eq!(draft.audio, AudioMode::Opus64);
    }

    /// Turning audio off and back on restores the chosen quality.
    #[test]
    fn audio_toggle_remembers_the_quality() {
        let mut draft = Draft::default();
        draft.set_audio_quality(AudioMode::Opus64);
        draft.set_audio_enabled(false);
        assert_eq!(draft.audio, AudioMode::Off);
        assert!(!draft.audio_enabled());
        draft.set_audio_enabled(true);
        assert_eq!(draft.audio, AudioMode::Opus64);
        assert!(draft.audio_enabled());
    }

    /// Recording flips on the requesting frame, like start/stop do; the
    /// supervisor's later event repeats the same value idempotently.
    #[test]
    fn recording_request_flips_optimistically() {
        let now = Instant::now();
        let mut state = fixture();
        let key = key();
        assert!(!state.device(&key).unwrap().is_recording());

        let command = state.request_recording(&key, now).expect("record command");
        match command {
            Command::SetRecording { on, .. } => assert!(on),
            other => panic!("expected SetRecording, got {other:?}"),
        }
        assert!(
            state.device(&key).unwrap().is_recording(),
            "the button must not wait out the recording restart"
        );
        assert!(
            state.notices.is_empty(),
            "the request itself is not the confirmation"
        );
    }

    /// The toggle restarts the session, so the device stays busy until the
    /// supervisor confirms the relaunch: a second click meanwhile is a no-op,
    /// the confirmation says so in a toast, and a confirmation that never
    /// comes goes stale instead of wedging the button.
    #[test]
    fn recording_toggle_waits_for_the_supervisor() {
        let now = Instant::now();
        let mut state = fixture();
        let key = key();
        let generation = state.device(&key).unwrap().generation;

        assert!(state.request_recording(&key, now).is_some());
        assert!(state.recording_pending(&key, now));
        assert!(state.request_recording(&key, now).is_none(), "second click");

        apply(
            &mut state,
            AppEvent::Recording {
                key: key.clone(),
                generation,
                on: true,
            },
        );
        assert!(!state.recording_pending(&key, now));
        assert!(matches!(
            state.notices.last(),
            Some(Notice::Message { danger: false, .. })
        ));

        // The session ending clears the wait too.
        assert!(state.request_recording(&key, now).is_some());
        apply(
            &mut state,
            AppEvent::Stopped {
                key: key.clone(),
                generation,
            },
        );
        assert!(!state.recording_pending(&key, now));

        let mut dropped = fixture();
        assert!(dropped.request_recording(&key, now).is_some());
        assert!(dropped.recording_pending(&key, now + Duration::from_secs(14)));
        assert!(
            !dropped.recording_pending(&key, now + Duration::from_secs(16)),
            "stale"
        );
        assert!(
            dropped
                .request_recording(&key, now + Duration::from_secs(16))
                .is_some()
        );
    }

    /// One screenshot at a time: a second click while the first capture runs
    /// would write a second file, and the button stays busy until an answer.
    #[test]
    fn screenshot_is_single_flight() {
        let now = Instant::now();
        let mut state = fixture();
        let key = key();
        assert!(state.request_screenshot(&key, now).is_some());
        assert!(state.screenshot_pending(&key, now));
        assert!(
            state.request_screenshot(&key, now).is_none(),
            "second click"
        );

        apply(
            &mut state,
            AppEvent::ScreenshotSaved {
                key: key.clone(),
                path: String::from("shot.png"),
            },
        );
        assert!(!state.screenshot_pending(&key, now));
        assert!(state.request_screenshot(&key, now).is_some());

        apply(
            &mut state,
            AppEvent::ScreenshotFailed {
                key: key.clone(),
                message: String::from("adb: device offline"),
            },
        );
        assert!(!state.screenshot_pending(&key, now));

        // A device that is not ready cannot be captured at all.
        let idle = DeviceKey("PX7DEMO01".into());
        if let Some(device) = state.device_mut(&idle) {
            device.health = Health::Unauthorized;
        }
        assert!(state.request_screenshot(&idle, now).is_none());

        // An answer that never comes goes stale.
        assert!(state.request_screenshot(&key, now).is_some());
        assert!(!state.screenshot_pending(&key, now + Duration::from_secs(16)));
    }

    /// A failed session has nothing left to stop, so it can be dismissed
    /// instead of staying red until the next start.
    #[test]
    fn a_failed_session_can_be_dismissed() {
        let now = Instant::now();
        let mut state = fixture();
        let key = DeviceKey("PX7DEMO01".into());
        let generation = start(&mut state, &key, now);
        apply(
            &mut state,
            AppEvent::StartFailed {
                key: key.clone(),
                generation,
                message: String::from("server push failed"),
            },
        );
        assert_eq!(state.device(&key).unwrap().status(), DeviceStatus::Failed);
        assert!(state.dismiss_failure(&key));
        assert_eq!(state.device(&key).unwrap().status(), DeviceStatus::Ready);
        assert!(!state.dismiss_failure(&key), "nothing left to dismiss");
        assert!(!state.dismiss_failure(&DeviceKey("nope".into())));
    }

    /// Resetting the launch settings keeps the recording folder, which
    /// Settings owns, and disarms its own confirmation.
    #[test]
    fn reset_draft_keeps_the_recording_folder() {
        let mut state = fixture();
        state.draft.preset = Preset::Smooth;
        state.draft.turn_screen_off = true;
        state.draft.record = true;
        state.reset_confirm = true;

        state.reset_draft();

        let expected = Draft {
            record_path: state.settings.record_dir.clone(),
            ..Draft::default()
        };
        assert_eq!(state.draft, expected);
        assert!(!state.reset_confirm);
    }

    /// The adb restart has no other visible effect, so its outcome is queued
    /// as a toast: the log alone is invisible with the console folded away.
    #[test]
    fn adb_restart_outcome_is_queued_as_a_notice() {
        let mut state = fixture();
        apply(
            &mut state,
            AppEvent::AdbRestarted {
                ok: true,
                detail: String::new(),
            },
        );
        assert!(matches!(
            state.notices.last(),
            Some(Notice::Message { danger: false, .. })
        ));

        apply(
            &mut state,
            AppEvent::AdbRestarted {
                ok: false,
                detail: String::from("kill-server: exit 1"),
            },
        );
        assert!(matches!(
            state.notices.last(),
            Some(Notice::Message {
                danger: true,
                description,
                ..
            }) if description == "kill-server: exit 1"
        ));
    }

    /// The console starts folded away: on a short window an open log pane
    /// pushes the launch settings off the first screen, and a first run has
    /// nothing to show in it.
    #[test]
    fn the_console_starts_collapsed() {
        assert!(!DeskState::blank().console_open);
        assert!(!fixture().console_open);
    }

    /// One refresh and one update check at a time; both lanes free up when
    /// their answer lands (and a refresh nobody answers goes stale).
    #[test]
    fn refresh_and_update_check_are_single_flight() {
        let now = Instant::now();
        let mut state = fixture();
        assert!(state.request_refresh(now).is_some());
        assert!(state.request_refresh(now).is_none(), "second refresh");
        assert!(state.refresh_in_flight(now));
        apply(&mut state, AppEvent::DeviceSnapshot(Vec::new()));
        assert!(
            !state.refresh_in_flight(now),
            "a snapshot lands the refresh"
        );

        assert!(state.request_refresh(now).is_some());
        assert!(
            !state.refresh_in_flight(now + Duration::from_secs(4)),
            "stale"
        );

        assert!(state.request_update_check().is_some());
        assert!(state.request_update_check().is_none(), "second check");
        apply(
            &mut state,
            AppEvent::UpdateChecked(UpdateStatus::UpToDate {
                version: String::from("0.1.0"),
            }),
        );
        assert!(!state.update_checking);
        assert!(state.request_update_check().is_some());
    }

    /// Restarting the shared adb server needs a second click while
    /// sessions run; with nothing running it fires immediately.
    #[test]
    fn restart_adb_needs_confirmation_while_sessions_run() {
        let mut state = fixture();
        assert_eq!(state.running_count(), 1);
        assert!(state.request_restart_adb().is_none(), "first click arms");
        assert!(state.restart_adb_confirm);
        let command = state.request_restart_adb().expect("confirmed restart");
        assert!(matches!(command, Command::RestartAdb));
        assert!(!state.restart_adb_confirm);

        let idle = Device::new(
            "IDLE1",
            "Idle Phone",
            "Example",
            "Android 14",
            Connection::Usb,
        );
        let mut quiet = DeskState::blank();
        apply(&mut quiet, AppEvent::Devices(vec![idle]));
        assert_eq!(quiet.running_count(), 0);
        assert!(
            matches!(quiet.request_restart_adb(), Some(Command::RestartAdb)),
            "no sessions, no confirmation needed"
        );
    }

    /// Download progress rides the status bar until the tools say ready.
    #[test]
    fn download_progress_shows_until_tools_ready() {
        let mut state = DeskState::blank();
        apply(
            &mut state,
            AppEvent::DownloadProgress {
                text: String::from("downloading scrcpy.zip: 5 MB"),
            },
        );
        assert!(state.tools_download.is_some());
        apply(
            &mut state,
            AppEvent::Tools(ToolStatus {
                scrcpy: String::from("not found"),
                adb: String::from("37.0.1"),
                ready: false,
                adb_running: true,
            }),
        );
        assert!(state.tools_download.is_some(), "not ready yet");
        apply(
            &mut state,
            AppEvent::Tools(ToolStatus {
                scrcpy: String::from("5.0.1"),
                adb: String::from("37.0.1"),
                ready: true,
                adb_running: true,
            }),
        );
        assert_eq!(state.tools_download, None);
    }

    /// Forget keeps the removed entry so the toast's Undo can restore it
    /// exactly, auto-reconnect switch included.
    #[test]
    fn forget_keeps_an_undo_copy() {
        let mut state = fixture();
        let endpoint = state.wireless[0].endpoint.clone();
        state.forget_wireless(&endpoint);
        assert!(state.wireless.iter().all(|s| s.endpoint != endpoint));
        assert_eq!(state.last_forgotten.as_ref().unwrap().endpoint, endpoint);

        assert!(state.restore_forgotten_wireless());
        assert!(state.wireless.iter().any(|s| s.endpoint == endpoint));
        assert!(!state.restore_forgotten_wireless(), "nothing left to undo");
    }

    /// A pairing that finishes behind a closed dialog queues the toast;
    /// one that finishes in front of the user does not double-report.
    #[test]
    fn pairing_finish_toasts_only_when_the_dialog_is_closed() {
        let mut state = DeskState::blank();
        state.pairing.endpoint = String::from("192.168.1.42:37123");
        state.pairing.code.input_mut().push_str("123456");
        assert!(state.pairing.submit().is_some());
        apply(
            &mut state,
            AppEvent::PairFinished {
                endpoint: String::from("192.168.1.42:37123"),
                status: PairStatus::WrongCode,
                message: String::new(),
            },
        );
        assert!(
            state
                .notices
                .iter()
                .any(|n| matches!(n, Notice::PairingFinished { .. })),
            "closed dialog: the result must toast"
        );
        state.notices.clear();

        state.pairing_dialog_open = true;
        state.pairing.code.input_mut().push_str("123456");
        assert!(state.pairing.submit().is_some());
        apply(
            &mut state,
            AppEvent::PairFinished {
                endpoint: String::from("192.168.1.42:37123"),
                status: PairStatus::WrongCode,
                message: String::new(),
            },
        );
        assert!(
            state
                .notices
                .iter()
                .all(|n| !matches!(n, Notice::PairingFinished { .. })),
            "open dialog: the result line already says it"
        );
    }

    /// A manual connect saves the endpoint so the rail and the reconnect loop
    /// own it; an invalid address changes nothing.
    #[test]
    fn manual_connect_saves_the_endpoint() {
        let mut state = fixture();
        assert!(state.request_manual_connect("adb connect -s x").is_none());
        assert_eq!(
            state.wireless.len(),
            1,
            "an invalid address must not be saved"
        );

        let command = state
            .request_manual_connect("192.168.1.9:40000")
            .expect("a manual connect command");
        assert!(matches!(command, Command::WirelessConnect { .. }));
        assert!(
            state
                .wireless
                .iter()
                .any(|saved| saved.endpoint == "192.168.1.9:40000"),
            "the endpoint is saved for the reconnect loop"
        );
        assert_eq!(
            state.wireless_links.get("192.168.1.9:40000"),
            Some(&WirelessLink::Connecting)
        );

        let command = state
            .request_manual_connect("192.168.1.9:40000")
            .expect("connecting again is a command, not a second row");
        assert!(matches!(command, Command::WirelessConnect { .. }));
        assert_eq!(
            state
                .wireless
                .iter()
                .filter(|saved| saved.endpoint == "192.168.1.9:40000")
                .count(),
            1
        );
    }

    /// Disconnect keeps the saved endpoint; forget also clears a pending
    /// confirmation.
    #[test]
    fn disconnect_keeps_the_endpoint_and_forget_clears_confirmation() {
        let mut state = fixture();
        let endpoint = state.wireless[0].endpoint.clone();

        let command = state
            .request_wireless_disconnect(&endpoint)
            .expect("a disconnect command");
        assert!(matches!(command, Command::WirelessDisconnect { .. }));
        assert!(
            state
                .wireless
                .iter()
                .any(|saved| saved.endpoint == endpoint)
        );
        assert_eq!(
            state.wireless_links.get(&endpoint),
            Some(&WirelessLink::Disconnected)
        );

        state.forget_confirm = Some(endpoint.clone());
        state.forget_wireless(&endpoint);
        assert_eq!(state.forget_confirm, None);
        assert!(
            state
                .wireless
                .iter()
                .all(|saved| saved.endpoint != endpoint)
        );
    }

    /// Clearing the console empties it without renumbering nothing: new lines
    /// keep the sequence the reducer hands out.
    #[test]
    fn clearing_the_console_empties_it() {
        let mut state = fixture();
        assert!(!state.logs.is_empty());
        state.clear_logs();
        assert!(state.logs.is_empty());
        assert!(state.visible_logs().is_empty());
    }
}
