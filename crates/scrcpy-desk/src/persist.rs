//! `config.toml`: the human-readable settings file (scheme §4.5).
//!
//! One file under the platform's per-user config directory — on Windows
//! `%APPDATA%\ScrcpyDesk\config.toml` — holding the app appearance, locale,
//! close behavior, global-shortcut preference, tool path overrides, recording
//! folder, console visibility, saved wireless endpoints and the last window
//! geometry.
//!
//! The domain state never touches the disk: [`Config::from_state`] snapshots
//! what should be written and [`Config::apply`] folds a loaded file back into
//! [`DeskState`]. Writes go through a temporary file and keep one `config.toml.bak`
//! of the previous version; a file that cannot be parsed is backed up and the
//! app starts from defaults (scheme §4.5).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use cpui::Appearance;
use directories::{BaseDirs, UserDirs};
use serde::{Deserialize, Serialize};

use crate::i18n::Locale;
use crate::state::{
    CONSOLE_HEIGHT, CONSOLE_MAX_HEIGHT, CONSOLE_MIN_HEIGHT, CloseBehavior, DeskState, Draft,
    WirelessEndpoint,
};
use crate::theme::ThemeChoice;

/// Config schema version. Unknown fields are ignored when reading; a future
/// schema bump adds a migration here.
pub const SCHEMA: u32 = 1;
/// Settings changes are written once the user has been idle this long
/// (scheme §4.5: 400 ms debounce).
pub const SAVE_DEBOUNCE: Duration = Duration::from_millis(400);
/// File name inside [`config_dir`].
pub const FILE_NAME: &str = "config.toml";

/// The whole on-disk document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub schema: u32,
    #[serde(rename = "app")]
    pub app: AppConfig,
    /// Absent until the first frame has reported the window geometry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowConfig>,
    pub tools: ToolsConfig,
    /// Saved wireless endpoints, in sidebar order (scheme §3.4/§4.5).
    ///
    /// A pairing code is never part of this document: the model below has no
    /// field for it, and the dialog clears the code as soon as pairing ends.
    pub wireless: Vec<WirelessConfig>,
    /// The launch-settings draft `[launch]`: what the next start uses.
    /// Persisted so the form behaves like the permanent settings it looks
    /// like; absent in older files, which start from the draft defaults.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub launch: Option<Draft>,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            schema: SCHEMA,
            app: AppConfig::default(),
            window: None,
            tools: ToolsConfig::default(),
            wireless: Vec::new(),
            launch: None,
        }
    }
}

/// One `[[wireless]]` entry: address, label and the auto-reconnect switch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WirelessConfig {
    /// `host:port`; validated again when the file is applied.
    pub endpoint: String,
    pub label: String,
    pub auto_reconnect: bool,
}

impl Default for WirelessConfig {
    fn default() -> WirelessConfig {
        WirelessConfig {
            endpoint: String::new(),
            label: String::new(),
            auto_reconnect: true,
        }
    }
}

/// `[app]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub appearance: AppearanceSetting,
    /// 选中的主题，按外观分开保存；缺省用各外观的默认主题。
    pub theme: ThemeChoice,
    /// A `Locale::tag()` value (`en`, `zh-CN`);
    /// unknown tags fall back to English when applied.
    pub language: String,
    pub close_behavior: CloseBehaviorSetting,
    /// The global recenter accelerator is registered while this is true.
    pub hotkey: bool,
    /// Use the system title bar instead of the app's own; applied on launch.
    pub native_title_bar: bool,
    pub console_open: bool,
    /// The console pane's height in logical pixels; clamped when applied.
    pub console_height: f32,
    pub record_dir: String,
}

impl Default for AppConfig {
    fn default() -> AppConfig {
        AppConfig {
            appearance: AppearanceSetting::System,
            theme: ThemeChoice::default(),
            language: String::from(Locale::ZhCn.tag()),
            close_behavior: CloseBehaviorSetting::Quit,
            hotkey: true,
            native_title_bar: false,
            // The console is folded away until something needs it: on a short
            // window an open log pane pushes the launch settings off-screen.
            console_open: false,
            console_height: CONSOLE_HEIGHT,
            record_dir: default_record_dir(),
        }
    }
}

