# AGENTS.md — Scrcpy Desk (CPUI edition)

Scrcpy Desk is a native Rust desktop console for [scrcpy](https://github.com/Genymobile/scrcpy), built on [CPUI](https://github.com/DEEIX-AI/cpui) 0.3
(crates.io, CPU-rendered immediate-mode UI). It replaced the Rune-based ScrcpyGUI; the old tree is archived under `legacy/` and is not built. Current behavior and invariants are defined by the code and this file; `docs/cpui-scheme-from-scratch.md` is a historical design record (including a 2026-12-15 snapshot), not current-state documentation.

## Commands

- `cargo xtask ci` — the single gate: fmt --check, clippy -D warnings, workspace tests (unit + visual golden
  compare). `cargo-deny` runs only if installed. This is what CI runs.
- `cargo xtask visual [--bless]` — golden compare only; `--bless` rewrites baselines in
  `crates/scrcpy-desk/tests/golden/`.
- `cargo xtask snap out.png` — headless Offscreen snapshot (no window).
- `cargo xtask e2e` — adb/device sanity check plus manual acceptance steps.
- `cargo xtask dist` — builds an NSIS installer when `cargo-packager` is available on Windows;
  otherwise (or if packaging fails) builds the bare release binary.
- `cargo run -p scrcpy-desk` — the real app. Env: `SCRCPY_DESK_FAKE=1` (demo backend), `SCRCPY_DESK_SCRCPY` /
  `SCRCPY_DESK_ADB` (tool paths), `SCRCPY_DESK_NO_DOWNLOAD=1` (disable first-run tool download),
  `SCRCPY_DESK_TOOLS_ROOT` (managed tools root override), `SCRCPY_DESK_UPDATE_REPO=owner/repo` (enables the
  Diagnostics update check against that repo's latest GitHub release).
- `cargo run -p scrcpy-desk -- --snap out.png` — one-frame PNG evidence.

Rust is pinned by `rust-toolchain.toml` (1.99.1; CPUI itself needs >= 1.89). There is no Python gate anymore; do not reintroduce one. New checks go into `cargo test` / `xtask`.

## Architecture

- `crates/scrcpy-desk-core/` — framework-free domain core: device/App parsing, `ScrcpyConfig` +
  `build_scrcpy_args`, log/exit-code semantics, layered error classification, download orchestration (pinned
  scrcpy 5.0.1, SHA256-verified, whitelist extraction for zip and tar.gz), pairing types (code only via stdin,
  never argv/logs/disk), pure session rules. No CPUI, no processes. Every parser needs fixture tests.
- `crates/scrcpy-desk/` — the CPUI app. `Backend` trait is the only seam: `FakeBackend` (demo) vs
  `RealBackend` (supervisor). Swap = one line in `main.rs`. `DeskState::apply(AppEvent)` is a pure reducer
  (no I/O, no clock reads) so Offscreen tests can drive it without a runtime.
- UI shell (`src/view/mod.rs`, `chrome.rs`, `device.rs`, `settings.rs`, `diagnostics.rs`,
  `palette.rs`): top bar holds the app mark/name, the command-palette button and self-drawn window buttons
  (hidden when `native_title_bar` is on — see Settings, restart-effective); appearance/language are not
  here. The sidebar shows only when devices are non-empty and width >= 720; wireless saved endpoints
  render only when `wireless` is non-empty. There is no bottom console or status bar on the main screen —
  the console card lives in Diagnostics. Routes (`state.rs::Route`): `Device` (default), `Advanced`,
  `Settings`, `Themes`, `Diagnostics`. Wi-Fi pairing is a modal dialog (`view/pairing.rs`), not a route.
  `view/palette.rs` adds Ctrl+K command palette, Ctrl+, Settings, Ctrl+Shift+D Diagnostics and F5 refresh.
- Device is one screen that follows the phone's state (`view/device.rs`): empty (no sidebar; Wi-Fi pairing
  primary action + refresh; tools-missing card links to Settings), ready (centered device info,
  mode-specific start button, preset line + Advanced entry), live Starting/Running/Stopping (status +
  elapsed, Stop, Screenshot, Record toggle, 「手机画面在独立窗口显示」card, tool-status footer). No embedded
  launch form, "more" menu or bottom console on Device. Recording from the live page opens a confirmation
  dialog first: toggling recording restarts the session (~1s interruption).
- `Advanced` is its own page: session mode, picture (preset/size/fps/bitrate/codec; camera and
  virtual-display controls per mode), audio, behaviour (each option with a hint line), recording folder,
  reset-defaults (two-click), copy-command. `Settings` holds system integration (close behaviour, hotkey,
  `native_title_bar`), tool status with collapsible manual paths, appearance/language, current light/dark
  theme names with `更换主题…`, and a bottom Diagnostics entry. `Themes` is the separate 16-theme (8 light +
  8 dark) picker page. `Diagnostics` embeds the console (`chrome::console_section`):
  `LogFilter::{All,Debug,Info,Warn,Error}` (`Debug` accepts every level), search, follow, copy, two-step
  clear, open-log-directory.
- Supervisor: dedicated thread running a 2-worker tokio runtime — coordinator, 2s adb poll, 15s mDNS poll,
  one serial actor per device, wireless reconnect with 1/2/5/10s backoff (cap 5). UI thread only enqueues
  `Command`s and drains `AppEvent`s via `Waker`.
- Session lifecycle: UI owns `generation` (incremented by request_start/request_stop). Stop completion
  carries the *stop* generation; a dead process's own exit never doubles as stop completion. Start uses a
  1.2s observation window before `Started`. Windows-first process cleanup: per-session Job Object
  (`KILL_ON_JOB_CLOSE`), graceful `WM_CLOSE` by pid, `TerminateJobObject` after 3s. `shutdown()` must leave
  zero orphan scrcpy/adb children.
- Tools: discovery order is persisted settings paths → env overrides → PATH → managed install
  (`%LOCALAPPDATA%\ScrcpyDesk\tools\scrcpy\<ver>\<slug>`), with adb falling back to scrcpy's directory. If
  scrcpy is missing, the supervisor auto-downloads the pinned release once per run (never implicitly
  retried). adb is a shared server: never kill it without an explicit user action.
- Platform (Windows-first; Unix is stubbed where noted): tray (`tray-icon`), global hotkey
  (`global-hotkey`, Ctrl+Alt+Shift+C with K fallback when occupied — never panic on registration failure),
  single instance (`interprocess` local socket, fixed `show` message). Tray and hotkey handles must be
  created on the CPUI main thread (they need a Win32 message pump) and kept alive in `Platform`.
- Persistence: `%APPDATA%\ScrcpyDesk\config.toml` via `persist.rs` (400ms debounce, `.bak` on parse failure,
  window geometry restore). Appearance, language, theme choice, close behavior, hotkey, `native_title_bar`,
  `[launch]` draft, tool paths, recording folder and wireless endpoints persist; pairing codes never do.
- i18n: one Fluent `app.ftl` per locale under `crates/scrcpy-desk/locales/<tag>/` (en-US source,
  zh-CN translation), installed lazily by `i18n.rs` (leaked static table behind `t(locale, Msg)`).
  Count/plural helpers stay in code because CPUI 0.3 formats only in the process-global language.
  `en-US` and `zh-CN` ship today; adding one = new `.ftl` + one `add` call + human review.
  `Locale::from_tag` maps every `zh` tag to Simplified Chinese and any other unknown language to English.

## Testing

- `cargo test -p scrcpy-desk-core` — parsers/args/classification/download fixtures (network-free;
  `ReleaseSource` is injected in tests).
- `cargo test -p scrcpy-desk` — reducer, supervisor decisions, persist round-trips, platform pure logic.
- `cargo test -p scrcpy-desk --test visual` — Offscreen golden compare (channel delta ≤4, ≤0.5% pixels over
  tolerance) plus accessibility-tree and overflow assertions across window sizes. Bless with
  `SCRCPY_DESK_BLESS=1`. Goldens are font-rasterisation sensitive: captured on Windows; Linux CI runs unit
  tests only. Keep golden scene expectations in `crates/scrcpy-desk/tests/visual.rs`; do not hard-code
  total test counts in docs — cite the current `cargo xtask ci` output instead.
- Real-device acceptance is manual: `cargo xtask e2e` prints the steps; verify mirror start/stop leaves no
  orphan processes.

## UI automation safety
- Never drive the native app through real OS input in tests or research: no `SetCursorPos`, `mouse_event`,
  `SendInput`, `SendKeys`, no topmost tricks; it steals the user's cursor and focus.
- Use headless CPUI instead: render `DeskApp` with `Offscreen` and feed `Context::input`; ask before using
  a real window, and never while user is active.
- Check: grep new scripts/commands for those four APIs or `HWND_TOPMOST`; headless verification imports
  `Context::input` / `Offscreen`.

## Known gaps (do not rediscover silently)

- Bring-mirror-to-front: the live page has a 「把镜像窗口调到眼前」 button and the Ctrl+Alt+Shift+C shortcut;
  both use the supervisor pid table but are not real-device verified on multi-monitor/DPI setups.
- Wi-Fi pairing is a modal dialog (auto-connects after pairing), not a full-page wizard; the sidebar carries
  the per-endpoint auto_reconnect toggle, and "forget" disconnects (`adb disconnect`) before dropping the row.
- Download progress reports per-MiB events to the tool-status footer besides the log lines; a failed
  auto-download still retries only on next launch.
- `--no-window` recording cannot be stopped gracefully (3s then kill).
- Unix: process-group stop (setsid + SIGINT/SIGKILL) is implemented and cross-checked against the Linux
  target where possible, but PDEATHSIG orphan-proofing, the StatusNotifier tray and Wayland limits are
  not; features degrade with log lines.
- Camera (facing/size/id/high-speed), virtual display (size/flex/start-app/system decorations) and OTG
  modes are exposed on the Advanced page with real enumeration; camera torch/zoom are launch-time Advanced
  controls, not live mid-session toggles.
- `src/lib.rs` exposes all app modules; `tests/visual.rs` uses the library target directly (no `#[path]`
  source inclusion).
