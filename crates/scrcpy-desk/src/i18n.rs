//! Localized copy: Fluent catalogs under `locales/`, installed through CPUI
//! (`cpui::i18n`, scheme §4.6).
//!
//! `locales/en-US/app.ftl` is the source language; `zh-CN`, `zh-TW`, `ja` and
//! `ko` are its translations. Every variable-free [`Msg`] is one message id
//! from `id`, and every catalog must carry exactly those ids: the unit tests
//! compare the files with [`Msg::ALL`] line by line.
//!
//! ## Why there is still a table behind `t`
//!
//! The public API is `t(locale, msg)`: views pass the persisted [`Locale`]
//! explicitly instead of reading CPUI's process-global language. CPUI 0.2 can
//! format a message only in that global current language, so the catalogs are
//! installed one language at a time to format every message in exactly that
//! language, the resulting text is kept for the process lifetime, and the
//! complete catalog is installed last for `cpui::t!` and the framework's own
//! text. After that, no fixed copy lives in Rust: only the count and reconnect
//! helpers below still format text, because they take a count.
//!
//! Messages with variables or plural branches stay in code (`devices_count`,
//! `sessions_count`, `wireless_reconnecting`): they must be formatted in
//! the caller's locale, which the current-language-only API cannot do. When
//! those move to Fluent, they need a CPUI API that formats a message in a
//! given language (or the app must follow the global language).

use std::sync::OnceLock;

use cpui::i18n::{Message, Translations};

/// The locales the app ships: English, Simplified and Traditional Chinese,
/// Japanese and Korean (scheme §4.6 Phase 2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Locale {
    #[default]
    En,
    ZhCn,
    ZhTw,
    Ja,
    Ko,
}

impl Locale {
    /// Every locale, in display order for the Settings select. The per-locale
    /// tables are indexed by `locale as usize`, so this array must stay in
    /// discriminant order (a test checks it).
    pub const ALL: [(Locale, &'static str); Locale::COUNT] = [
        (Locale::En, "English"),
        (Locale::ZhCn, "简体中文"),
        (Locale::ZhTw, "繁體中文"),
        (Locale::Ja, "日本語"),
        (Locale::Ko, "한국어"),
    ];

    /// Number of locales; the per-locale lookup tables have this many slots.
    pub const COUNT: usize = 5;

    /// The BCP 47 tag written to `config.toml`.
    pub fn tag(self) -> &'static str {
        match self {
            Locale::En => "en",
            Locale::ZhCn => "zh-CN",
            Locale::ZhTw => "zh-TW",
            Locale::Ja => "ja",
            Locale::Ko => "ko",
        }
    }

    /// Parses a persisted or system tag; unknown languages fall back to
    /// English. `zh` without a script or region is Simplified, as before;
    /// `Hant`, `TW`, `HK` and `MO` select Traditional Chinese.
    pub fn from_tag(tag: &str) -> Locale {
        // Drop a POSIX encoding (`.UTF-8`) or modifier (`@euro`) first.
        let tag = tag.split(['.', '@']).next().unwrap_or_default();
        let mut parts = tag.split(['-', '_']).map(str::to_ascii_lowercase);
        match parts.next().unwrap_or_default().as_str() {
            "en" => Locale::En,
            "ja" => Locale::Ja,
            "ko" => Locale::Ko,
            "zh" => {
                let mut traditional = false;
                for part in parts {
                    match part.as_str() {
                        "hans" => return Locale::ZhCn,
                        "hant" | "tw" | "hk" | "mo" => traditional = true,
                        _ => {}
                    }
                }
                if traditional {
                    Locale::ZhTw
                } else {
                    Locale::ZhCn
                }
            }
            _ => Locale::En,
        }
    }
}

/// Every string the skeleton shows. Grouped by surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    // Window chrome and routes.
    AppName,
    AddDevice,
    Settings,
    Diagnostics,
    Devices,
    RefreshDevices,
    SearchDevices,
    Wireless,
    PairDevice,
    AutoReconnect,
    // Wireless pairing and saved endpoints (scheme §3.4).
    PairDialogTitle,
    PairHint,
    PairEndpoint,
    PairCode,
    PairCodeHint,
    Pair,
    PairCancel,
    PairClose,
    PairBusy,
    PairPrefill,
    PairResultPaired,
    PairResultWrongCode,
    PairResultUnreachable,
    PairResultTimedOut,
    PairResultAwaitingCode,
    PairResultAdbUnavailable,
    PairResultFailed,
    PairResultUnknown,
    PairActionEnterCodeAgain,
    PairActionCheckNetwork,
    PairActionRestartAdb,
    PairActionRetry,
    PairActionOpenLogs,
    PairFindingPort,
    PairNoPort,
    WirelessConnected,
    WirelessConnecting,
    WirelessDisconnected,
    WirelessForget,
    WirelessEmpty,
    // Device list and the empty state.
    NoDevices,
    NoDevicesHint,
    SelectDevice,
    SelectDeviceHint,
    // Device status.
    StatusRunning,
    StatusStarting,
    StatusStopping,
    StatusReady,
    StatusUnauthorized,
    StatusOffline,
    StatusFailed,
    // Device page.
    Session,
    SessionConfig,
    SessionAudio,
    SessionBehavior,
    SessionWindow,
    SessionWindowStandalone,
    CopyCommand,
    RestartApply,
    Stop,
    Start,
    Record,
    StopRecording,
    Screenshot,
    More,
    LaunchSettings,
    Preset,
    MaxSize,
    FrameRate,
    BitRate,
    Codec,
    Audio,
    KeepAwake,
    TurnScreenOff,
    ReadOnly,
    AlwaysOnTop,
    Fullscreen,
    RecordTo,
    ChoosePath,
    NoBehaviorOptions,
    // Preset, size and audio option labels.
    PresetDefault,
    PresetSmooth,
    PresetHighQuality,
    PresetCustom,
    SizeNative,
    AudioOn,
    AudioOff,
    // Console.
    Console,
    AllLevels,
    Follow,
    Copy,
    OpenLogDirectory,
    SearchLogs,
    ConsoleEmpty,
    // Status bar and Diagnostics.
    ToolsReady,
    ToolsMissing,
    BackgroundTasks,
    Version,
    AdbStatus,
    AdbRunning,
    Backend,
    CopyReport,
    RestartAdb,
    DiagnosticsHint,
    // Settings.
    Appearance,
    AppearanceSystem,
    AppearanceLight,
    AppearanceDark,
    Language,
    ToolPaths,
    ScrcpyPath,
    AdbPath,
    Browse,
    RecordDir,
    SettingsHint,
    I18nTodo,
    // System integration (scheme §4.4).
    SystemIntegration,
    CloseBehavior,
    CloseBehaviorQuit,
    CloseBehaviorTray,
    GlobalHotkey,
    GlobalHotkeyHint,
    TrayShow,
    TrayStopAll,
    TrayQuit,
    // Session modes and their options (scheme §6 Phase 3).
    SessionMode,
    ModeMirror,
    ModeCamera,
    ModeVirtualDisplay,
    ModeOtg,
    CameraFacing,
    CameraSize,
    CameraId,
    CameraIdHint,
    CameraHighSpeed,
    FacingDefault,
    FacingBack,
    FacingFront,
    FacingExternal,
    DisplaySize,
    FlexDisplay,
    StartApp,
    StartAppHint,
    SystemDecorations,
    SizeAuto,
    OtgWarning,
    CameraDetected,
    CameraNone,
    FlexNeedsControl,
    CameraTorch,
    CameraZoom,
    CheckUpdate,
    UpdateAvailable,
    UpdateUpToDate,
    UpdateUnavailable,
    // What each session mode launches: the start button's label.
    StartCamera,
    StartVirtualDisplay,
    StartOtg,
    ModeMirrorHint,
    ModeCameraHint,
    ModeVirtualDisplayHint,
    // Why a device cannot start yet, and the next step.
    StatusActionAuthorize,
    StatusActionReconnect,
    Retry,
    ToolsMissingHint,
    OpenSettings,
    // One-shot feedback (toasts).
    ToastCommandCopied,
    ToastReportCopied,
    ToastScreenshotSaved,
    ToastScreenshotFailed,
    ToastRestarting,
    OpenFolder,
    // Labels added for the device rail, empty state and form groups.
    Serial,
    Picture,
    AudioQuality,
    Recording,
    NextStartHint,
    ViewLogs,
    ClearLogs,
    ConsoleNoLogs,
    ToastLogCopied,
    ToastConnecting,
    Connect,
    Disconnect,
    ForgetConfirm,
    ManualConnect,
    ManualConnectHint,
    ConnectAddress,
    EmptyStepUsbDebug,
    EmptyStepAuthorize,
    EmptyStepStart,
    StartInfo,
    NextStep,
    // Audit fixes: honest states for filtered lists, busy checks, armed
    // confirmations and one-shot feedback the log used to swallow.
    NoMatchingDevices,
    CheckingUpdate,
    UpdateNotConfigured,
    UpdateFetchFailed,
    ConfirmRestartAdb,
    CloseStopsSessions,
    RecenterFailed,
    NoSessionsRunning,
    PairBusyCloseHint,
    RecordDirSyncHint,
    RediscoverTools,
    DownloadingTools,
    WirelessForgotten,
    // UX audit: honest busy states, reasons for disabled controls, one place
    // per hint, and one-shot feedback the log used to swallow.
    RecordingRestarting,
    RecordRestartsHint,
    RecordNeedsSession,
    RecordOtgNone,
    ScreenshotNeedsReady,
    ScreenshotNeedsTools,
    ToastRecordingStarted,
    ToastRecordingStopped,
    CopySessionCommand,
    RestartApplyHint,
    CameraAdvanced,
    Dismiss,
    ResetDefaults,
    ConfirmResetDefaults,
    QuitConfirmTitle,
    QuitConfirmStop,
    ToastSaveFailed,
    ToastAdbRestarted,
    ToastAdbRestartFailed,
    ToastRecentered,
    ToolPathsApplyHint,
    SettingsTopBarHint,
    Undo,
}