/// `[window]`: logical pixels, as CPUI reports them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowConfig {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub maximized: bool,
}

impl Default for WindowConfig {
    fn default() -> WindowConfig {
        WindowConfig {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            maximized: false,
        }
    }
}

impl WindowConfig {
    /// A geometry sampled from CPUI.
    pub fn new(x: f32, y: f32, w: f32, h: f32, maximized: bool) -> WindowConfig {
        WindowConfig {
            x,
            y,
            w,
            h,
            maximized,
        }
    }

    /// Whether the numbers can be used to place a window.
    pub fn is_usable(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.w.is_finite()
            && self.h.is_finite()
            && self.w > 0.0
            && self.h > 0.0
    }

    /// The position to restore, when one was sampled.
    pub fn position(&self) -> Option<(f32, f32)> {
        self.is_usable().then_some((self.x, self.y))
    }

    /// The content size to restore, when one was sampled.
    pub fn size(&self) -> Option<(f32, f32)> {
        self.is_usable().then_some((self.w, self.h))
    }
}

/// `[tools]`: empty strings mean "discover automatically".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolsConfig {
    pub scrcpy: String,
    pub adb: String,
}

/// `appearance` in TOML (`system` | `light` | `dark`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppearanceSetting {
    #[default]
    System,
    Light,
    Dark,
}

impl AppearanceSetting {
    pub fn from_cpui(appearance: Appearance) -> AppearanceSetting {
        match appearance {
            Appearance::System => AppearanceSetting::System,
            Appearance::Light => AppearanceSetting::Light,
            Appearance::Dark => AppearanceSetting::Dark,
        }
    }

    pub fn to_cpui(self) -> Appearance {
        match self {
            AppearanceSetting::System => Appearance::System,
            AppearanceSetting::Light => Appearance::Light,
            AppearanceSetting::Dark => Appearance::Dark,
        }
    }
}

/// `close_behavior` in TOML (`quit` | `tray`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CloseBehaviorSetting {
    #[default]
    Quit,
    Tray,
}

impl CloseBehaviorSetting {
    pub fn from_state(behavior: CloseBehavior) -> CloseBehaviorSetting {
        match behavior {
            CloseBehavior::Quit => CloseBehaviorSetting::Quit,
            CloseBehavior::Tray => CloseBehaviorSetting::Tray,
        }
    }

    pub fn to_state(self) -> CloseBehavior {
        match self {
            CloseBehaviorSetting::Quit => CloseBehavior::Quit,
            CloseBehaviorSetting::Tray => CloseBehavior::Tray,
        }
    }
}

impl Config {
    /// Snapshots the persisted fields of `state` plus the last sampled window.
    ///
    /// `window` is passed separately because it is runtime geometry, not part
    /// of the reducer's domain state.
    pub fn from_state(state: &DeskState, window: Option<WindowConfig>) -> Config {
        Config {
            schema: SCHEMA,
            app: AppConfig {
                appearance: AppearanceSetting::from_cpui(state.settings.appearance),
                theme: state.settings.theme.clone(),
                language: String::from(state.settings.locale.tag()),
                close_behavior: CloseBehaviorSetting::from_state(state.settings.close_behavior),
                hotkey: state.settings.hotkey_enabled,
                native_title_bar: state.settings.native_title_bar,
                console_open: state.console_open,
                console_height: state.console_height,
                record_dir: state.settings.record_dir.clone(),
            },
            window,
            tools: ToolsConfig {
                scrcpy: state.settings.scrcpy_path.clone(),
                adb: state.settings.adb_path.clone(),
            },
            wireless: state
                .wireless
                .iter()
                .map(|saved| WirelessConfig {
                    endpoint: saved.endpoint.clone(),
                    label: saved.label.clone(),
                    auto_reconnect: saved.auto_reconnect,
                })
                .collect(),
            launch: Some(state.draft.clone()),
        }
    }

