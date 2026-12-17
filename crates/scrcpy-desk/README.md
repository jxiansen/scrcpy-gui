# scrcpy-desk (CPUI 0.3 application)

The CPUI desktop application for Scrcpy Desk. The default backend is the real
supervisor; `SCRCPY_DESK_FAKE=1` selects the deterministic in-memory demo
backend. Current architecture and invariants live in the repository-root
`AGENTS.md`; `docs/cpui-scheme-from-scratch.md` is historical design background.

## Commands (from the repo root)

```powershell
cargo test   -p scrcpy-desk
cargo clippy -p scrcpy-desk --all-targets -- -D warnings
cargo fmt    -p scrcpy-desk -- --check
cargo run    -p scrcpy-desk                        # real app (adb polling)
cargo run    -p scrcpy-desk -- --snap out.png      # headless 1200x810 PNG
cargo xtask  ci                                    # full gate incl. goldens
# NSIS on Windows when cargo-packager is available; otherwise bare release binary
cargo xtask  dist
```

## Architecture

- The supervisor runs on a dedicated thread with a two-worker Tokio runtime:
  coordinator, 2s adb poll, 15s mDNS poll, one serial actor per device, and
  wireless reconnect with 1/2/5/10s backoff (cap 5).
- The UI thread only enqueues `Command`s and drains `AppEvent`s via `Waker`.
  Critical events use an unbounded channel; logs use a bounded channel and
  overflow is counted rather than growing without limit.
- Session lifecycle uses UI-owned generations, a 1.2s start observation window,
  per-session Windows Job Objects, graceful `WM_CLOSE`, then forced cleanup
  after 3s. Device snapshots merge by key and preserve running sessions.
- `FakeBackend` and `RealBackend` are the only backend implementations behind
  the `Backend` trait.

## UI, themes and languages

- Routes: one-screen `Device` flow (empty, ready, live), `Advanced`, `Settings`,
  `Themes`, and `Diagnostics` (with the console card). Wi-Fi pairing is a modal
  dialog opened from the empty state, the sidebar `+`, or the command palette.
- The top bar holds the app mark/name, the Ctrl+K command-palette button and
  self-drawn window controls when `native_title_bar` is off.
- `Themes` exposes 16 built-in themes (8 light, 8 dark). Appearance can be
  system, light or dark.
- i18n uses one Fluent catalog per locale:
  `locales/en-US/app.ftl` and `locales/zh-CN/app.ftl`.

## Tools and wireless

- Discovery order: persisted Settings paths → `SCRCPY_DESK_SCRCPY` /
  `SCRCPY_DESK_ADB` → PATH → managed install under
  `%LOCALAPPDATA%\ScrcpyDesk\tools\scrcpy\<version>\<slug>`, with adb falling
  back to scrcpy's directory.
- Missing scrcpy is auto-downloaded once per run from pinned 5.0.1
  (SHA256-verified, whitelisted zip or tar.gz extraction;
  `SCRCPY_DESK_NO_DOWNLOAD=1` opts out).
- Pairing submits the six-digit code over `adb pair` stdin and never persists
  it; saved endpoints reconnect automatically using the documented backoff.

## Platform and persistence

- Tray (`tray-icon`): Show, Refresh, Stop all, Quit; `close_behavior = tray`
  closes the window into the tray.
- Global hotkey (Ctrl+Alt+Shift+C, K fallback) recenters the selected device's
  mirror window. `interprocess` provides single-instance window reuse.
- `%APPDATA%\ScrcpyDesk\config.toml` stores appearance, theme choice,
  language, close behavior, hotkey, `native_title_bar`, `[launch]` draft,
  tool paths, recording folder, window geometry and wireless endpoints.
  Pairing codes are never persisted.

## Tests

Unit tests cover the reducer, supervisor decisions, persistence, platform
logic and domain mapping. `tests/visual.rs` renders Offscreen golden scenes
and checks accessibility and overflow; run `cargo xtask ci` for the full gate.
See the "Known gaps" section in the repository-root `AGENTS.md`.