impl Msg {
    /// One entry per variant: the per-locale tables are indexed by `as usize`.
    pub const COUNT: usize = 229;

    /// Every variant, in declaration order. `t` indexes the table with
    /// `msg as usize`, and a test keeps this array aligned with the
    /// discriminants (and therefore with the catalog line order).
    pub const ALL: [Msg; Msg::COUNT] = [
        Msg::AppName,
        Msg::AddDevice,
        Msg::Settings,
        Msg::Diagnostics,
        Msg::Devices,
        Msg::RefreshDevices,
        Msg::SearchDevices,
        Msg::Wireless,
        Msg::PairDevice,
        Msg::AutoReconnect,
        Msg::PairDialogTitle,
        Msg::PairHint,
        Msg::PairEndpoint,
        Msg::PairCode,
        Msg::PairCodeHint,
        Msg::Pair,
        Msg::PairCancel,
        Msg::PairClose,
        Msg::PairBusy,
        Msg::PairPrefill,
        Msg::PairResultPaired,
        Msg::PairResultWrongCode,
        Msg::PairResultUnreachable,
        Msg::PairResultTimedOut,
        Msg::PairResultAwaitingCode,
        Msg::PairResultAdbUnavailable,
        Msg::PairResultFailed,
        Msg::PairResultUnknown,
        Msg::PairActionEnterCodeAgain,
        Msg::PairActionCheckNetwork,
        Msg::PairActionRestartAdb,
        Msg::PairActionRetry,
        Msg::PairActionOpenLogs,
        Msg::PairFindingPort,
        Msg::PairNoPort,
        Msg::WirelessConnected,
        Msg::WirelessConnecting,
        Msg::WirelessDisconnected,
        Msg::WirelessForget,
        Msg::WirelessEmpty,
        Msg::NoDevices,
        Msg::NoDevicesHint,
        Msg::SelectDevice,
        Msg::SelectDeviceHint,
        Msg::StatusRunning,
        Msg::StatusStarting,
        Msg::StatusStopping,
        Msg::StatusReady,
        Msg::StatusUnauthorized,
        Msg::StatusOffline,
        Msg::StatusFailed,
        Msg::Session,
        Msg::SessionConfig,
        Msg::SessionAudio,
        Msg::SessionBehavior,
        Msg::SessionWindow,
        Msg::SessionWindowStandalone,
        Msg::CopyCommand,
        Msg::RestartApply,
        Msg::Stop,
        Msg::Start,
        Msg::Record,
        Msg::StopRecording,
        Msg::Screenshot,
        Msg::More,
        Msg::LaunchSettings,
        Msg::Preset,
        Msg::MaxSize,
        Msg::FrameRate,
        Msg::BitRate,
        Msg::Codec,
        Msg::Audio,
        Msg::KeepAwake,
        Msg::TurnScreenOff,
        Msg::ReadOnly,
        Msg::AlwaysOnTop,
        Msg::Fullscreen,
        Msg::RecordTo,
        Msg::ChoosePath,
        Msg::NoBehaviorOptions,
        Msg::PresetDefault,
        Msg::PresetSmooth,
        Msg::PresetHighQuality,
        Msg::PresetCustom,
        Msg::SizeNative,
        Msg::AudioOn,
        Msg::AudioOff,
        Msg::Console,
        Msg::AllLevels,
        Msg::Follow,
        Msg::Copy,
        Msg::OpenLogDirectory,
        Msg::SearchLogs,
        Msg::ConsoleEmpty,
        Msg::ToolsReady,
        Msg::ToolsMissing,
        Msg::BackgroundTasks,
        Msg::Version,
        Msg::AdbStatus,
        Msg::AdbRunning,
        Msg::Backend,
        Msg::CopyReport,
        Msg::RestartAdb,
        Msg::DiagnosticsHint,
        Msg::Appearance,
        Msg::AppearanceSystem,
        Msg::AppearanceLight,
        Msg::AppearanceDark,
        Msg::Language,
        Msg::ToolPaths,
        Msg::ScrcpyPath,
        Msg::AdbPath,
        Msg::Browse,
        Msg::RecordDir,
        Msg::SettingsHint,
        Msg::I18nTodo,
        Msg::SystemIntegration,
        Msg::CloseBehavior,
        Msg::CloseBehaviorQuit,
        Msg::CloseBehaviorTray,
        Msg::GlobalHotkey,
        Msg::GlobalHotkeyHint,
        Msg::TrayShow,
        Msg::TrayStopAll,
        Msg::TrayQuit,
        Msg::SessionMode,
        Msg::ModeMirror,
        Msg::ModeCamera,
        Msg::ModeVirtualDisplay,
        Msg::ModeOtg,
        Msg::CameraFacing,
        Msg::CameraSize,
        Msg::CameraId,
        Msg::CameraIdHint,
        Msg::CameraHighSpeed,
        Msg::FacingDefault,
        Msg::FacingBack,
        Msg::FacingFront,
        Msg::FacingExternal,
        Msg::DisplaySize,
        Msg::FlexDisplay,
        Msg::StartApp,
        Msg::StartAppHint,
        Msg::SystemDecorations,
        Msg::SizeAuto,
        Msg::OtgWarning,
        Msg::CameraDetected,
        Msg::CameraNone,
        Msg::FlexNeedsControl,
        Msg::CameraTorch,
        Msg::CameraZoom,
        Msg::CheckUpdate,
        Msg::UpdateAvailable,
        Msg::UpdateUpToDate,
        Msg::UpdateUnavailable,
        Msg::StartCamera,
        Msg::StartVirtualDisplay,
        Msg::StartOtg,
        Msg::ModeMirrorHint,
        Msg::ModeCameraHint,
        Msg::ModeVirtualDisplayHint,
        Msg::StatusActionAuthorize,
        Msg::StatusActionReconnect,
        Msg::Retry,
        Msg::ToolsMissingHint,
        Msg::OpenSettings,
        Msg::ToastCommandCopied,
        Msg::ToastReportCopied,
        Msg::ToastScreenshotSaved,
        Msg::ToastScreenshotFailed,
        Msg::ToastRestarting,
        Msg::OpenFolder,
        Msg::Serial,
        Msg::Picture,
        Msg::AudioQuality,
        Msg::Recording,
        Msg::NextStartHint,
        Msg::ViewLogs,
        Msg::ClearLogs,
        Msg::ConsoleNoLogs,
        Msg::ToastLogCopied,
        Msg::ToastConnecting,
        Msg::Connect,
        Msg::Disconnect,
        Msg::ForgetConfirm,
        Msg::ManualConnect,
        Msg::ManualConnectHint,
        Msg::ConnectAddress,
        Msg::EmptyStepUsbDebug,
        Msg::EmptyStepAuthorize,
        Msg::EmptyStepStart,
        Msg::StartInfo,
        Msg::NextStep,
        Msg::NoMatchingDevices,
        Msg::CheckingUpdate,
        Msg::UpdateNotConfigured,
        Msg::UpdateFetchFailed,
        Msg::ConfirmRestartAdb,
        Msg::CloseStopsSessions,
        Msg::RecenterFailed,
        Msg::NoSessionsRunning,
        Msg::PairBusyCloseHint,
        Msg::RecordDirSyncHint,
        Msg::RediscoverTools,
        Msg::DownloadingTools,
        Msg::WirelessForgotten,
        Msg::RecordingRestarting,
        Msg::RecordRestartsHint,
        Msg::RecordNeedsSession,
        Msg::RecordOtgNone,
        Msg::ScreenshotNeedsReady,
        Msg::ScreenshotNeedsTools,
        Msg::ToastRecordingStarted,
        Msg::ToastRecordingStopped,
        Msg::CopySessionCommand,
        Msg::RestartApplyHint,
        Msg::CameraAdvanced,
        Msg::Dismiss,
        Msg::ResetDefaults,
        Msg::ConfirmResetDefaults,
        Msg::QuitConfirmTitle,
        Msg::QuitConfirmStop,
        Msg::ToastSaveFailed,
        Msg::ToastAdbRestarted,
        Msg::ToastAdbRestartFailed,
        Msg::ToastRecentered,
        Msg::ToolPathsApplyHint,
        Msg::SettingsTopBarHint,
        Msg::Undo,
    ];
}