    /// Folds the file into the UI settings. Unknown language tags fall back to
    /// English rather than refusing to start.
    pub fn apply(&self, state: &mut DeskState) {
        state.settings.appearance = self.app.appearance.to_cpui();
        state.settings.theme = self.app.theme.clone();
        state.settings.locale = Locale::from_tag(&self.app.language);
        state.settings.close_behavior = self.app.close_behavior.to_state();
        state.settings.hotkey_enabled = self.app.hotkey;
        state.settings.native_title_bar = self.app.native_title_bar;
        state.settings.scrcpy_path = self.tools.scrcpy.clone();
        state.settings.adb_path = self.tools.adb.clone();
        state.settings.record_dir = self.app.record_dir.clone();
        // The launch draft comes back as saved; only the recording
        // *folder* is then re-synced from Settings (its documented job),
        // which keeps a hand-picked file path in the draft from silently
        // outliving its folder setting.
        if let Some(draft) = &self.launch {
            state.draft = draft.clone();
        }
        // The next start records here; a running session keeps its own path.
        state.draft.record_path = self.app.record_dir.clone();
        // A recording draft reopens the group it lives in.
        state.recording_open = state.draft.record;
        state.console_open = self.app.console_open;
        // A hand-edited or stale value must not starve either pane.
        state.console_height = self
            .app
            .console_height
            .clamp(CONSOLE_MIN_HEIGHT, CONSOLE_MAX_HEIGHT);
        // Replaces the demo fixture too: only endpoints that were actually
        // saved may ever reach `adb connect`, so a demo run cannot leak a fake
        // address into the next real launch. Invalid or hand-edited rows are
        // dropped by `WirelessEndpoint::new`.
        state.wireless = self
            .wireless
            .iter()
            .filter_map(|saved| {
                WirelessEndpoint::new(&saved.endpoint, &saved.label, saved.auto_reconnect)
            })
            .collect();
        state.wireless_links.clear();
    }

    /// Writes the config through `config.toml.tmp`, keeping the previous file
    /// as `config.toml.bak`. Windows cannot rename over an existing file, so
    /// the fallback removes the old file after the backup exists.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(self).map_err(io::Error::other)?;
        let temporary = path.with_extension("toml.tmp");
        fs::write(&temporary, text)?;
        if path.is_file() {
            let backup = backup_path(path);
            fs::copy(path, backup)?;
        }
        match fs::rename(&temporary, path) {
            Ok(()) => Ok(()),
            // Windows: the destination exists until it is removed again.
            Err(_) if cfg!(windows) => {
                fs::remove_file(path).or_else(|error| {
                    if error.kind() == io::ErrorKind::NotFound {
                        Ok(())
                    } else {
                        Err(error)
                    }
                })?;
                fs::rename(&temporary, path)
            }
            Err(error) => Err(error),
        }
    }
}

/// The result of reading the config file.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    pub config: Config,
    pub path: Option<PathBuf>,
    /// One human-readable line for the console: a reset, an unreadable file or
    /// a missing config directory.
    pub notice: Option<String>,
}

impl Loaded {
    /// Reads the platform config file; never fails: defaults are the fallback.
    pub fn load() -> Loaded {
        match config_path() {
            Some(path) => Loaded::load_from(&path),
            None => Loaded {
                config: Config::default(),
                path: None,
                notice: Some(String::from(
                    "no per-user config directory is available; settings will not be saved",
                )),
            },
        }
    }

    /// Reads `path`. A missing file is a normal first run; a file that is not
    /// valid TOML is copied to `config.toml.bak` and defaults are used.
    pub fn load_from(path: &Path) -> Loaded {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Loaded {
                    config: Config::default(),
                    path: Some(path.to_path_buf()),
                    notice: None,
                };
            }
            Err(error) => {
                return Loaded {
                    config: Config::default(),
                    path: Some(path.to_path_buf()),
                    notice: Some(format!(
                        "config.toml could not be read ({error}); using defaults"
                    )),
                };
            }
        };

        match toml::from_str::<Config>(&text) {
            Ok(mut config) => {
                // A hand-written file may omit `schema`; treat it as current.
                if config.schema == 0 {
                    config.schema = SCHEMA;
                }
                Loaded {
                    config,
                    path: Some(path.to_path_buf()),
                    notice: None,
                }
            }
            Err(error) => {
                let backup = backup_path(path);
                let saved = fs::copy(path, &backup).is_ok();
                let notice = match saved {
                    true => format!(
                        "config.toml was invalid ({error}); defaults used, original kept at {}",
                        backup.display()
                    ),
                    false => format!(
                        "config.toml was invalid ({error}); defaults used and the original could not be backed up"
                    ),
                };
                Loaded {
                    config: Config::default(),
                    path: Some(path.to_path_buf()),
                    notice: Some(notice),
                }
            }
        }
    }
}

