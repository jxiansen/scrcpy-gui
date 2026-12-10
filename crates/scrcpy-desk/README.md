# scrcpy-desk (CPUI application)

The CPUI application crate for Scrcpy Desk (scheme:
`docs/cpui-scheme-from-scratch.md`). Default backend is the real
supervisor; `SCRCPY_DESK_FAKE=1` selects the in-memory demo backend.

## Commands (from the repo root)

```powershell
cargo test   -p scrcpy-desk
cargo clippy -p scrcpy-desk --all-targets -- -D warnings
cargo fmt    -p scrcpy-desk -- --check
cargo run    -p scrcpy-desk                        # real app (adb polling)
cargo run    -p scrcpy-desk -- --snap out.png      # headless 1200x810 PNG
cargo xtask  ci                                    # full gate incl. goldens
```

## Backend / supervisor (§4.2)

UI thread only enqueues `Command`s; a dedicated thread runs a 2-worker
tokio runtime: coordinator (routing, tool bootstrap, screenshots, adb
restart), 2s adb device poll, 15s mDNS poll, one serial session actor per
device, and the wireless reconnect loop (1/2/5/10s backoff, cap 5).
Events return through a bus (critical unbounded + log bounded 4096 +
`Waker`); logs dropped under pressure are counted, never unbounded.

Session rules (see `supervisor.rs` header): UI owns `generation`;
stop completion carries the stop generation; 1.2s start observation
window; per-session Job Object; graceful `WM_CLOSE` then force-kill
after 3s. Device snapshots merge by key and preserve running sessions.

## Tools

Discovery order: persisted Settings paths → `SCRCPY_DESK_SCRCPY` /
`SCRCPY_DESK_ADB` → PATH (PATHEXT-aware) → managed install under
`%LOCALAPPDATA%\ScrcpyDesk\tools\scrcpy\<version>\<platform>`; adb falls
back to scrcpy's own directory. If scrcpy is missing, the pinned 5.0.1
release is auto-downloaded once per run (SHA256-verified, whitelisted
extraction; `SCRCPY_DESK_NO_DOWNLOAD=1` opts out). Start failures are
classified into tool/connection/launch/runtime layers with a user action.

## Wireless

Pairing dialog (sidebar or top-bar "Add device"): endpoint prefilled from
mDNS pairing candidates, 6-digit code submitted over `adb pair` stdin
(never argv, logs, events or disk), auto-connect afterwards via the
matching mDNS connect service or a 15s device poll. Saved endpoints
persist in `config.toml` and reconnect automatically with backoff.

## Platform integration (§4.4)

- Tray (`tray-icon`): Show / Refresh / Stop all / Quit; with
  `close_behavior = tray` the window closes into the tray.
- Global hotkey (Ctrl+Alt+Shift+C, K fallback when occupied, never
  panics): recenters the selected device's mirror window.
- Single instance (`interprocess` socket): a second launch asks the
  first instance to show its window and exits.
- All three are created on the CPUI main thread in the first `update`
  and skipped for `--snap` and `SCRCPY_DESK_FAKE=1`. Windows-first;
  other platforms get logged stubs.

## Persistence (§4.5)

`%APPDATA%\ScrcpyDesk\config.toml` (serde + TOML, 400ms debounce,
atomic replace, `.bak` on parse failure): appearance, language,
close behavior, hotkey toggle, tool paths, record dir, console state,
window geometry, wireless endpoints. Pairing codes are never persisted.

## File map

| File | Role |
|---|---|
| `src/main.rs` | entry: `--snap`, fake/real backend selection |
| `src/app.rs` | `DeskApp`: window lifecycle, event pump, save scheduling |
| `src/state.rs` | pure `DeskState` + reducer `apply` |
| `src/backend.rs` | `Backend` trait, `Command`, `FakeBackend` |
| `src/real_backend.rs` / `src/supervisor.rs` | supervisor, actors, pid table |
| `src/win32.rs` | Job Object, WM_CLOSE, recenter math (no-op off Windows) |
| `src/tools.rs` | discovery (settings/env/PATH/managed) + auto-download |
| `src/platform.rs` | tray, hotkey, single instance |
| `src/persist.rs` | `config.toml` load/save, window geometry |
| `src/snapshot.rs` | `--snap` Offscreen rendering + PNG encoding |
| `src/view/` | Device / Settings / Diagnostics / pairing dialog |
| `src/theme.rs` / `src/i18n.rs` | Slate+burnt-orange theme; en/zh-CN text table |

## Tests

Unit tests cover the reducer, supervisor decisions (backoff, pid table,
pairing), Draft→args mapping, persist round-trips and platform pure
logic. `tests/visual.rs` renders Offscreen golden scenes (tolerance:
channel delta ≤4, ≤0.5% pixels) and asserts accessibility/overflow
invariants; re-bless with `SCRCPY_DESK_BLESS=1 cargo xtask visual --bless`.

## Known gaps

See the "Known gaps" section in the repo-root `AGENTS.md`.