/// Looks up `msg` in `locale`.
///
/// The first call installs the Fluent catalogs (see [`install`]). A missing or
/// empty entry falls back to the English text, then to the variant name; the
/// unit tests keep both fallbacks unreachable.
pub fn t(locale: Locale, msg: Msg) -> &'static str {
    let tables = tables();
    let index = msg as usize;
    debug_assert_eq!(Msg::ALL.get(index), Some(&msg), "Msg::ALL misses {msg:?}");
    debug_assert_eq!(
        Locale::ALL.get(locale as usize).map(|(known, _)| *known),
        Some(locale),
        "Locale::ALL misses {locale:?}"
    );
    tables
        .locale(locale)
        .get(index)
        .copied()
        .filter(|text| !text.is_empty())
        .or_else(|| {
            tables
                .locale(Locale::En)
                .get(index)
                .copied()
                .filter(|text| !text.is_empty())
        })
        .unwrap_or_else(|| debug_name(msg))
}

/// Installs the Fluent catalogs and fills the lookup tables, once per process.
///
/// [`t`] does the same on first use; `main` calls this before the first frame
/// so the process-global language is settled while no window exists yet.
pub fn install() {
    let _ = tables();
}

/// "2 devices" / "2 台设备" / "2 台裝置" / "2 台のデバイス" / "기기 2개".
pub fn devices_count(locale: Locale, count: usize) -> String {
    match locale {
        Locale::En => match count {
            1 => String::from("1 device"),
            _ => format!("{count} devices"),
        },
        Locale::ZhCn => format!("{count} 台设备"),
        Locale::ZhTw => format!("{count} 台裝置"),
        Locale::Ja => format!("{count} 台のデバイス"),
        Locale::Ko => format!("기기 {count}개"),
    }
}

/// "1 session" / "1 个会话" / "1 個工作階段" / "1 個のセッション" / "세션 1개".
pub fn sessions_count(locale: Locale, count: usize) -> String {
    match locale {
        Locale::En => match count {
            1 => String::from("1 session"),
            _ => format!("{count} sessions"),
        },
        Locale::ZhCn => format!("{count} 个会话"),
        Locale::ZhTw => format!("{count} 個工作階段"),
        Locale::Ja => format!("{count} 個のセッション"),
        Locale::Ko => format!("세션 {count}개"),
    }
}

/// "Records to D:\\captures\\clip.mkv" and its translations: the record path
/// already names a file, so it is used as typed.
pub fn record_file_kept(locale: Locale, path: &str) -> String {
    match locale {
        Locale::En => format!("Records to {path}"),
        Locale::ZhCn => format!("录制到 {path}"),
        Locale::ZhTw => format!("錄製到 {path}"),
        Locale::Ja => format!("{path} に録画します"),
        Locale::Ko => format!("{path}에 녹화합니다"),
    }
}

/// "A folder gets scrcpy_<serial>_<time>.mkv" and its translations: the record
/// path is a folder, so the supervisor names the file.
pub fn record_file_generated(locale: Locale, serial: &str) -> String {
    match locale {
        Locale::En => format!("A folder gets scrcpy_{serial}_<time>.mkv"),
        Locale::ZhCn => format!("文件夹会生成 scrcpy_{serial}_<时间>.mkv"),
        Locale::ZhTw => format!("資料夾會產生 scrcpy_{serial}_<時間>.mkv"),
        Locale::Ja => format!("フォルダーの場合は scrcpy_{serial}_<時刻>.mkv が作られます"),
        Locale::Ko => format!("폴더에는 scrcpy_{serial}_<시각>.mkv 파일이 만들어집니다"),
    }
}

/// "Reconnecting (3/5)" and its translations, for the sidebar row.
pub fn wireless_reconnecting(locale: Locale, attempt: u8, max: u8) -> String {
    match locale {
        Locale::En => format!("Reconnecting ({attempt}/{max})"),
        Locale::ZhCn => format!("重连中 ({attempt}/{max})"),
        Locale::ZhTw => format!("重新連線中 ({attempt}/{max})"),
        Locale::Ja => format!("再接続中 ({attempt}/{max})"),
        Locale::Ko => format!("다시 연결 중 ({attempt}/{max})"),
    }
}

// -- Catalogs ----------------------------------------------------------------
//
// The catalogs are embedded, so a release build ships them and a test build
// reads the same text. `en-US` is the source language; `zh-CN`, `zh-TW`, `ja`
// and `ko` are translations (scheme §4.6).