/// `%APPDATA%\ScrcpyDesk\config.toml` on Windows; the XDG / macOS config
/// directory plus `ScrcpyDesk` elsewhere (scheme §4.5).
pub fn config_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join(FILE_NAME))
}

/// The per-user directory that holds [`FILE_NAME`].
pub fn config_dir() -> Option<PathBuf> {
    BaseDirs::new().map(|dirs| dirs.config_dir().join("ScrcpyDesk"))
}

/// `config.toml` -> `config.toml.bak` next to it.
pub fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("toml.bak")
}

/// The system Videos folder plus `scrcpy`, falling back to a relative name.
pub fn default_record_dir() -> String {
    UserDirs::new()
        .and_then(|dirs| dirs.video_dir().map(|videos| videos.join("scrcpy")))
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| String::from("scrcpy"))
}

/// Merges a fresh CPUI sample with the previous one. While maximized, CPUI
/// reports the work-area size; keeping the previous position/size means the
/// next launch's restore button returns to the window the user had.
pub fn sample_geometry(
    previous: Option<WindowConfig>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    maximized: bool,
) -> WindowConfig {
    match (maximized, previous) {
        (true, Some(previous)) if previous.is_usable() => WindowConfig {
            maximized: true,
            ..previous
        },
        _ => WindowConfig::new(x, y, width, height, maximized),
    }
}

/// Whether saved geometry still overlaps a monitor's work area. Restoring a
/// window onto a screen that was unplugged leaves it invisible, so the first
/// frame checks this before calling `set_window_position` (scheme §4.5).
///
/// `monitors` are `(x, y, w, h)` work areas in logical pixels.
pub fn visible_on_monitors(geometry: &WindowConfig, monitors: &[(f32, f32, f32, f32)]) -> bool {
    if !geometry.is_usable() {
        return false;
    }
    monitors.iter().any(|&(x, y, w, h)| {
        // Keep the title bar and a slice of the window on screen.
        geometry.x + 120.0 > x && geometry.x < x + w && geometry.y + 40.0 > y && geometry.y < y + h
    })
}

/// The 400 ms write debounce (scheme §4.5). Pure clock-in, clock-out so tests
/// can prove the timing without sleeping.
#[derive(Clone, Copy, Debug, Default)]
pub struct Debounce {
    changed_at: Option<Instant>,
}

impl Debounce {
    /// Records that the snapshot differs from the last written one.
    pub fn note(&mut self, now: Instant) {
        self.changed_at = Some(now);
    }

    pub fn clear(&mut self) {
        self.changed_at = None;
    }

    #[cfg(test)]
    pub fn is_pending(&self) -> bool {
        self.changed_at.is_some()
    }

