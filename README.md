<p align="center">
  <img src="icon.png" width="128" height="128" alt="Scrcpy Desk Icon">
  <br>
  <h1>Scrcpy Desk</h1>
  <strong>A desktop console for scrcpy, built with CPUI.</strong>
</p>

---

Scrcpy Desk turns scrcpy from a command you have to memorise into a device
console: see your devices, pick a preset, press **Start mirroring** — and
when something breaks, it tells you which layer failed and what to do next.
The GUI is the control plane (discovery, configuration, logs, recovery);
scrcpy itself remains the data plane (video, audio, input) in its own
window. Built in Rust on [CPUI](https://github.com/DEEIX-AI/cpui) 0.3 —
native, CPU-rendered, no webview. `SCRCPY_DESK_FAKE=1` selects a
deterministic in-memory demo backend for UI work without spawning processes.

## Features

- USB and wireless device discovery with live status (unauthorized /
  offline / ready), per-device sessions
- One-click mirror start/stop with presets (resolution, fps, bitrate,
  codec, audio), read-only mode, stay-awake, screen-off, always-on-top
- Advanced camera (including launch-time torch/zoom), virtual-display and
  OTG modes with device-list enumeration
- Android 11+ wireless pairing dialog (code via stdin, never stored),
  saved endpoints with automatic reconnect (1/2/5/10s backoff)
- Recording (MKV by default), screenshots, structured console with
  level filter and follow mode, layered error classification
- First run with no scrcpy installed: downloads the pinned release,
  verifies SHA256, extracts a whitelisted file set from zip or tar.gz —
  or point it at your own tools folder in Settings
- Command palette (`Ctrl+K`) with app shortcuts (`Ctrl+,`, `Ctrl+Shift+D`,
  `F5`), 16 built-in themes (8 light + 8 dark), light/dark/system
  appearance, and Fluent-backed English / 简体中文 catalogs
- System tray with close-to-tray, single-instance window reuse, global
  hotkey (Ctrl+Alt+Shift+C, K fallback), persisted settings, theme choice,
  launch draft, native title-bar preference and window geometry

## Getting started

You need: Rust (see `rust-toolchain.toml`), and either scrcpy/adb on PATH
or network access on first launch (the pin is downloaded automatically;
set `SCRCPY_DESK_NO_DOWNLOAD=1` to opt out). On Windows a USB device works
out of the box once USB debugging is allowed on the phone.

```bash
cargo xtask e2e        # check adb + connected devices, print manual steps
cargo run -p scrcpy-desk
```

Environment overrides: `SCRCPY_DESK_SCRCPY`, `SCRCPY_DESK_ADB`,
`SCRCPY_DESK_TOOLS_ROOT`, `SCRCPY_DESK_NO_DOWNLOAD=1`,
`SCRCPY_DESK_UPDATE_REPO=owner/repo` (Diagnostics update check), and
`SCRCPY_DESK_FAKE=1` (demo backend, no processes).

## Development

```bash
cargo xtask ci                       # fmt + clippy + all tests (incl. visual goldens)
cargo xtask visual --bless           # re-capture visual goldens
cargo xtask snap out.png             # headless one-frame PNG (no window)
cargo run -p scrcpy-desk -- --snap out.png
# NSIS on Windows when cargo-packager is available; otherwise bare release binary
cargo xtask dist
```

Layout:

- `crates/scrcpy-desk-core` — framework-free domain core (parsing, args,
  diagnostics, downloads, session rules)
- `crates/scrcpy-desk` — the CPUI application (supervisor, views, tray)
- `xtask` — the single gate/task runner (`ci`, `visual`, `snap`, `e2e`, `dist`)
- `legacy/` — the previous Rune-based ScrcpyGUI, archived and not built
- `docs/cpui-scheme-from-scratch.md` — historical design record; current facts
  live in the code, this README and `AGENTS.md`

Architecture notes, invariants and known gaps are in `AGENTS.md`.