/// Source language.
const EN_FTL: &str = include_str!("../locales/en-US/app.ftl");
/// Simplified Chinese, reviewed by hand.
const ZH_CN_FTL: &str = include_str!("../locales/zh-CN/app.ftl");
/// Traditional Chinese, converted from zh-CN with Taiwan terms.
const ZH_TW_FTL: &str = include_str!("../locales/zh-TW/app.ftl");
/// Japanese.
const JA_FTL: &str = include_str!("../locales/ja/app.ftl");
/// Korean.
const KO_FTL: &str = include_str!("../locales/ko/app.ftl");

/// The app's catalogs, source language first.
fn translations() -> Translations {
    Translations::new()
        .add("en-US", EN_FTL)
        .add("zh-CN", ZH_CN_FTL)
        .add("zh-TW", ZH_TW_FTL)
        .add("ja", JA_FTL)
        .add("ko", KO_FTL)
}

/// The catalog tag of a locale. Not [`Locale::tag`], which is the persisted
/// config value ("en") rather than the Fluent language ("en-US").
fn catalog_tag(locale: Locale) -> &'static str {
    match locale {
        Locale::En => "en-US",
        Locale::ZhCn => "zh-CN",
        Locale::ZhTw => "zh-TW",
        Locale::Ja => "ja",
        Locale::Ko => "ko",
    }
}

fn catalog_source(locale: Locale) -> &'static str {
    match locale {
        Locale::En => EN_FTL,
        Locale::ZhCn => ZH_CN_FTL,
        Locale::ZhTw => ZH_TW_FTL,
        Locale::Ja => JA_FTL,
        Locale::Ko => KO_FTL,
    }
}

/// Every message in every locale, indexed by `msg as usize` and then by
/// `locale as usize`: one array slot per [`Locale`], so no lookup structure is
/// needed and [`t`] reads a word.
struct Tables {
    locales: [Vec<&'static str>; Locale::COUNT],
}

impl Tables {
    fn locale(&self, locale: Locale) -> &[&'static str] {
        &self.locales[locale as usize]
    }
}

static TABLES: OnceLock<Tables> = OnceLock::new();

/// The per-locale text, installing the catalogs on first use.
///
/// CPUI 0.2 formats a message only in the process-global current language, so
/// each catalog is installed alone to format every message in exactly that
/// language, and the complete catalog is installed last: it is the one
/// `cpui::t!` and the framework's own text read, and installing it chooses the
/// user's preferred language as usual.
fn tables() -> &'static Tables {
    TABLES.get_or_init(|| {
        let locales = std::array::from_fn(|index| format_all(Locale::ALL[index].0));
        translations().install();
        Tables { locales }
    })
}

/// Formats every message while `locale` is the only installed language, so no
/// lookup can fall back to another language.
fn format_all(locale: Locale) -> Vec<&'static str> {
    Translations::new()
        .add(catalog_tag(locale), catalog_source(locale))
        .install();
    Msg::ALL
        .iter()
        .map(|msg| leak(Message::new(id(*msg)).to_string()))
        .collect()
}