    /// Whether 400 ms have passed since the last change.
    pub fn due(&self, now: Instant) -> bool {
        self.changed_at
            .is_some_and(|at| now.saturating_duration_since(at) >= SAVE_DEBOUNCE)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    fn custom() -> Config {
        Config {
            schema: SCHEMA,
            app: AppConfig {
                appearance: AppearanceSetting::Dark,
                theme: ThemeChoice::default(),
                language: String::from("en"),
                close_behavior: CloseBehaviorSetting::Tray,
                hotkey: false,
                native_title_bar: true,
                console_open: false,
                console_height: 260.0,
                record_dir: String::from(r"D:\captures\phone"),
            },
            window: Some(WindowConfig::new(120.0, 80.0, 1180.0, 760.0, true)),
            tools: ToolsConfig {
                scrcpy: String::from(r"D:\tools\scrcpy.exe"),
                adb: String::from(r"D:\tools\adb.exe"),
            },
            wireless: vec![
                WirelessConfig {
                    endpoint: String::from("192.168.1.42:39555"),
                    label: String::from("Pixel 8"),
                    auto_reconnect: true,
                },
                WirelessConfig {
                    endpoint: String::from("10.0.0.7:37123"),
                    label: String::from("Test phone"),
                    auto_reconnect: false,
                },
            ],
            launch: Some(Draft {
                preset: crate::state::Preset::Smooth,
                bitrate: crate::state::Bitrate::Mbps4,
                turn_screen_off: true,
                record: true,
                ..Draft::default()
            }),
        }
    }

    #[test]
    fn config_round_trips_through_toml_in_a_temporary_directory() {
        let directory = std::env::temp_dir().join(format!(
            "scrcpy-desk-persist-{}-{}",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        ));
        let path = directory.join(FILE_NAME);
        let config = custom();

        config.save_to(&path).expect("save config");
        let loaded = Loaded::load_from(&path);
        assert_eq!(loaded.config, config);
        assert!(loaded.notice.is_none());
        let text = std::fs::read_to_string(&path).expect("read back");
        assert!(text.contains("close_behavior = \"tray\""));
        assert!(text.contains("language = \"en\""));
        assert!(text.contains("console_open = false"));
        assert!(text.contains("hotkey = false"));
        assert!(text.contains("record_dir = "));
        assert!(text.contains("[window]"));
        assert!(text.contains("maximized = true"));
        assert!(text.contains("[[wireless]]"));
        assert!(text.contains("endpoint = \"192.168.1.42:39555\""));
        assert!(text.contains("auto_reconnect = false"));
        assert!(text.contains("[tools]"));

        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn an_invalid_file_is_backed_up_and_defaults_are_used() {
        let directory = std::env::temp_dir().join(format!(
            "scrcpy-desk-persist-bad-{}-{}",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        ));
        std::fs::create_dir_all(&directory).expect("temp dir");
        let path = directory.join(FILE_NAME);
        std::fs::write(&path, "schema = 1\n[app\n").expect("write bad toml");

        let loaded = Loaded::load_from(&path);
        assert_eq!(loaded.config, Config::default());
        assert!(loaded.notice.is_some());
        assert_eq!(
            std::fs::read_to_string(backup_path(&path)).expect("backup"),
            "schema = 1\n[app\n"
        );

        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn a_missing_file_is_a_normal_first_run() {
        let path = std::env::temp_dir().join("scrcpy-desk-does-not-exist/config.toml");
        let loaded = Loaded::load_from(&path);
        assert_eq!(loaded.config, Config::default());
        assert!(loaded.notice.is_none());
    }

    #[test]
    fn saving_keeps_the_previous_file_as_bak() {
        let directory = std::env::temp_dir().join(format!(
            "scrcpy-desk-persist-bak-{}-{}",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        ));
        let path = directory.join(FILE_NAME);
        Config::default().save_to(&path).expect("first save");
        custom().save_to(&path).expect("second save");
        let backup = std::fs::read_to_string(backup_path(&path)).expect("backup text");
        assert!(backup.contains("appearance = \"system\""));
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn from_state_and_apply_are_inverse() {
        let mut state = DeskState::demo(Instant::now());
        state.settings.appearance = Appearance::Dark;
        state.settings.locale = Locale::En;
        state.settings.close_behavior = CloseBehavior::Tray;
        state.settings.hotkey_enabled = false;
        state.settings.scrcpy_path = String::from("scrcpy-custom.exe");
        state.settings.adb_path = String::from("adb-custom.exe");
        state.settings.record_dir = String::from(r"E:\records");
        state.draft.preset = crate::state::Preset::HighQuality;
        state.draft.bitrate = crate::state::Bitrate::Mbps16;
        state.draft.turn_screen_off = true;
        state.draft.record = true;
        state.console_open = false;
        let window = WindowConfig::new(10.0, 20.0, 1200.0, 890.0, false);
        let config = Config::from_state(&state, Some(window));

        let mut restored = DeskState::blank();
        config.apply(&mut restored);
        assert_eq!(restored.settings, state.settings);
        assert_eq!(restored.draft.record_path, state.settings.record_dir);
        // The launch draft survives the restart too (it used to reset to
        // defaults silently), and an enabled recording reopens its group.
        assert_eq!(restored.draft.preset, crate::state::Preset::HighQuality);
        assert_eq!(restored.draft.bitrate, crate::state::Bitrate::Mbps16);
        assert!(restored.draft.turn_screen_off);
        assert!(restored.draft.record);
        assert!(restored.recording_open);
        assert_eq!(restored.wireless, state.wireless);
        assert!(!restored.console_open);
        assert_eq!(restored.console_height, state.console_height);
    }

    /// The saved endpoint list is part of `config.toml`; a row that is not a
    /// `host:port` is dropped instead of reaching `adb connect`.
    #[test]
    fn wireless_endpoints_round_trip_and_invalid_rows_are_dropped() {
        let mut state = DeskState::blank();
        state.wireless = vec![
            WirelessEndpoint::new("192.168.1.42:39555", "Pixel 8", true).expect("valid"),
            WirelessEndpoint::new("10.0.0.7:37123", "Test phone", false).expect("valid"),
        ];
        let mut config = Config::from_state(&state, None);
        config.wireless.push(WirelessConfig {
            endpoint: String::from("-s"),
            label: String::from("not an endpoint"),
            auto_reconnect: true,
        });

        let mut restored = DeskState::blank();
        config.apply(&mut restored);
        assert_eq!(restored.wireless, state.wireless);
        assert!(restored.wireless[0].auto_reconnect);
        assert!(!restored.wireless[1].auto_reconnect);

        let text = toml::to_string_pretty(&config).expect("toml");
        assert!(text.contains("[[wireless]]"), "{text}");
        assert!(text.contains("endpoint = \"192.168.1.42:39555\""), "{text}");
        assert!(
            !text.contains("pairing"),
            "no pairing code is persisted: {text}"
        );
    }

    #[test]
    fn unknown_language_tags_fall_back_to_english() {
        assert_eq!(Locale::from_tag("de-DE"), Locale::En);
        assert_eq!(Locale::from_tag("zh-CN"), Locale::ZhCn);
    }

    #[test]
    fn off_screen_geometry_is_rejected() {
        let monitor = (0.0, 0.0, 1920.0, 1080.0);
        let inside = WindowConfig::new(120.0, 80.0, 1200.0, 890.0, false);
        assert!(visible_on_monitors(&inside, &[monitor]));

        let far_away = WindowConfig::new(4200.0, 2100.0, 1200.0, 890.0, false);
        assert!(!visible_on_monitors(&far_away, &[monitor]));

        let degenerate = WindowConfig::new(0.0, 0.0, 0.0, 0.0, false);
        assert!(!visible_on_monitors(&degenerate, &[monitor]));
    }

    #[test]
    fn a_maximized_sample_keeps_the_restore_geometry() {
        let previous = WindowConfig::new(120.0, 80.0, 1180.0, 760.0, false);
        let maxed = sample_geometry(Some(previous), -8.0, -8.0, 1920.0, 1040.0, true);
        assert_eq!(maxed, WindowConfig::new(120.0, 80.0, 1180.0, 760.0, true));

        let normal = sample_geometry(Some(maxed), 120.0, 80.0, 1180.0, 760.0, false);
        assert_eq!(normal, previous);
        assert!(!normal.maximized);
    }

    #[test]
    fn the_debounce_fires_only_after_400ms() {
        let start = Instant::now();
        let mut debounce = Debounce::default();
        assert!(!debounce.due(start));
        debounce.note(start);
        assert!(!debounce.due(start + Duration::from_millis(399)));
        assert!(debounce.due(start + SAVE_DEBOUNCE));
        debounce.note(start + Duration::from_millis(500));
        assert!(!debounce.due(start + Duration::from_millis(850)));
        debounce.clear();
        assert!(!debounce.is_pending());
    }

    #[cfg(windows)]
    #[test]
    fn the_windows_path_is_appdata_scrcpydesk() {
        if let Some(path) = config_path() {
            let expected = Path::new("ScrcpyDesk").join(FILE_NAME);
            assert!(
                path.ends_with(expected),
                "unexpected path: {}",
                path.display()
            );
        }
    }
}