/// One string per message per language: bounded by the catalog size, and [`t`]
/// hands it out as `&'static str` without allocating per frame.
fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// The Fluent message id of `msg`; the catalog files carry exactly these ids.
fn id(msg: Msg) -> &'static str {
    match msg {
        Msg::AppName => "app-name",
        Msg::AddDevice => "add-device",
        Msg::Settings => "settings",
        Msg::Diagnostics => "diagnostics",
        Msg::Devices => "devices",
        Msg::RefreshDevices => "refresh-devices",
        Msg::SearchDevices => "search-devices",
        Msg::Wireless => "wireless",
        Msg::PairDevice => "pair-device",
        Msg::AutoReconnect => "auto-reconnect",
        Msg::PairDialogTitle => "pair-dialog-title",
        Msg::PairHint => "pair-hint",
        Msg::PairEndpoint => "pair-endpoint",
        Msg::PairCode => "pair-code",
        Msg::PairCodeHint => "pair-code-hint",
        Msg::Pair => "pair",
        Msg::PairCancel => "pair-cancel",
        Msg::PairClose => "pair-close",
        Msg::PairBusy => "pair-busy",
        Msg::PairPrefill => "pair-prefill",
        Msg::PairResultPaired => "pair-result-paired",
        Msg::PairResultWrongCode => "pair-result-wrong-code",
        Msg::PairResultUnreachable => "pair-result-unreachable",
        Msg::PairResultTimedOut => "pair-result-timed-out",
        Msg::PairResultAwaitingCode => "pair-result-awaiting-code",
        Msg::PairResultAdbUnavailable => "pair-result-adb-unavailable",
        Msg::PairResultFailed => "pair-result-failed",
        Msg::PairResultUnknown => "pair-result-unknown",
        Msg::PairActionEnterCodeAgain => "pair-action-enter-code-again",
        Msg::PairActionCheckNetwork => "pair-action-check-network",
        Msg::PairActionRestartAdb => "pair-action-restart-adb",
        Msg::PairActionRetry => "pair-action-retry",
        Msg::PairActionOpenLogs => "pair-action-open-logs",
        Msg::PairFindingPort => "pair-finding-port",
        Msg::PairNoPort => "pair-no-port",
        Msg::WirelessConnected => "wireless-connected",
        Msg::WirelessConnecting => "wireless-connecting",
        Msg::WirelessDisconnected => "wireless-disconnected",
        Msg::WirelessForget => "wireless-forget",
        Msg::WirelessEmpty => "wireless-empty",
        Msg::NoDevices => "no-devices",
        Msg::NoDevicesHint => "no-devices-hint",
        Msg::SelectDevice => "select-device",
        Msg::SelectDeviceHint => "select-device-hint",
        Msg::StatusRunning => "status-running",
        Msg::StatusStarting => "status-starting",
        Msg::StatusStopping => "status-stopping",
        Msg::StatusReady => "status-ready",
        Msg::StatusUnauthorized => "status-unauthorized",
        Msg::StatusOffline => "status-offline",
        Msg::StatusFailed => "status-failed",
        Msg::Session => "session",
        Msg::SessionConfig => "session-config",
        Msg::SessionAudio => "session-audio",
        Msg::SessionBehavior => "session-behavior",
        Msg::SessionWindow => "session-window",
        Msg::SessionWindowStandalone => "session-window-standalone",
        Msg::CopyCommand => "copy-command",
        Msg::RestartApply => "restart-apply",
        Msg::Stop => "stop",
        Msg::Start => "start",
        Msg::Record => "record",
        Msg::StopRecording => "stop-recording",
        Msg::Screenshot => "screenshot",
        Msg::More => "more",
        Msg::LaunchSettings => "launch-settings",
        Msg::Preset => "preset",
        Msg::MaxSize => "max-size",
        Msg::FrameRate => "frame-rate",
        Msg::BitRate => "bit-rate",
        Msg::Codec => "codec",
        Msg::Audio => "audio",
        Msg::KeepAwake => "keep-awake",
        Msg::TurnScreenOff => "turn-screen-off",
        Msg::ReadOnly => "read-only",
        Msg::AlwaysOnTop => "always-on-top",
        Msg::Fullscreen => "fullscreen",
        Msg::RecordTo => "record-to",
        Msg::ChoosePath => "choose-path",
        Msg::NoBehaviorOptions => "no-behavior-options",
        Msg::PresetDefault => "preset-default",
        Msg::PresetSmooth => "preset-smooth",
        Msg::PresetHighQuality => "preset-high-quality",
        Msg::PresetCustom => "preset-custom",
        Msg::SizeNative => "size-native",
        Msg::AudioOn => "audio-on",
        Msg::AudioOff => "audio-off",
        Msg::Console => "console",
        Msg::AllLevels => "all-levels",
        Msg::Follow => "follow",
        Msg::Copy => "copy",
        Msg::OpenLogDirectory => "open-log-directory",
        Msg::SearchLogs => "search-logs",
        Msg::ConsoleEmpty => "console-empty",
        Msg::ToolsReady => "tools-ready",
        Msg::ToolsMissing => "tools-missing",
        Msg::BackgroundTasks => "background-tasks",
        Msg::Version => "version",
        Msg::AdbStatus => "adb-status",
        Msg::AdbRunning => "adb-running",
        Msg::Backend => "backend",
        Msg::CopyReport => "copy-report",
        Msg::RestartAdb => "restart-adb",
        Msg::DiagnosticsHint => "diagnostics-hint",
        Msg::Appearance => "appearance",
        Msg::AppearanceSystem => "appearance-system",
        Msg::AppearanceLight => "appearance-light",
        Msg::AppearanceDark => "appearance-dark",
        Msg::Language => "language",
        Msg::ToolPaths => "tool-paths",
        Msg::ScrcpyPath => "scrcpy-path",
        Msg::AdbPath => "adb-path",
        Msg::Browse => "browse",
        Msg::RecordDir => "record-dir",
        Msg::SettingsHint => "settings-hint",
        Msg::I18nTodo => "i18n-todo",
        Msg::SystemIntegration => "system-integration",
        Msg::CloseBehavior => "close-behavior",
        Msg::CloseBehaviorQuit => "close-behavior-quit",
        Msg::CloseBehaviorTray => "close-behavior-tray",
        Msg::GlobalHotkey => "global-hotkey",
        Msg::GlobalHotkeyHint => "global-hotkey-hint",
        Msg::TrayShow => "tray-show",
        Msg::TrayStopAll => "tray-stop-all",
        Msg::TrayQuit => "tray-quit",
        Msg::SessionMode => "session-mode",
        Msg::ModeMirror => "mode-mirror",
        Msg::ModeCamera => "mode-camera",
        Msg::ModeVirtualDisplay => "mode-virtual-display",
        Msg::ModeOtg => "mode-otg",
        Msg::CameraFacing => "camera-facing",
        Msg::CameraSize => "camera-size",
        Msg::CameraId => "camera-id",
        Msg::CameraIdHint => "camera-id-hint",
        Msg::CameraHighSpeed => "camera-high-speed",
        Msg::FacingDefault => "facing-default",
        Msg::FacingBack => "facing-back",
        Msg::FacingFront => "facing-front",
        Msg::FacingExternal => "facing-external",
        Msg::DisplaySize => "display-size",
        Msg::FlexDisplay => "flex-display",
        Msg::StartApp => "start-app",
        Msg::StartAppHint => "start-app-hint",
        Msg::SystemDecorations => "system-decorations",
        Msg::SizeAuto => "size-auto",
        Msg::OtgWarning => "otg-warning",
        Msg::CameraDetected => "camera-detected",
        Msg::CameraNone => "camera-none",
        Msg::FlexNeedsControl => "flex-needs-control",
        Msg::CameraTorch => "camera-torch",
        Msg::CameraZoom => "camera-zoom",
        Msg::CheckUpdate => "check-update",
        Msg::UpdateAvailable => "update-available",
        Msg::UpdateUpToDate => "update-up-to-date",
        Msg::UpdateUnavailable => "update-unavailable",
        Msg::StartCamera => "start-camera",
        Msg::StartVirtualDisplay => "start-virtual-display",
        Msg::StartOtg => "start-otg",
        Msg::ModeMirrorHint => "mode-mirror-hint",
        Msg::ModeCameraHint => "mode-camera-hint",
        Msg::ModeVirtualDisplayHint => "mode-virtual-display-hint",
        Msg::StatusActionAuthorize => "status-action-authorize",
        Msg::StatusActionReconnect => "status-action-reconnect",
        Msg::Retry => "retry",
        Msg::ToolsMissingHint => "tools-missing-hint",
        Msg::OpenSettings => "open-settings",
        Msg::ToastCommandCopied => "toast-command-copied",
        Msg::ToastReportCopied => "toast-report-copied",
        Msg::ToastScreenshotSaved => "toast-screenshot-saved",
        Msg::ToastScreenshotFailed => "toast-screenshot-failed",
        Msg::ToastRestarting => "toast-restarting",
        Msg::OpenFolder => "open-folder",
        Msg::Serial => "serial",
        Msg::Picture => "picture",
        Msg::AudioQuality => "audio-quality",
        Msg::Recording => "recording",
        Msg::NextStartHint => "next-start-hint",
        Msg::ViewLogs => "view-logs",
        Msg::ClearLogs => "clear-logs",
        Msg::ConsoleNoLogs => "console-no-logs",
        Msg::ToastLogCopied => "toast-log-copied",
        Msg::ToastConnecting => "toast-connecting",
        Msg::Connect => "connect",
        Msg::Disconnect => "disconnect",
        Msg::ForgetConfirm => "forget-confirm",
        Msg::ManualConnect => "manual-connect",
        Msg::ManualConnectHint => "manual-connect-hint",
        Msg::ConnectAddress => "connect-address",
        Msg::EmptyStepUsbDebug => "empty-step-usb-debug",
        Msg::EmptyStepAuthorize => "empty-step-authorize",
        Msg::EmptyStepStart => "empty-step-start",
        Msg::StartInfo => "start-info",
        Msg::NextStep => "next-step",
        Msg::NoMatchingDevices => "no-matching-devices",
        Msg::CheckingUpdate => "checking-update",
        Msg::UpdateNotConfigured => "update-not-configured",
        Msg::UpdateFetchFailed => "update-fetch-failed",
        Msg::ConfirmRestartAdb => "confirm-restart-adb",
        Msg::CloseStopsSessions => "close-stops-sessions",
        Msg::RecenterFailed => "recenter-failed",
        Msg::NoSessionsRunning => "no-sessions-running",
        Msg::PairBusyCloseHint => "pair-busy-close-hint",
        Msg::RecordDirSyncHint => "record-dir-sync-hint",
        Msg::RediscoverTools => "rediscover-tools",
        Msg::DownloadingTools => "downloading-tools",
        Msg::WirelessForgotten => "wireless-forgotten",
        Msg::RecordingRestarting => "recording-restarting",
        Msg::RecordRestartsHint => "record-restarts-hint",
        Msg::RecordNeedsSession => "record-needs-session",
        Msg::RecordOtgNone => "record-otg-none",
        Msg::ScreenshotNeedsReady => "screenshot-needs-ready",
        Msg::ScreenshotNeedsTools => "screenshot-needs-tools",
        Msg::ToastRecordingStarted => "toast-recording-started",
        Msg::ToastRecordingStopped => "toast-recording-stopped",
        Msg::CopySessionCommand => "copy-session-command",
        Msg::RestartApplyHint => "restart-apply-hint",
        Msg::CameraAdvanced => "camera-advanced",
        Msg::Dismiss => "dismiss",
        Msg::ResetDefaults => "reset-defaults",
        Msg::ConfirmResetDefaults => "confirm-reset-defaults",
        Msg::QuitConfirmTitle => "quit-confirm-title",
        Msg::QuitConfirmStop => "quit-confirm-stop",
        Msg::ToastSaveFailed => "toast-save-failed",
        Msg::ToastAdbRestarted => "toast-adb-restarted",
        Msg::ToastAdbRestartFailed => "toast-adb-restart-failed",
        Msg::ToastRecentered => "toast-recentered",
        Msg::ToolPathsApplyHint => "tool-paths-apply-hint",
        Msg::SettingsTopBarHint => "settings-top-bar-hint",
        Msg::Undo => "undo",
    }
}

/// The variant name, used only if both catalogs lost a message.
fn debug_name(msg: Msg) -> &'static str {
    match msg {
        Msg::AppName => "AppName",
        Msg::AddDevice => "AddDevice",
        Msg::Settings => "Settings",
        Msg::Diagnostics => "Diagnostics",
        Msg::Devices => "Devices",
        Msg::RefreshDevices => "RefreshDevices",
        Msg::SearchDevices => "SearchDevices",
        Msg::Wireless => "Wireless",
        Msg::PairDevice => "PairDevice",
        Msg::AutoReconnect => "AutoReconnect",
        Msg::PairDialogTitle => "PairDialogTitle",
        Msg::PairHint => "PairHint",
        Msg::PairEndpoint => "PairEndpoint",
        Msg::PairCode => "PairCode",
        Msg::PairCodeHint => "PairCodeHint",
        Msg::Pair => "Pair",
        Msg::PairCancel => "PairCancel",
        Msg::PairClose => "PairClose",
        Msg::PairBusy => "PairBusy",
        Msg::PairPrefill => "PairPrefill",
        Msg::PairResultPaired => "PairResultPaired",
        Msg::PairResultWrongCode => "PairResultWrongCode",
        Msg::PairResultUnreachable => "PairResultUnreachable",
        Msg::PairResultTimedOut => "PairResultTimedOut",
        Msg::PairResultAwaitingCode => "PairResultAwaitingCode",
        Msg::PairResultAdbUnavailable => "PairResultAdbUnavailable",
        Msg::PairResultFailed => "PairResultFailed",
        Msg::PairResultUnknown => "PairResultUnknown",
        Msg::PairActionEnterCodeAgain => "PairActionEnterCodeAgain",
        Msg::PairActionCheckNetwork => "PairActionCheckNetwork",
        Msg::PairActionRestartAdb => "PairActionRestartAdb",
        Msg::PairActionRetry => "PairActionRetry",
        Msg::PairActionOpenLogs => "PairActionOpenLogs",
        Msg::PairFindingPort => "PairFindingPort",
        Msg::PairNoPort => "PairNoPort",
        Msg::WirelessConnected => "WirelessConnected",
        Msg::WirelessConnecting => "WirelessConnecting",
        Msg::WirelessDisconnected => "WirelessDisconnected",
        Msg::WirelessForget => "WirelessForget",
        Msg::WirelessEmpty => "WirelessEmpty",
        Msg::NoDevices => "NoDevices",
        Msg::NoDevicesHint => "NoDevicesHint",
        Msg::SelectDevice => "SelectDevice",
        Msg::SelectDeviceHint => "SelectDeviceHint",
        Msg::StatusRunning => "StatusRunning",
        Msg::StatusStarting => "StatusStarting",
        Msg::StatusStopping => "StatusStopping",
        Msg::StatusReady => "StatusReady",
        Msg::StatusUnauthorized => "StatusUnauthorized",
        Msg::StatusOffline => "StatusOffline",
        Msg::StatusFailed => "StatusFailed",
        Msg::Session => "Session",
        Msg::SessionConfig => "SessionConfig",
        Msg::SessionAudio => "SessionAudio",
        Msg::SessionBehavior => "SessionBehavior",
        Msg::SessionWindow => "SessionWindow",
        Msg::SessionWindowStandalone => "SessionWindowStandalone",
        Msg::CopyCommand => "CopyCommand",
        Msg::RestartApply => "RestartApply",
        Msg::Stop => "Stop",
        Msg::Start => "Start",
        Msg::Record => "Record",
        Msg::StopRecording => "StopRecording",
        Msg::Screenshot => "Screenshot",
        Msg::More => "More",
        Msg::LaunchSettings => "LaunchSettings",
        Msg::Preset => "Preset",
        Msg::MaxSize => "MaxSize",
        Msg::FrameRate => "FrameRate",
        Msg::BitRate => "BitRate",
        Msg::Codec => "Codec",
        Msg::Audio => "Audio",
        Msg::KeepAwake => "KeepAwake",
        Msg::TurnScreenOff => "TurnScreenOff",
        Msg::ReadOnly => "ReadOnly",
        Msg::AlwaysOnTop => "AlwaysOnTop",
        Msg::Fullscreen => "Fullscreen",
        Msg::RecordTo => "RecordTo",
        Msg::ChoosePath => "ChoosePath",
        Msg::NoBehaviorOptions => "NoBehaviorOptions",
        Msg::PresetDefault => "PresetDefault",
        Msg::PresetSmooth => "PresetSmooth",
        Msg::PresetHighQuality => "PresetHighQuality",
        Msg::PresetCustom => "PresetCustom",
        Msg::SizeNative => "SizeNative",
        Msg::AudioOn => "AudioOn",
        Msg::AudioOff => "AudioOff",
        Msg::Console => "Console",
        Msg::AllLevels => "AllLevels",
        Msg::Follow => "Follow",
        Msg::Copy => "Copy",
        Msg::OpenLogDirectory => "OpenLogDirectory",
        Msg::SearchLogs => "SearchLogs",
        Msg::ConsoleEmpty => "ConsoleEmpty",
        Msg::ToolsReady => "ToolsReady",
        Msg::ToolsMissing => "ToolsMissing",
        Msg::BackgroundTasks => "BackgroundTasks",
        Msg::Version => "Version",
        Msg::AdbStatus => "AdbStatus",
        Msg::AdbRunning => "AdbRunning",
        Msg::Backend => "Backend",
        Msg::CopyReport => "CopyReport",
        Msg::RestartAdb => "RestartAdb",
        Msg::DiagnosticsHint => "DiagnosticsHint",
        Msg::Appearance => "Appearance",
        Msg::AppearanceSystem => "AppearanceSystem",
        Msg::AppearanceLight => "AppearanceLight",
        Msg::AppearanceDark => "AppearanceDark",
        Msg::Language => "Language",
        Msg::ToolPaths => "ToolPaths",
        Msg::ScrcpyPath => "ScrcpyPath",
        Msg::AdbPath => "AdbPath",
        Msg::Browse => "Browse",
        Msg::RecordDir => "RecordDir",
        Msg::SettingsHint => "SettingsHint",
        Msg::I18nTodo => "I18nTodo",
        Msg::SystemIntegration => "SystemIntegration",
        Msg::CloseBehavior => "CloseBehavior",
        Msg::CloseBehaviorQuit => "CloseBehaviorQuit",
        Msg::CloseBehaviorTray => "CloseBehaviorTray",
        Msg::GlobalHotkey => "GlobalHotkey",
        Msg::GlobalHotkeyHint => "GlobalHotkeyHint",
        Msg::TrayShow => "TrayShow",
        Msg::TrayStopAll => "TrayStopAll",
        Msg::TrayQuit => "TrayQuit",
        Msg::SessionMode => "SessionMode",
        Msg::ModeMirror => "ModeMirror",
        Msg::ModeCamera => "ModeCamera",
        Msg::ModeVirtualDisplay => "ModeVirtualDisplay",
        Msg::ModeOtg => "ModeOtg",
        Msg::CameraFacing => "CameraFacing",
        Msg::CameraSize => "CameraSize",
        Msg::CameraId => "CameraId",
        Msg::CameraIdHint => "CameraIdHint",
        Msg::CameraHighSpeed => "CameraHighSpeed",
        Msg::FacingDefault => "FacingDefault",
        Msg::FacingBack => "FacingBack",
        Msg::FacingFront => "FacingFront",
        Msg::FacingExternal => "FacingExternal",
        Msg::DisplaySize => "DisplaySize",
        Msg::FlexDisplay => "FlexDisplay",
        Msg::StartApp => "StartApp",
        Msg::StartAppHint => "StartAppHint",
        Msg::SystemDecorations => "SystemDecorations",
        Msg::SizeAuto => "SizeAuto",
        Msg::OtgWarning => "OtgWarning",
        Msg::CameraDetected => "CameraDetected",
        Msg::CameraNone => "CameraNone",
        Msg::FlexNeedsControl => "FlexNeedsControl",
        Msg::CameraTorch => "CameraTorch",
        Msg::CameraZoom => "CameraZoom",
        Msg::CheckUpdate => "CheckUpdate",
        Msg::UpdateAvailable => "UpdateAvailable",
        Msg::UpdateUpToDate => "UpdateUpToDate",
        Msg::UpdateUnavailable => "UpdateUnavailable",
        Msg::StartCamera => "StartCamera",
        Msg::StartVirtualDisplay => "StartVirtualDisplay",
        Msg::StartOtg => "StartOtg",
        Msg::ModeMirrorHint => "ModeMirrorHint",
        Msg::ModeCameraHint => "ModeCameraHint",
        Msg::ModeVirtualDisplayHint => "ModeVirtualDisplayHint",
        Msg::StatusActionAuthorize => "StatusActionAuthorize",
        Msg::StatusActionReconnect => "StatusActionReconnect",
        Msg::Retry => "Retry",
        Msg::ToolsMissingHint => "ToolsMissingHint",
        Msg::OpenSettings => "OpenSettings",
        Msg::ToastCommandCopied => "ToastCommandCopied",
        Msg::ToastReportCopied => "ToastReportCopied",
        Msg::ToastScreenshotSaved => "ToastScreenshotSaved",
        Msg::ToastScreenshotFailed => "ToastScreenshotFailed",
        Msg::ToastRestarting => "ToastRestarting",
        Msg::OpenFolder => "OpenFolder",
        Msg::Serial => "Serial",
        Msg::Picture => "Picture",
        Msg::AudioQuality => "AudioQuality",
        Msg::Recording => "Recording",
        Msg::NextStartHint => "NextStartHint",
        Msg::ViewLogs => "ViewLogs",
        Msg::ClearLogs => "ClearLogs",
        Msg::ConsoleNoLogs => "ConsoleNoLogs",
        Msg::ToastLogCopied => "ToastLogCopied",
        Msg::ToastConnecting => "ToastConnecting",
        Msg::Connect => "Connect",
        Msg::Disconnect => "Disconnect",
        Msg::ForgetConfirm => "ForgetConfirm",
        Msg::ManualConnect => "ManualConnect",
        Msg::ManualConnectHint => "ManualConnectHint",
        Msg::ConnectAddress => "ConnectAddress",
        Msg::EmptyStepUsbDebug => "EmptyStepUsbDebug",
        Msg::EmptyStepAuthorize => "EmptyStepAuthorize",
        Msg::EmptyStepStart => "EmptyStepStart",
        Msg::StartInfo => "StartInfo",
        Msg::NextStep => "NextStep",
        Msg::NoMatchingDevices => "NoMatchingDevices",
        Msg::CheckingUpdate => "CheckingUpdate",
        Msg::UpdateNotConfigured => "UpdateNotConfigured",
        Msg::UpdateFetchFailed => "UpdateFetchFailed",
        Msg::ConfirmRestartAdb => "ConfirmRestartAdb",
        Msg::CloseStopsSessions => "CloseStopsSessions",
        Msg::RecenterFailed => "RecenterFailed",
        Msg::NoSessionsRunning => "NoSessionsRunning",
        Msg::PairBusyCloseHint => "PairBusyCloseHint",
        Msg::RecordDirSyncHint => "RecordDirSyncHint",
        Msg::RediscoverTools => "RediscoverTools",
        Msg::DownloadingTools => "DownloadingTools",
        Msg::WirelessForgotten => "WirelessForgotten",
        Msg::RecordingRestarting => "RecordingRestarting",
        Msg::RecordRestartsHint => "RecordRestartsHint",
        Msg::RecordNeedsSession => "RecordNeedsSession",
        Msg::RecordOtgNone => "RecordOtgNone",
        Msg::ScreenshotNeedsReady => "ScreenshotNeedsReady",
        Msg::ScreenshotNeedsTools => "ScreenshotNeedsTools",
        Msg::ToastRecordingStarted => "ToastRecordingStarted",
        Msg::ToastRecordingStopped => "ToastRecordingStopped",
        Msg::CopySessionCommand => "CopySessionCommand",
        Msg::RestartApplyHint => "RestartApplyHint",
        Msg::CameraAdvanced => "CameraAdvanced",
        Msg::Dismiss => "Dismiss",
        Msg::ResetDefaults => "ResetDefaults",
        Msg::ConfirmResetDefaults => "ConfirmResetDefaults",
        Msg::QuitConfirmTitle => "QuitConfirmTitle",
        Msg::QuitConfirmStop => "QuitConfirmStop",
        Msg::ToastSaveFailed => "ToastSaveFailed",
        Msg::ToastAdbRestarted => "ToastAdbRestarted",
        Msg::ToastAdbRestartFailed => "ToastAdbRestartFailed",
        Msg::ToastRecentered => "ToastRecentered",
        Msg::ToolPathsApplyHint => "ToolPathsApplyHint",
        Msg::SettingsTopBarHint => "SettingsTopBarHint",
        Msg::Undo => "Undo",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    /// Reads the `id = text` lines of an embedded catalog. Comments and blank
    /// lines are skipped, and a placeable is an error: variable messages stay
    /// in code until the API can format them in a caller-chosen locale.
    fn catalog(source: &str) -> BTreeMap<&str, &str> {
        let mut entries = BTreeMap::new();
        for line in source.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (id, text) = line.split_once(" = ").expect("a line is `id = text`");
            assert!(
                !text.contains('{'),
                "{id} uses a placeable; keep variable messages in code"
            );
            assert!(entries.insert(id, text).is_none(), "{id} is defined twice");
        }
        entries
    }

    /// Every shipped catalog with its locale, in [`Locale::ALL`] order.
    const CATALOGS: [(Locale, &str); Locale::COUNT] = [
        (Locale::En, EN_FTL),
        (Locale::ZhCn, ZH_CN_FTL),
        (Locale::ZhTw, ZH_TW_FTL),
        (Locale::Ja, JA_FTL),
        (Locale::Ko, KO_FTL),
    ];

    #[test]
    fn every_catalog_covers_every_message() {
        for (locale, source) in CATALOGS {
            let entries = catalog(source);
            assert_eq!(
                entries.len(),
                Msg::COUNT,
                "{} has an extra or missing id",
                locale.tag()
            );
            for msg in Msg::ALL {
                let id = id(msg);
                assert!(
                    entries.contains_key(id),
                    "{} lacks {id} ({msg:?})",
                    locale.tag()
                );
            }
        }
    }

    #[test]
    fn every_catalog_is_what_t_returns() {
        for (locale, source) in CATALOGS {
            let entries = catalog(source);
            for msg in Msg::ALL {
                let id = id(msg);
                assert_eq!(
                    t(locale, msg),
                    entries[id],
                    "{} differs for {id}",
                    locale.tag()
                );
            }
        }
    }

    #[test]
    fn every_message_is_translated() {
        for msg in Msg::ALL {
            let en = t(Locale::En, msg);
            assert!(!en.is_empty(), "{} is empty in en-US", id(msg));
            for (locale, _) in CATALOGS {
                let text = t(locale, msg);
                assert!(!text.is_empty(), "{} is empty in {}", id(msg), locale.tag());
                // Proper nouns and acronyms are identical on purpose;
                // everything else is copy.
                if locale != Locale::En && !matches!(id(msg), "app-name" | "mode-otg") {
                    assert_ne!(
                        en,
                        text,
                        "{} is not translated in {}",
                        id(msg),
                        locale.tag()
                    );
                }
            }
        }
    }

    #[test]
    fn sample_messages_read_naturally() {
        assert_eq!(t(Locale::En, Msg::Start), "Start mirroring");
        assert_eq!(t(Locale::ZhCn, Msg::Start), "开始镜像");
        assert_eq!(t(Locale::ZhTw, Msg::Start), "開始鏡像");
        assert_eq!(t(Locale::Ja, Msg::Start), "ミラーリングを開始");
        assert_eq!(t(Locale::Ko, Msg::Start), "미러링 시작");
        assert_eq!(t(Locale::En, Msg::Stop), "Stop");
        assert_eq!(t(Locale::ZhCn, Msg::Stop), "停止");
        assert_eq!(t(Locale::Ja, Msg::Stop), "停止");
        assert_eq!(t(Locale::Ko, Msg::Stop), "중지");
        assert_eq!(t(Locale::En, Msg::AppName), "Scrcpy Desk");
        assert_eq!(t(Locale::ZhCn, Msg::AppName), "Scrcpy Desk");
        assert_eq!(t(Locale::Ja, Msg::AppName), "Scrcpy Desk");
    }

    #[test]
    fn traditional_chinese_uses_taiwan_terms() {
        // zh-TW is a conversion of zh-CN, not a retranslation of English:
        // these pairs pin the Taiwan vocabulary the conversion must use.
        for (msg, simplified, traditional) in [
            (Msg::Settings, "设置", "設定"),
            (Msg::Devices, "设备", "裝置"),
            (Msg::OpenLogDirectory, "打开日志目录", "開啟日誌資料夾"),
            (Msg::RecordDir, "录像目录", "錄影資料夾"),
            (Msg::ReadOnly, "只读", "唯讀"),
            (Msg::Fullscreen, "全屏", "全螢幕"),
            (Msg::GlobalHotkey, "全局快捷键", "全域快速鍵"),
            (Msg::CloseBehaviorTray, "收进托盘", "縮到系統匣"),
            (Msg::ScrcpyPath, "scrcpy 可执行文件", "scrcpy 執行檔"),
            (Msg::WirelessConnected, "已连接", "已連線"),
        ] {
            assert_eq!(
                t(Locale::ZhCn, msg),
                simplified,
                "zh-CN changed for {msg:?}"
            );
            assert_eq!(
                t(Locale::ZhTw, msg),
                traditional,
                "zh-TW uses mainland terms for {msg:?}"
            );
        }
    }

    #[test]
    fn traditional_chinese_has_no_simplified_only_characters() {
        // Characters that exist only in Simplified Chinese; any of them in the
        // zh-TW text means a missed conversion.
        const SIMPLIFIED_ONLY: &str = "设备连线档录镜开关语显视统进复择个为无现\
            别删应启闭转换码图标确错误试户级网络览请问让该页项击键执续软运过还对时间读写";
        for msg in Msg::ALL {
            let text = t(Locale::ZhTw, msg);
            if let Some(found) = text.chars().find(|c| SIMPLIFIED_ONLY.contains(*c)) {
                panic!("{} keeps the simplified character {found}: {text}", id(msg));
            }
        }
    }

    #[test]
    fn ids_are_unique_kebab_case() {
        let mut seen = BTreeSet::new();
        for msg in Msg::ALL {
            let id = id(msg);
            assert!(
                id.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                "{id} is not kebab-case"
            );
            assert!(!id.starts_with('-') && !id.ends_with('-'), "{id}");
            assert!(seen.insert(id), "{id} is used twice");
        }
    }

    #[test]
    fn table_index_matches_variant_order() {
        assert_eq!(Msg::ALL.len(), Msg::COUNT);
        assert_eq!(Msg::Undo as usize + 1, Msg::COUNT);
        for (index, msg) in Msg::ALL.iter().enumerate() {
            assert_eq!(*msg as usize, index, "{msg:?} is out of order in ALL");
        }
        assert_eq!(Locale::ALL.len(), Locale::COUNT);
        for (index, (locale, _)) in Locale::ALL.iter().enumerate() {
            assert_eq!(*locale as usize, index, "{locale:?} is out of order in ALL");
        }
    }

    #[test]
    fn language_choices_use_each_languages_own_name() {
        assert_eq!(
            Locale::ALL.map(|(_, name)| name),
            ["English", "简体中文", "繁體中文", "日本語", "한국어"]
        );
    }

    #[test]
    fn translations_are_complete() {
        assert_eq!(translations().check(), Vec::<String>::new());
    }

    #[test]
    fn every_catalog_is_installed() {
        let _ = t(Locale::En, Msg::AppName);
        let installed = cpui::i18n::languages();
        for (locale, _) in CATALOGS {
            assert!(
                installed.iter().any(|tag| tag == catalog_tag(locale)),
                "{} is not installed",
                catalog_tag(locale)
            );
        }
    }

    #[test]
    fn locale_tags_round_trip() {
        for (locale, _) in Locale::ALL {
            assert_eq!(Locale::from_tag(locale.tag()), locale);
        }
        assert_eq!(Locale::En.tag(), "en");
        assert_eq!(Locale::ZhCn.tag(), "zh-CN");
        assert_eq!(Locale::ZhTw.tag(), "zh-TW");
        assert_eq!(Locale::Ja.tag(), "ja");
        assert_eq!(Locale::Ko.tag(), "ko");
        assert_eq!(Locale::from_tag("zh-CN"), Locale::ZhCn);
        assert_eq!(Locale::from_tag("zh-cn"), Locale::ZhCn);
        assert_eq!(Locale::from_tag("zh-Hans-CN"), Locale::ZhCn);
        assert_eq!(Locale::from_tag("zh"), Locale::ZhCn);
        assert_eq!(Locale::from_tag("zh-TW"), Locale::ZhTw);
        assert_eq!(Locale::from_tag("zh_TW.UTF-8"), Locale::ZhTw);
        assert_eq!(Locale::from_tag("zh-Hant-TW"), Locale::ZhTw);
        assert_eq!(Locale::from_tag("zh-Hant"), Locale::ZhTw);
        assert_eq!(Locale::from_tag("zh-HK"), Locale::ZhTw);
        assert_eq!(Locale::from_tag("ja"), Locale::Ja);
        assert_eq!(Locale::from_tag("ja-JP"), Locale::Ja);
        assert_eq!(Locale::from_tag("ko-KR"), Locale::Ko);
        assert_eq!(Locale::from_tag("en-US"), Locale::En);
        assert_eq!(Locale::from_tag("de-DE"), Locale::En);
        assert_eq!(catalog_tag(Locale::En), "en-US");
        assert_eq!(catalog_tag(Locale::ZhCn), "zh-CN");
        assert_eq!(catalog_tag(Locale::ZhTw), "zh-TW");
        assert_eq!(catalog_tag(Locale::Ja), "ja");
        assert_eq!(catalog_tag(Locale::Ko), "ko");
    }
}
